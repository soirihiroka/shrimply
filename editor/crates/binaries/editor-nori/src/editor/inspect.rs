//! The inspector and main preview share a playback clock, but render different content.
use super::*;
use crate::gpu::VideoStream;
use panko_core::Time;
use shrimply_inspector_core::{
    InspectorTarget,
    preview::{self, Preview},
};
use shrimply_preview_render_core::CaptureTarget;

#[cfg(target_os = "macos")]
use shrimply_preview_render_metal::{spawn_inspection_worker, spawn_snapshot_worker};
#[cfg(not(target_os = "macos"))]
use shrimply_preview_render_vulkan::worker::{spawn_inspection_worker, spawn_snapshot_worker};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Player {
    Main,
    Inspect,
    Waveform,
}

pub struct Inspection {
    pub target: InspectorTarget,
    pub video: Option<Video>,
}

pub struct Video {
    pub(crate) media: PreviewMedia<VideoFrame>,
    surface: Surface,
    frame: Option<VideoFrame>,
    stream: VideoStream,
    pub pending: bool,
    pub error: Option<String>,
}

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
            return;
        }
        if let Some(old) = self.inspection.take() {
            self.inspector.set_preview_visible(&old.target, false);
            if let Some(video) = old.video
                && !video.media.poll_stopped()
            {
                self.retiring.push(video.media);
            }
        }
        if visible {
            let target = self.document.target.clone();
            let video =
                preview::capture_target(&target).map(|capture| Video::new(&self.session, capture));
            if video.is_none() {
                self.inspector.set_preview_visible(&target, true);
                self.reload_document();
            }
            self.inspection = Some(Inspection { target, video });
        }
        self.layers.inspector.invalidate();
    }

    pub fn playback_range(&self, player: Player) -> Option<[Time; 2]> {
        if player == Player::Main {
            return None;
        }
        if let Some(Preview::Waveform { range, .. }) = &self.document.preview {
            return Some(*range);
        }
        let position = player_state::snapshot(&self.session.player_state).position;
        preview::playback_range(
            &self.session.project.borrow(),
            &self.document.target,
            position,
        )
    }
}

pub struct Transport<'a> {
    pub state: &'a player_state::SharedPlayerState,
    pub range: Option<[Time; 2]>,
}

impl Transport<'_> {
    pub fn seek(&self, player: Player, bounds: Rect, x: f32) {
        let (_, count) = self.frames();
        let fraction = if player == Player::Waveform {
            ((x - bounds.left()) / bounds.width().max(1.)).clamp(0., 1.)
        } else {
            nori_ui::scale::fraction_at(bounds, nori::split::Axis::Horizontal, x)
        };
        self.seek_frame((fraction * count as f32).round() as u64);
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

use shrimply_project_document::project::Project;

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
    fn new(project: Project, preferences: &preferences::SharedPreferences) -> Result<Self, String> {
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
