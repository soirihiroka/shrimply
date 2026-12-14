use super::*;
use crate::items::*;
use crate::timeline_operation::SequenceTimeline;
use project::FontFamily;
use selection_state::SharedSelectionState;
use shrimply_player_core::{self as player_state, ProjectChange, SharedPlayerState};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

mod context_edits;
pub use context_edits::{ClipSpeedAdjustment, ClipboardPaste};
mod context_menu;
pub use context_menu::TimelineContextTarget;
#[cfg(not(target_arch = "wasm32"))]
mod drop_preview;
mod frame;
mod input;
mod keyboard;
pub use keyboard::{KeyAction, TrackDeletion};
mod placement;
pub mod pointer;
mod scrolling;
mod track_import;
pub use track_import::TrackAddOutcome;
#[cfg(not(target_arch = "wasm32"))]
mod waveforms;
pub use input::{Event, PointerButton, PointerState, Requests};

#[derive(Clone, Copy, Default)]
pub enum RulerBackdrop {
    #[default]
    Opaque,
    ScrollShadow,
    GaussianBlur,
}

#[derive(Clone, Copy)]
pub(super) struct TouchButtonState {
    pub button: TrackButtonId,
    pub bounds: Rect,
    pub cancelled: bool,
}

#[derive(Default)]
pub(super) struct ActiveDrags {
    pub dragged_group: Option<DraggedGroup>,
    pub folded_drag: Option<folded_sequence::FoldedDrag>,
    pub move_preview: drawing::MovePreview,
    pub resize_drag: Option<ResizeDrag>,
    pub transition_drag: Option<TransitionDrag>,
    pub clip_transition_drag: Option<ClipTransitionDrag>,
    pub cut_preview: Option<TimelineCut>,
}

#[derive(Default)]
pub(super) struct TrackControlsState {
    pub buttons: HashMap<TrackButtonId, nori::button::Button>,
    pub hovered: Option<TrackButtonId>,
    pub pressed: Option<TrackButtonId>,
    pub pressed_selection: Option<TrackKey>,
    pub animating: bool,
}

#[derive(Default)]
pub(super) struct ScrollState {
    pub pending: Vec<TimelineScrollEvent>,
    pub overscroll: Option<TimelineOverscroll>,
    pub horizontal: nori::slider::Lifecycle,
    pub vertical: nori::slider::Lifecycle,
}

#[derive(Default)]
pub(super) struct PointerInput {
    pub modifiers: TimelineModifiers,
    pub pos: Option<Vec2>,
    pub touch_input: nori::input::TouchInput,
    pub touch_button: Option<TouchButtonState>,
    pub touch_selection: Option<selection_state::SelectionSnapshot>,
    pub touch_playhead: Option<Time>,
    pub touch_playing: Option<bool>,
    pub software_cursor: Option<TimelineSoftwareCursor>,
    pub press_origin: Option<Vec2>,
    pub release_pos: Option<Vec2>,
    pub touch: bool,
    pub suppress_double_click_selection: bool,
    pub primary_pressed: bool,
    pub primary_down: bool,
    pub primary_released: bool,
    pub middle_pressed: bool,
    pub middle_down: bool,
    pub middle_released: bool,
}

impl PointerInput {
    pub(super) fn finish_frame(&mut self) {
        self.primary_pressed = false;
        self.primary_released = false;
        self.release_pos = None;
        self.middle_pressed = false;
        self.middle_released = false;
    }

    pub(super) fn clear_touch_snapshot(&mut self) {
        self.touch_selection = None;
        self.touch_playhead = None;
        self.touch_playing = None;
    }
}

#[derive(Default)]
pub(super) struct PendingRequests {
    pub context_menu: Option<(Vec2, bool)>,
    pub track_toggle: Option<TrackKey>,
    pub sequence_toggle: Option<Vec<uuid::Uuid>>,
    pub track_add_menu: Option<TrackAddMenuRequest>,
    pub audio_record: Option<TrackRecordingRequest>,
    pub video_record: Option<TrackRecordingRequest>,
    pub pause_playback: bool,
    pub seek: Option<Time>,
}

