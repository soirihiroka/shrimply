//! Clip sources play independently. Track inspection follows the main timeline.
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::gpu::VideoStream;
use panko_core::Time;
use shrimply_audio_engine::waveform;
use shrimply_inspector::InspectorTarget;
use shrimply_inspector::preview;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_preview_render::CaptureTarget;
use shrimply_project_document::project::{ItemRef, Project};

#[cfg(not(target_arch = "wasm32"))]
use shrimply_compositor::worker::{spawn_inspection_worker, spawn_snapshot_worker};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Player {
    Main,
    Inspect,
    Waveform,
}

#[cfg(target_arch = "wasm32")]
use super::browser::Video;

pub struct Inspection {
    pub target: InspectorTarget,
    pub video: Option<Video>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) extent: Vec2,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) shared: bool,
    revision: u64,
    ebi_duration: Option<Time>,
    pub project: Rc<RefCell<Project>>,
    pub state: playback_state::SharedPlaybackState,
    #[cfg(not(target_arch = "wasm32"))]
    output: Option<Rc<shrimply_audio_engine::AudioPlayer>>,
    #[cfg(target_arch = "wasm32")]
    output: Option<Box<browser::Media>>,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<Arc<std::sync::OnceLock<Result<waveform::Waveform, String>>>>,
    pub waveform: Option<Result<waveform::Waveform, String>>,
    pub range: Option<[Time; 2]>,
    pub audio: Option<preview::WaveformClip>,
    pub text: Option<String>,
}

fn target_is_video(target: &InspectorTarget) -> bool {
    preview::media_kind(target) == Some(shrimply_project_document::project::ItemKind::Video)
}

impl Inspection {
    pub fn is_video(&self) -> bool {
        target_is_video(&self.target)
    }

    fn new(
        session: &EditorSession,
        target: &InspectorTarget,
        snapshot: playback_state::Snapshot,
        ebi_duration: Option<Time>,
        #[cfg(target_arch = "wasm32")] sources: &browser::Sources,
    ) -> Self {
        let original = session.project.borrow();
        let source = preview::source_project(&original, target, ebi_duration);
        let duration = preview::transition_duration(&original, target)
            .or_else(|| source.as_ref().map(Project::duration));
        let state = match duration {
            Some(end) if matches!(target, InspectorTarget::Item(_)) => {
                playback_state::new_item_preview(end, original.fps)
            }
            Some(end) => playback_state::new(end, original.fps),
            None => session.playback_state.clone(),
        };
        let project = source.map_or_else(|| session.project.clone(), |p| Rc::new(RefCell::new(p)));
        drop(original);
        let mut inspection = Self {
            target: target.clone(),
            project,
            state,
            revision: snapshot.revision,
            ebi_duration,
            #[cfg(target_arch = "wasm32")]
            video: target_is_video(target).then(|| {
                if duration.is_some() {
                    Video::default()
                } else {
                    Video::inspection(target.clone())
                }
            }),
            #[cfg(not(target_arch = "wasm32"))]
            video: None,
            #[cfg(not(target_arch = "wasm32"))]
            extent: Vec2::ZERO,
            #[cfg(not(target_arch = "wasm32"))]
            shared: false,
            output: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending: None,
            waveform: None,
            range: None,
            audio: None,
            text: None,
        };
        let project = inspection.project.borrow();
        if let Some(end) = duration {
            let range = [Time::ZERO, end];
            inspection.range = Some(range);
            if matches!(target, InspectorTarget::Item(_))
                && let Some(audio) = project
                    .audio_tracks
                    .first()
                    .and_then(|track| track.items.first())
            {
                inspection.audio = preview::WaveformClip::resolve(&project, target, audio, range);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    match crate::app::session::connect_audio(
                        &inspection.project,
                        &inspection.state,
                        Arc::default(),
                    ) {
                        Ok(output) => inspection.output = Some(output),
                        Err(error) => inspection.waveform = Some(Err(error)),
                    }
                    if inspection.audio.is_some() && inspection.output.is_some() {
                        let pending = Arc::new(std::sync::OnceLock::new());
                        let weak = Arc::downgrade(&pending);
                        let clip = waveform::Clip::new(&project, audio);
                        std::thread::spawn(move || {
                            let cancel = weak.clone();
                            let result = clip
                                .load(move || cancel.strong_count() == 0)
                                .map(waveform::Waveform::new);
                            if let Some(slot) = weak.upgrade() {
                                let _ = slot.set(result);
                            }
                        });
                        inspection.pending = Some(pending);
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let mut media = Box::<browser::Media>::default();
                    media.sources = sources.clone();
                    inspection.output = Some(media);
                }
            }
        } else if let InspectorTarget::Track(track) = target
            && inspection.is_video()
        {
            inspection.range = preview::track_range(&project, track);
        } else if let Some((item, (start, end))) =
            preview::preview_item(&project, target, snapshot.position)
        {
            match item {
                ItemRef::Audio(audio) => {
                    inspection.range = Some([start, end]);
                    inspection.audio =
                        preview::WaveformClip::resolve(&project, target, audio, [start, end]);
                }
                item => inspection.text = preview::text(item).map(str::to_owned),
            }
        }
        drop(project);
        inspection
    }

