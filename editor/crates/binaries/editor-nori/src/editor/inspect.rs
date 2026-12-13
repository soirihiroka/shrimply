//! The inspector and main preview share a playback clock, but render different content.
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::gpu::VideoStream;
use panko_core::Time;
use shrimply_inspector_core::InspectorTarget;
use shrimply_inspector_core::preview;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_preview_render_core::CaptureTarget;
use shrimply_project_document::project::ItemRef;

#[cfg(target_os = "macos")]
use shrimply_preview_render_metal::{spawn_inspection_worker, spawn_snapshot_worker};
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
use shrimply_preview_render_vulkan::worker::{spawn_inspection_worker, spawn_snapshot_worker};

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
    revision: Option<u64>,
    pub range: Option<[Time; 2]>,
    pub audio: Option<uuid::Uuid>,
    pub text: Option<String>,
}

impl Inspection {
    // Resolve a track once per edit. Seeking through a cut must not replace
    // the audio clip or its slider range in the middle of the gesture.
    fn refresh(&mut self, session: &EditorSession) {
        let state = player_state::snapshot(&session.player_state);
        if self.revision == Some(state.revision) {
            return;
        }
        self.revision = Some(state.revision);
        let project = session.project.borrow();
        if self.video.is_some() {
            self.range = preview::playback_range(&project, &self.target, state.position);
            return;
        }
        self.audio = None;
        self.range = None;
        self.text = None;
        if let Some((item, (start, end))) =
            preview::preview_item(&project, &self.target, state.position)
        {
            match item {
                ItemRef::Audio(audio) => {
                    self.range = Some([start, end]);
                    if shrimply_timeline_nori::audio::waveform::supports(audio) {
                        self.audio = Some(audio.id);
                    }
                }
                item => self.text = preview::text(item).map(str::to_owned),
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Video {
    pub(crate) media: PreviewMedia<VideoFrame>,
    surface: Surface,
    frame: Option<VideoFrame>,
    stream: VideoStream,
    pub pending: bool,
    pub error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Video {
    fn new(session: &EditorSession, capture: CaptureTarget) -> Self {
        let media = PreviewMedia::new(
            session.project.clone(),
            session.player_state.clone(),
            None,
            session.preferences.clone(),
            true,
            move |project, config, _| spawn_inspection_worker(project, config, capture),
        );
        Self::from_media(media, &session.selection_state)
    }

    fn from_media(
        media: PreviewMedia<VideoFrame>,
        selection: &timeline::selection_state::SharedSelectionState,
    ) -> Self {
        Self {
            media,
            surface: Surface::new(selection),
            frame: None,
            stream: Default::default(),
            pending: true,
            error: None,
        }
    }

    pub fn poll(&mut self) -> bool {
        let update = self
            .media
            .poll_with_surface(|apply| apply(&mut self.surface));
        if let Some(message) = update.errors.into_iter().next() {
            self.error = Some(message);
            self.pending = false;
            return true;
        }
        match update.visual {
            Some(VideoEvent::Frame { frame, loading, .. }) => {
                self.frame = Some(frame);
                self.pending = loading;
            }
            Some(VideoEvent::Clear { .. }) => {
                self.frame = None;
                self.pending = false;
            }
            _ => return false,
        }
        self.error = None;
        true
    }

    pub fn draw(
        &mut self,
        gpu: &mut Gpu,
        canvas: &Canvas,
        bounds: Rect,
        scale: f32,
        prefs: &preferences::PreferencesSnapshot,
    ) -> Result<(), String> {
        let sampling = video_sampling(
            &self.media,
            self.frame.as_ref(),
            bounds.size(),
            bounds.size(),
            scale,
            prefs,
        );
        if let Some(view) = gpu.video_view(
            self.frame.as_ref(),
            sampling == ImageSampling::Trilinear,
            Some(&mut self.stream),
        )? {
            canvas.image_view_premultiplied(ika_rect(bounds), &view, 1., sampling);
        }
        Ok(())
    }
}

impl Editor {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn stop_previews(&mut self) {
        self.inspect(false);
        self.frame = None;
        self.media.stop_and_wait();
        for worker in self.retiring.drain(..) {
            worker.stop_and_wait();
        }
    }

    pub fn inspect(&mut self, visible: bool) {
        if self.inspection.as_ref().map(|i| &i.target) == visible.then_some(&self.document.target) {
            if let Some(inspection) = &mut self.inspection {
                inspection.refresh(&self.session);
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(old) = self.inspection.take()
            && let Some(video) = old.video
            && !video.media.poll_stopped()
        {
            self.retiring.push(video.media);
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.inspection = None;
        }
        if visible {
            let target = self.document.target.clone();
            #[cfg(target_arch = "wasm32")]
            let video = (preview::media_kind(&target)
                == Some(shrimply_project_document::project::ItemKind::Video))
            .then(|| Video::inspection(target.clone()));
            #[cfg(not(target_arch = "wasm32"))]
            let video =
                preview::capture_target(&target).map(|capture| Video::new(&self.session, capture));
            let mut inspection = Inspection {
                target,
                video,
                revision: None,
                range: None,
                audio: None,
                text: None,
            };
            inspection.refresh(&self.session);
            self.inspection = Some(inspection);
        }
        self.layers.inspector.invalidate();
    }
}

pub struct Transport<'a> {
    pub state: &'a player_state::SharedPlayerState,
    pub range: Option<[Time; 2]>,
}

/// Freeze the clip range for the gesture. A seek can move the playhead
/// across cuts, so resolving the inspector's current clip again is incorrect.
pub struct SeekDrag {
    pub player: Player,
    pub end: u64,
    pub page: f32,
    pub pending: Option<u64>,
    state: player_state::SharedPlayerState,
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
        player_state::set_scrubbing(&self.state, false);
    }
}

impl Transport<'_> {
    pub fn begin_seek(&self, player: Player) -> SeekDrag {
        let end = self.frames().1;
        player_state::set_scrubbing(self.state, true);
        SeekDrag {
            player,
            end,
            page: self.page_frames() as f32 / end.max(1) as f32,
            pending: None,
            state: self.state.clone(),
            range: self.range,
        }
    }

    // GtkScale::with_range sets the page increment to ten 10ms steps.
    pub fn page_frames(&self) -> u64 {
        Time::from_fraction(1, 10)
            .as_frame(player_state::snapshot(self.state).frame_rate)
            .max(1)
    }

    pub fn frames(&self) -> (u64, u64) {
        let state = player_state::snapshot(self.state);
        let (position, duration) =
            shrimply_preview_render_core::playback::visible_times(state, self.range);
        (
            position.as_frame(state.frame_rate),
            duration.max(position).as_frame(state.frame_rate),
        )
    }

    pub fn seek_frame(&self, frame: u64) {
        let state = player_state::snapshot(self.state);
        if let Some(time) = panko_core::time_from_frame(frame, state.frame_rate) {
            let time = self
                .range
                .map_or(time, |[start, end]| start.saturating_add(time).min(end));
            player_state::seek_time(self.state, time);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::Project;

#[cfg(not(target_arch = "wasm32"))]
pub use revision::*;
#[cfg(not(target_arch = "wasm32"))]
mod revision {
    use super::*;
    pub struct RevisionWindow {
        pub controls: crate::view::editor::PlaybackControls,
        pub rail_visible: ReadSignal<bool>,
        preferences: preferences::SharedPreferences,
        pub render_prefs: Rc<RefCell<preferences::PreferencesSnapshot>>,
        pub title: String,
        pub started: Instant,
        loading: Option<nori_signals::Task<Result<Project, String>>>,
        pub playback: Option<Playback>,
        pub error: Option<String>,
    }

    impl RevisionWindow {
        pub fn new(
            title: String,
            task: nori_signals::Task<Result<Project, String>>,
            editor: &Editor,
            mount: &nori_ui::Mount,
        ) -> Self {
            Self {
                controls: crate::view::editor::PlaybackControls::new(
                    mount,
                    editor.session.preferences.clone(),
                    editor.guides.clone(),
                ),
                rail_visible: editor.rail_visible.clone(),
                title,
                started: Instant::now(),
                preferences: editor.session.preferences.clone(),
                render_prefs: editor.render_prefs.clone(),
                loading: Some(task),
                playback: None,
                error: None,
            }
        }
        pub fn poll(&mut self, window: &winit::window::Window) -> bool {
            if let Some(project) = self.loading.as_ref().and_then(nori_signals::Task::try_take) {
                self.loading = None;
                match project.and_then(|project| Playback::new(project, &self.preferences)) {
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
            player_state::tick(&playback.state);
            if let Some(error) = playback.audio.take_failure() {
                player_state::set_playing(&playback.state, false);
                self.error = Some(error);
                return true;
            }
            playback.video.poll()
                || playback.video.pending
                || player_state::snapshot(&playback.state).playing
        }
    }

    pub struct Playback {
        pub state: player_state::SharedPlayerState,
        project: Rc<RefCell<Project>>,
        audio: Rc<shrimply_audio_engine::AudioPlayer>,
        pub video: Video,
    }

    impl Playback {
        fn new(
            project: Project,
            preferences: &preferences::SharedPreferences,
        ) -> Result<Self, String> {
            let state = player_state::new(project.duration(), project.fps);
            let project = Rc::new(RefCell::new(project));
            let audio =
                shrimply_cross_ui_core::editor::connect_audio(&project, &state, Arc::default())?;
            let media = PreviewMedia::new(
                project.clone(),
                state.clone(),
                None,
                preferences.clone(),
                true,
                spawn_snapshot_worker,
            );
            let video = Video::from_media(media, &timeline::selection_state::new());
            Ok(Self {
                state,
                project,
                audio,
                video,
            })
        }

        pub fn preview(&mut self) -> ProjectPreview<'_> {
            ProjectPreview {
                project: &self.project,
                player_state: &self.state,
                selection: None,
                media: &self.video.media,
                surface: &mut self.video.surface,
                frame: self.video.frame.as_ref(),
                stream: Some(&mut self.video.stream),
                fullscreen: false,
            }
        }
    }

    impl Drop for Playback {
        fn drop(&mut self) {
            player_state::set_playing(&self.state, false);
            self.video.frame = None;
            self.video.media.stop_and_wait();
        }
    }
}