/// Owns timeline interaction, drawing, selection, media jobs and subscription lifetime.
pub struct Scene {
    ruler_backdrop: RulerBackdrop,
    theme: Option<nori_ui::ResolvedTheme>,
    snap_enabled: bool,
    beat_grid_enabled: bool,
    snap_radius_px: f64,
    cut_enabled: bool,
    pub drag_collision_mode: DragCollisionMode,
    started_at: Instant,
    scroll: ScrollState,
    pointer: PointerInput,
    view: TimelineViewState,
    show_tools: bool,
    show_track_controls: bool,
    show_audio_monitor: bool,
    tools_progress: f64,
    audio_monitor_progress: f64,
    controls_animation: Option<(Instant, f64, f64, f64)>,
    pending: PendingRequests,
    pub(crate) recording_available: (bool, bool),
    audio_source: Option<String>,
    pub(crate) video_source: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    active_audio_recording: Option<crate::recording::AudioRecording>,
    pub(crate) active_caption_speech: Option<crate::caption_speech::Job>,
    pub(crate) caption_speech_updates: std::collections::VecDeque<crate::caption_speech::Update>,
    track_content_height: f64,
    last_playhead_position: Option<Time>,
    initial_center: Option<Time>,
    controls: TrackControlsState,
    drags: ActiveDrags,
    clipboard: Option<Rc<TimelineClipboard>>,
    pub property_clipboard: shrimply_property_transfer::SharedClipboard,
    #[cfg(target_arch = "wasm32")]
    pub media_info: HashMap<std::path::PathBuf, Arc<import::MediaInfo>>,
    import_preview: Option<TimelineImportPreview>,
    scratch: nori_ui::frame::FrameArena,
    waveform_demand: RefCell<hashbrown::HashSet<uuid::Uuid>>,
    #[cfg(not(target_arch = "wasm32"))]
    waveforms: waveforms::Waveforms,
    #[cfg(not(target_arch = "wasm32"))]
    beats: BeatMap,
    #[cfg(not(target_arch = "wasm32"))]
    beats_revision: u64,
    #[cfg(target_arch = "wasm32")]
    pub waveforms: WaveformMap,
    pub snap_repository: crate::snapping::SnapRepo,
    snapping_cache: crate::snapping::Cache,
    source_events: Arc<shrimply_project_document::source_events::Change>,
    #[cfg(target_arch = "wasm32")]
    pub recording_key: Option<TrackKey>,
    pub default_visual_duration: Time,
    pub default_text_font_family: FontFamily,
    pub(crate) project: Rc<RefCell<Project>>,
    pub(crate) player: SharedPlayerState,
    pub(crate) selection: SharedSelectionState,
    preferences: SharedPreferences,
    #[cfg(not(target_arch = "wasm32"))]
    performance: crate::performance::State,
    #[cfg(not(target_arch = "wasm32"))]
    beat_updates: mpsc::Receiver<(uuid::Uuid, audio::beat::BeatUpdate)>,
    #[cfg(not(target_arch = "wasm32"))]
    beat_cancel: Arc<AtomicBool>,
    media_refresh: Rc<MediaRefresh>,
    viewport: Rect,
    context: context_menu::Context,
    #[cfg(not(target_arch = "wasm32"))]
    drop_preview: Option<drop_preview::DropPreview>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) external_imports: crate::import_queue::ImportQueue,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) external_downloads:
        std::collections::VecDeque<crate::external_content::PendingDownload>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) external_import_events:
        std::collections::VecDeque<crate::external_content::ExternalImportEvent>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) external_owned_files:
        HashMap<crate::import_queue::BatchId, Vec<crate::external_content::OwnedFile>>,
    pub(crate) pending_errors: std::collections::VecDeque<String>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) wake: Option<Arc<dyn Fn() + Send + Sync>>,
    revision: u64,
    timeline_end: Time,
    expanded_paths: Vec<Vec<uuid::Uuid>>,
}

#[derive(Default)]
struct MediaRefresh {
    overlay: Cell<bool>,
    redraw: Cell<bool>,
    preferences: Cell<bool>,
    waveforms: Cell<bool>,
    #[cfg(not(target_arch = "wasm32"))]
    beats: Cell<bool>,
}

#[derive(Clone, Copy, Default)]
pub struct TimelineModifiers {
    pub ctrl: bool,
    pub shift: bool,
}

pub struct TrackAddMenuRequest {
    pub key: TrackKey,
    pub touch: bool,
    pub point: Vec2,
    pub button_bounds: Option<Rect>,
    pub import_targets: Vec<TrackKey>,
    pub position: Time,
}

#[derive(Clone, Copy)]
pub struct TrackRecordingRequest {
    pub key: TrackKey,
    pub position: Time,
}