    pub fn poll(
        &mut self,
        timeline: &playback_state::SharedPlaybackState,
        #[cfg(target_arch = "wasm32")] main: &browser::Media,
    ) -> (bool, Option<String>) {
        if matches!(self.target, InspectorTarget::Track(_)) || self.range.is_none() {
            return (false, None);
        }
        let mut redraw = !Rc::ptr_eq(timeline, &self.state) && playback_state::tick(&self.state);
        #[cfg(not(target_arch = "wasm32"))]
        let error = {
            if let Some(result) = self.pending.as_ref().and_then(|p| p.get()) {
                self.waveform = Some(result.clone());
                self.pending = None;
                redraw = true;
            }
            self.output.as_ref().and_then(|audio| audio.take_failure())
        };
        #[cfg(target_arch = "wasm32")]
        let error = self.output.as_mut().and_then(|media| {
            let project = self.project.borrow();
            if self.waveform.is_none() && self.audio.is_some() {
                self.waveform = main.source_waveform(&project, media).transpose();
                redraw |= self.waveform.is_some();
            }
            media
                .sync_audio(&project, playback_state::snapshot(&self.state), false)
                .err()
        });
        if error.is_some() {
            playback_state::set_playing(&self.state, false);
        }
        (redraw, error)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Video {
    pub(crate) media: PreviewMedia<VideoFrame>,
    surface: Surface,
    frame: Option<VideoFrame>,
    stream: VideoStream,
    pub error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Video {
    fn new(
        project: &Rc<RefCell<Project>>,
        state: &playback_state::SharedPlaybackState,
        app_settings: &app_settings::SharedSettings,
        capture: Option<CaptureTarget>,
    ) -> Self {
        let media = PreviewMedia::new(
            project.clone(),
            state.clone(),
            None,
            app_settings.clone(),
            true,
            move |project, config, observer| match capture {
                Some(target) => spawn_inspection_worker(project, config, target),
                None => spawn_snapshot_worker(project, config, observer),
            },
        );
        Self {
            media,
            surface: Surface::new(&timeline::selection_state::new()),
            frame: None,
            stream: Default::default(),
            error: None,
        }
    }

    pub fn poll(&mut self) -> bool {
        let update = self.media.poll(&mut self.surface);
        match update.visual {
            Some(VideoEvent::Frame { frame, .. }) => self.frame = Some(frame),
            Some(VideoEvent::Clear { .. }) => self.frame = None,
            _ => {
                if let Some(message) = update.errors.into_iter().next() {
                    self.error = Some(message);
                    return true;
                }
                return update.toolbar_changed;
            }
        }
        self.error = None;
        true
    }

    fn parts(&mut self) -> (VideoSource<'_>, &mut Surface) {
        (
            VideoSource {
                media: Some(&self.media),
                frame: self.frame.as_ref(),
                stream: Some(&mut self.stream),
            },
            &mut self.surface,
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Inspection {
    pub fn video_view(
        &mut self,
        main: Option<&VideoFrame>,
        gpu: &mut Gpu,
        size: Vec2,
        scale: f32,
        prefs: &app_settings::SettingsSnapshot,
    ) -> Result<Option<(wgpu::TextureView, ImageSampling)>, String> {
        self.extent = size;
        let source = if let Some(video) = self.video.as_mut().filter(|_| !self.shared) {
            video.parts().0
        } else if self.shared {
            VideoSource {
                media: None,
                frame: main,
                stream: None,
            }
        } else {
            VideoSource {
                media: None,
                frame: None,
                stream: None,
            }
        };
        source.view(gpu, size, size, Vec2::ZERO, scale, prefs)
    }
}

impl Editor {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn stop_previews(&mut self) {
        self.inspect(false);
        self.frame = None;
        self.unfiltered_clear = false;
        self.media.stop_and_wait();
        for worker in self.retiring.drain(..) {
            worker.stop_and_wait();
        }
    }

    pub fn inspect(&mut self, visible: bool) {
        let target = visible.then_some(&self.document.target);
        let state = playback_state::snapshot(&self.session.playback_state);
        let duration = self.document.ebi.as_ref().and_then(|ebi| ebi.duration);
        if self
            .inspection
            .as_ref()
            .map(|i| (&i.target, i.revision, i.ebi_duration))
            != target.map(|t| (t, state.revision, duration))
        {
            let refreshed_in_place =
                if let (Some(target), Some(existing)) = (target, self.inspection.as_mut())
                    && &existing.target == target
                    && existing.is_video()
                {
                    let original = self.session.project.borrow();
                    if let InspectorTarget::Track(track) = target {
                        existing.revision = state.revision;
                        existing.ebi_duration = duration;
                        existing.range = preview::track_range(&original, track);
                        true
                    } else if let Some(mut new_source) =
                        preview::source_project(&original, target, duration)
                    {
                        // Preserve the isolated project's single-item track/item UUIDs so the
                        // inspection worker's CaptureTarget::Item stays bound across edits.
                        let same_capture =
                            match target {
                                InspectorTarget::Transition { .. } => true,
                                _ => {
                                    let old_ids =
                                        existing.project.borrow().video_tracks.first().and_then(
                                            |t| t.items.first().map(|item| (t.id, item.id)),
                                        );
                                    if let (Some((track_id, item_id)), Some(track)) =
                                        (old_ids, new_source.video_tracks.first_mut())
                                        && let Some(item) = track.items.first_mut()
                                    {
                                        track.id = track_id;
                                        item.id = item_id;
                                        true
                                    } else {
                                        false
                                    }
                                }
                            };
                        if same_capture && existing.range.is_some() {
                            let new_end = preview::transition_duration(&original, target)
                                .unwrap_or_else(|| new_source.duration());
                            let fps = original.fps;
                            drop(original);
                            *existing.project.borrow_mut() = new_source;
                            existing.revision = state.revision;
                            existing.ebi_duration = duration;
                            existing.range = Some([Time::ZERO, new_end]);
                            playback_state::refresh_project(
                                &existing.state,
                                playback_state::ProjectChange {
                                    frame_rate: Some(fps),
                                    duration: Some(new_end),
                                    video: true,
                                    ..Default::default()
                                },
                            );
                            if matches!(target, InspectorTarget::Transition { .. })
                                && playback_state::current_time(&existing.state) > new_end
                            {
                                playback_state::seek_step(&existing.state, new_end);
                            }
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
            if !refreshed_in_place {
                let previous = self
                    .inspection
                    .as_ref()
                    .filter(|i| {
                        target == Some(&i.target) && !matches!(i.target, InspectorTarget::Track(_))
                    })
                    .map(|i| playback_state::current_time(&i.state));
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.timeline.inspect_waveform(None);
                    if let Some(old) = self.inspection.take() {
                        retire(old.video, &mut self.retiring);
                    }
                }
                self.inspection = target.map(|target| {
                    Inspection::new(
                        &self.session,
                        target,
                        state,
                        duration,
                        #[cfg(target_arch = "wasm32")]
                        &self.media.sources,
                    )
                });
                if let (Some(position), Some(inspection)) = (previous, &self.inspection)
                    && let Some([start, end]) = inspection.range
                {
                    playback_state::seek_step(&inspection.state, position.clamp(start, end));
                }
            }
            self.layers.inspector.invalidate();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(inspection) = &mut self.inspection
            && inspection.is_video()
        {
            if let InspectorTarget::Track(track) = &inspection.target {
                inspection.shared = track.is_root()
                    && match &self.frame {
                        Some(frame) => {
                            matches!(frame.content, shrimply_preview_render::FrameContent::Track { track: id, .. } if id == track.track_id())
                        }
                        None => self.unfiltered_clear,
                    };
            }
            // Park the isolated compositor across cuts. Rebuilding its project
            // and decoder on every scrub through an overlay stalls input.
            if let Some(video) = &mut inspection.video {
                video.media.set_visible(!inspection.shared);
            } else if !inspection.shared {
                let capture = match &inspection.target {
                    InspectorTarget::Track(track) => Some(CaptureTarget::Track(track.clone())),
                    InspectorTarget::Transition { .. } => None,
                    _ => {
                        let project = inspection.project.borrow();
                        let track = &project.video_tracks[0];
                        Some(CaptureTarget::Item(
                            shrimply_project_document::project::ItemAddress::Video {
                                sequence_path: Vec::new(),
                                track_id: track.id,
                                item_id: track.items[0].id,
                            },
                        ))
                    }
                };
                inspection.video = Some(Video::new(
                    &inspection.project,
                    &inspection.state,
                    &self.session.app_settings,
                    capture,
                ));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn retire_media(media: &PreviewMedia<VideoFrame>, retiring: &mut Vec<PreviewMedia<VideoFrame>>) {
    if !media.poll_stopped() {
        retiring.push(media.clone());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn retire(video: Option<Video>, retiring: &mut Vec<PreviewMedia<VideoFrame>>) {
    if let Some(video) = video {
        retire_media(&video.media, retiring);
    }
}

pub struct Transport<'a> {
    pub state: &'a playback_state::SharedPlaybackState,
    pub range: Option<[Time; 2]>,
}

/// Freeze the clip range for the gesture. A seek can move the playhead
/// across cuts, so resolving the inspector's current clip again is incorrect.
pub struct SeekDrag {
    pub player: Player,
    pub end: u64,
    pub page: f32,
    pub pending: Option<u64>,
    state: playback_state::SharedPlaybackState,
    range: Option<[Time; 2]>,
}

impl SeekDrag {
    pub fn flush(&mut self) {
        if let Some(frame) = self.pending.take() {
            Transport {
                state: &self.state,
                range: self.range,
            }
            .seek_frame(frame);
        }
    }
}

impl Drop for SeekDrag {
    fn drop(&mut self) {
        playback_state::set_scrubbing(&self.state, false);
    }
}

impl Transport<'_> {
    pub fn begin_seek(&self, player: Player) -> SeekDrag {
        let end = self.frames().1;
        playback_state::set_scrubbing(self.state, true);
        SeekDrag {
            player,
            end,
            page: self.page_frames() as f32 / end.max(1) as f32,
            pending: None,
            state: self.state.clone(),
            range: self.range,
        }
    }

    pub fn page_frames(&self) -> u64 {
        Time::from_fraction(1, 10)
            .as_frame(playback_state::snapshot(self.state).frame_rate)
            .max(1)
    }

    pub fn frames(&self) -> (u64, u64) {
        let state = playback_state::snapshot(self.state);
        let (position, duration) =
            shrimply_preview_render::playback::visible_times(state, self.range);
        (
            position.as_frame(state.frame_rate),
            duration.max(position).as_frame(state.frame_rate),
        )
    }

    pub fn seek_frame(&self, frame: u64) {
        let state = playback_state::snapshot(self.state);
        if let Some(time) = panko_core::time_from_frame(frame, state.frame_rate) {
            let [start, end] = self.range.unwrap_or([Time::ZERO, state.duration]);
            let last = playback_state::last_frame_time(end, state.frame_rate).max(start);
            playback_state::seek_time(self.state, start.saturating_add(time).min(last));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use revision::*;
#[cfg(not(target_arch = "wasm32"))]
mod revision {
    use super::*;
    pub struct RevisionWindow {
        pub controls: crate::view::editor::PlaybackControls,
        pub rail_visible: Memo<bool>,
        app_settings: app_settings::SharedSettings,
        pub render_prefs: ReadSignal<app_settings::SettingsSnapshot>,
        pub title: String,
        loading: Option<nori_signals::Task<Result<Project, String>>>,
        pub playback: Option<Playback>,
        pub error: Option<String>,
    }

    impl RevisionWindow {
        pub fn new(
            title: String,
            task: nori_signals::Task<Result<Project, String>>,
            runtime: &Runtime,
            app_settings: app_settings::SharedSettings,
            render_prefs: ReadSignal<app_settings::SettingsSnapshot>,
            mount: &nori_ui::Mount,
        ) -> Self {
            let (rail_visible, guides) = playback_visibility(runtime, &render_prefs);
            Self {
                controls: crate::view::editor::PlaybackControls::new(
                    mount,
                    app_settings.clone(),
                    guides,
                ),
                rail_visible,
                title,
                app_settings,
                render_prefs,
                loading: Some(task),
                playback: None,
                error: None,
            }
        }
        pub fn poll(&mut self, window: &winit::window::Window) -> bool {
            if let Some(project) = self.loading.as_ref().and_then(nori_signals::Task::try_take) {
                self.loading = None;
                match project.and_then(|project| Playback::new(project, &self.app_settings)) {
                    Ok(playback) => {
                        self.title = format!("{} — {}", playback.project.borrow().name, self.title);
                        window.set_title(&format!(
                            "{} — {}",
                            self.title,
                            shrimply_i18n::text("Read Only")
                        ));
                        self.playback = Some(playback);
                    }
                    Err(message) => self.error = Some(message),
                }
                return true;
            }
            let Some(playback) = self.playback.as_mut() else {
                return false;
            };
            let changed = playback_state::tick(&playback.state);
            if let Some(error) = playback.audio.take_failure() {
                playback_state::set_playing(&playback.state, false);
                self.error = Some(error);
                return true;
            }
            playback.video.poll() || changed || playback_state::snapshot(&playback.state).playing
        }
    }

    pub struct Playback {
        pub state: playback_state::SharedPlaybackState,
        project: Rc<RefCell<Project>>,
        audio: Rc<shrimply_audio_engine::AudioPlayer>,
        pub video: Video,
    }

    impl Playback {
        fn new(
            project: Project,
            app_settings: &app_settings::SharedSettings,
        ) -> Result<Self, String> {
            let state = playback_state::new(project.duration(), project.fps);
            let project = Rc::new(RefCell::new(project));
            let audio = crate::app::session::connect_audio(&project, &state, Arc::default())?;
            let video = Video::new(&project, &state, app_settings, None);
            Ok(Self {
                state,
                project,
                audio,
                video,
            })
        }

        pub fn preview(&mut self) -> ProjectPreview<'_> {
            let (video, surface) = self.video.parts();
            ProjectPreview {
                project: &self.project,
                playback_state: &self.state,
                selection: None,
                video,
                surface,
                preview_text: None,
                shared_extent: Vec2::ZERO,
                fullscreen: false,
            }
        }
    }

    impl Drop for Playback {
        fn drop(&mut self) {
            playback_state::set_playing(&self.state, false);
            self.video.frame = None;
        }
    }
}