pub(crate) fn project_change_for_kinds(
    duration: Option<Time>,
    kinds: impl IntoIterator<Item = TrackKind>,
    inspector: bool,
    audio_waveforms: bool,
) -> ProjectChange {
    let mut change = ProjectChange {
        duration,
        inspector,
        ..Default::default()
    };
    for kind in kinds {
        match kind {
            TrackKind::Comment => {}
            TrackKind::Caption => change.captions = true,
            TrackKind::Video => change.video = true,
            TrackKind::Audio => {
                change.audio = true;
                change.audio_waveforms |= audio_waveforms;
            }
        }
    }
    change
}

impl Scene {
    pub fn set_theme(&mut self, theme: nori_ui::ResolvedTheme) {
        self.theme = Some(theme);
        self.ruler_backdrop = match theme.style {
            nori_ui::Style::LiquidGlass => RulerBackdrop::GaussianBlur,
            _ => RulerBackdrop::ScrollShadow,
        };
    }

    pub fn focused_video_address(&self) -> Option<project::ItemAddress> {
        selection_state::focused_video_address(&self.selection, &self.project.borrow())
    }

    pub fn set_recording_available(&mut self, audio: bool, video: bool) {
        self.recording_available = (audio, video);
    }

    pub fn audio_monitor_progress(&self) -> f64 {
        self.audio_monitor_progress
    }

    pub fn tools_progress(&self) -> f64 {
        self.tools_progress
    }

    pub(super) fn cancel_scrollbars(&mut self) {
        self.scroll.horizontal.cancel_scroll();
        self.scroll.vertical.cancel_scroll();
    }

    pub fn next_redraw(&self) -> Option<nori::animation::Instant> {
        [
            self.scroll.horizontal.fade_deadline(),
            self.scroll.vertical.fade_deadline(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn new(
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        selection: SharedSelectionState,
        preferences: SharedPreferences,
        property_clipboard: shrimply_property_transfer::SharedClipboard,
        #[cfg(not(target_arch = "wasm32"))]
        playback_performance: playback_performance::SharedCollector,
    ) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (_, beat_updates) = mpsc::channel();
        let media_refresh = Rc::new(MediaRefresh {
            redraw: Cell::new(true),
            #[cfg(not(target_arch = "wasm32"))]
            beats: Cell::new(true),
            ..Default::default()
        });
        let refresh_alive = Rc::downgrade(&media_refresh);
        let refresh_request = refresh_alive.clone();
        player_state::connect_while_alive_named(
            &player,
            "timeline media refresh",
            move || refresh_alive.strong_count() > 0,
            move |event| {
                let Some(request) = refresh_request.upgrade() else {
                    return;
                };
                let player_state::PlayerEvent::Project(change) = event else {
                    request.overlay.set(true);
                    return;
                };
                request.redraw.set(true);
                if change.audio
                    || change.audio_waveforms
                    || change.frame_rate.is_some()
                    || change.remote_media_reconnected
                {
                    request.waveforms.set(true);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if change.audio || change.audio_beats {
                    request.beats.set(true);
                }
            },
        );
        let refresh_request = Rc::downgrade(&media_refresh);
        selection_state::connect_named(&selection, "timeline redraw", move || {
            if let Some(request) = refresh_request.upgrade() {
                request.redraw.set(true);
            }
        });
        let refresh_request = Rc::downgrade(&media_refresh);
        preferences::connect(&preferences, move |_snapshot| {
            #[cfg(not(target_arch = "wasm32"))]
            shrimply_video_recording::live_preview::set_enabled(_snapshot.preview_video_recording);
            if let Some(request) = refresh_request.upgrade() {
                request.preferences.set(true);
                request.redraw.set(true);
            }
        });

        let snapshot = preferences::snapshot(&preferences);
        #[cfg(not(target_arch = "wasm32"))]
        shrimply_video_recording::live_preview::set_enabled(snapshot.preview_video_recording);
        let tools = ToolState::from_preferences(&snapshot);
        let (view, initial_center, timeline_end, expanded_paths) = {
            let p = project.borrow();
            let mut view = TimelineViewState {
                track_index_width: crate::math::track_index_width(&p),
                track_controls_progress: f64::from(u8::from(
                    snapshot.editor_layout.timeline_track_controls_visible,
                )),
                ..Default::default()
            };
            view.restore_zoom(p.timeline_zoom);
            let center = view.initialized.then_some(p.cursor_position).flatten();
            (
                view,
                center,
                folded_sequence::expanded_timeline_end(&p),
                p.expanded_sequence_paths.clone(),
            )
        };
        let revision = player_state::snapshot(&player).revision;
        #[cfg(not(target_arch = "wasm32"))]
        let performance =
            crate::performance::State::new(project.clone(), player.clone(), playback_performance);
        Self {
            ruler_backdrop: RulerBackdrop::default(),
            theme: None,
            show_tools: snapshot.editor_layout.timeline_tools_visible,
            show_track_controls: snapshot.editor_layout.timeline_track_controls_visible,
            show_audio_monitor: snapshot.editor_layout.timeline_audio_monitor_visible,
            tools_progress: f64::from(u8::from(snapshot.editor_layout.timeline_tools_visible)),
            audio_monitor_progress: f64::from(u8::from(
                snapshot.editor_layout.timeline_audio_monitor_visible,
            )),
            controls_animation: None,
            snap_enabled: tools.magnet,
            beat_grid_enabled: tools.beat_grid,
            snap_radius_px: f64::from(snapshot.timeline_snap_radius_px),
            cut_enabled: tools.cursor == CursorTool::Cut,
            drag_collision_mode: tools.drag_collision,
            started_at: Instant::now(),
            scroll: Default::default(),
            pointer: Default::default(),
            view,
            pending: Default::default(),
            recording_available: (
                cfg!(not(target_arch = "wasm32")),
                cfg!(not(target_arch = "wasm32")),
            ),
            audio_source: None,
            video_source: None,
            #[cfg(not(target_arch = "wasm32"))]
            active_audio_recording: None,
            active_caption_speech: None,
            caption_speech_updates: Default::default(),
            track_content_height: 0.0,
            last_playhead_position: None,
            initial_center,
            controls: Default::default(),
            drags: Default::default(),
            clipboard: None,
            property_clipboard,
            #[cfg(target_arch = "wasm32")]
            media_info: Default::default(),
            import_preview: None,
            scratch: Default::default(),
            waveform_demand: RefCell::new(hashbrown::HashSet::new()),
            #[cfg(not(target_arch = "wasm32"))]
            waveforms: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            beats: BeatMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            beats_revision: 0,
            #[cfg(target_arch = "wasm32")]
            waveforms: WaveformMap::new(),
            snap_repository: Default::default(),
            snapping_cache: Default::default(),
            source_events: shrimply_project_document::source_events::Change::subscribe(),
            #[cfg(target_arch = "wasm32")]
            recording_key: None,
            default_visual_duration: snapshot.default_visual_duration,
            default_text_font_family: snapshot.default_text_font_family,
            project,
            player,
            selection,
            preferences,
            #[cfg(not(target_arch = "wasm32"))]
            performance,
            #[cfg(not(target_arch = "wasm32"))]
            beat_updates,
            #[cfg(not(target_arch = "wasm32"))]
            beat_cancel: Arc::new(AtomicBool::new(false)),
            media_refresh,
            viewport: Rect::from_min_size(Vec2::ZERO, Vec2::ZERO),
            context: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            drop_preview: None,
            #[cfg(not(target_arch = "wasm32"))]
            external_imports: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            external_downloads: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            external_import_events: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            external_owned_files: HashMap::new(),
            pending_errors: Default::default(),
            wake: None,
            revision,
            timeline_end,
            expanded_paths,
        }
    }

    pub(crate) fn commit_project_edit(
        &self,
        edited: Project,
        label: &str,
        change: ProjectChange,
    ) -> Result<(), String> {
        project::commit_edit_checked(&edited, label)?;
        let duration = edited.duration();
        *self.project.borrow_mut() = edited;
        player_state::refresh_project(
            &self.player,
            ProjectChange {
                duration: change.duration.or(Some(duration)),
                ..change
            },
        );
        Ok(())
    }

    pub(super) fn clear_active_drags(&mut self) {
        self.drags = Default::default();
        self.view.selection = None;
    }

    pub fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.performance.set_wake(Arc::downgrade(&wake));
        self.source_events.set_wake(Arc::downgrade(&wake));
        self.wake = Some(wake);
    }

    pub fn tracks_changed(&mut self) -> bool {
        self.tracks_pending() || (self.media_refresh.overlay.get() && self.follow_playhead())
    }

    fn tracks_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.media_refresh.beats.get() || !self.external_downloads.is_empty() {
            return true;
        }
        self.active_caption_speech.is_some()
            || self.redraw_pending()
            || self.source_events.pending()
    }

    fn redraw_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.active_audio_recording.is_some()
            || shrimply_editor_state::live_state::is_recording()
        {
            return true;
        }
        self.media_refresh.redraw.get() || self.tracks_animating()
    }

    fn update_snapping(&mut self, project: &Project, playhead: Time) {
        crate::snapping::update(
            project,
            self.revision,
            &mut self.snapping_cache,
            &mut self.snap_repository,
            crate::snapping::Request {
                folded_drag: self.drags.folded_drag.as_ref(),
                dragged_group: self.drags.dragged_group.as_ref(),
                resize_drag: self.drags.resize_drag.as_ref(),
                #[cfg(not(target_arch = "wasm32"))]
                beats: (self.beat_grid_enabled && self.snap_enabled).then_some((
                    &self.beats,
                    self.beats_revision,
                    self.view,
                )),
                playhead,
                distance: self
                    .snap_enabled
                    .then(|| crate::math::snap_distance(self.view, self.snap_radius_px)),
            },
        );
    }

    pub(super) fn sync_preferences(&mut self) {
        if self.media_refresh.preferences.replace(false) {
            self.apply_preferences(&preferences::snapshot(&self.preferences));
        }
    }

    fn apply_preferences(&mut self, preferences: &preferences::PreferencesSnapshot) {
        let layout = preferences.editor_layout;
        if self.show_tools != layout.timeline_tools_visible
            || self.show_track_controls != layout.timeline_track_controls_visible
            || self.show_audio_monitor != layout.timeline_audio_monitor_visible
        {
            self.controls_animation = Some((
                Instant::now(),
                self.tools_progress,
                self.view.track_controls_progress,
                self.audio_monitor_progress,
            ));
            self.show_tools = layout.timeline_tools_visible;
            self.show_track_controls = layout.timeline_track_controls_visible;
            self.show_audio_monitor = layout.timeline_audio_monitor_visible;
        }
        let tools = ToolState::from_preferences(preferences);
        self.snap_enabled = tools.magnet;
        self.beat_grid_enabled = tools.beat_grid;
        self.cut_enabled = tools.cursor == CursorTool::Cut;
        self.drag_collision_mode = tools.drag_collision;
        self.snap_radius_px = f64::from(preferences.timeline_snap_radius_px);
        self.default_visual_duration = preferences.default_visual_duration;
        self.default_text_font_family = preferences.default_text_font_family.clone();
    }

    #[cfg(target_arch = "wasm32")]
    pub fn refresh_waveforms(&mut self, attached: bool, decoded: bool) -> Option<&mut WaveformMap> {
        if self.media_refresh.waveforms.replace(false) || attached {
            self.waveforms.clear();
        } else if !decoded {
            return None;
        }
        self.media_refresh.redraw.set(true);
        Some(&mut self.waveforms)
    }

    pub fn inspect_waveform(&mut self, id: Option<uuid::Uuid>) -> WaveformState<'_> {
        #[cfg(not(target_arch = "wasm32"))]
        self.waveforms.inspect(id);
        let Some(id) = id else {
            return WaveformState::Loaded(None);
        };
        #[cfg(not(target_arch = "wasm32"))]
        let waves = {
            if self.sync_waveforms() {
                self.media_refresh.redraw.set(true);
            }
            if self.waveforms.pending_inspection().is_some() {
                self.waveforms.request(
                    &self.project.borrow(),
                    &hashbrown::HashSet::new(),
                    self.wake.clone(),
                );
            }
            &self.waveforms.values
        };
        #[cfg(target_arch = "wasm32")]
        let waves = &self.waveforms;
        WaveformState::lookup(waves, id)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn sync_waveforms(&mut self) -> bool {
        if self.media_refresh.waveforms.replace(false) {
            self.waveforms.refresh(&self.project.borrow());
        }
        self.waveforms.poll()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reload_beats(&mut self) {
        self.beat_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.beat_cancel = Arc::clone(&cancel);
        let (sender, receiver) = mpsc::channel();
        self.beat_updates = receiver;
        let snapshot = self.project.borrow().clone();
        audio::beat::begin_loading(&snapshot);
        audio::beat::retain_enabled(&mut self.beats, &snapshot);
        self.beats_revision = self.beats_revision.wrapping_add(1);
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            audio::beat::load_project_beats_cancellable(
                &snapshot,
                || cancel.load(Ordering::Relaxed),
                |key, update| {
                    let _ = sender.send((key, update));
                    if let Some(wake) = &wake {
                        wake();
                    }
                },
            );
            drop(sender);
            if let Some(wake) = &wake {
                wake();
            }
        });
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        if self.view.drag_mode == DragMode::Seek {
            player_state::set_scrubbing(&self.player, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.beat_cancel.store(true, Ordering::Relaxed);
            if let Some(recording) = self.active_audio_recording.take() {
                player_state::set_playing(&self.player, false);
                if let Err(error) = recording.finish(&self.project, &self.player) {
                    tracing::error!(%error, "Could not finish active timeline audio recording");
                }
            }
        }
    }
}
