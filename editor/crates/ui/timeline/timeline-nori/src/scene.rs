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
mod keyboard;
pub use keyboard::{KeyAction, TrackDeletion};
#[cfg(not(target_arch = "wasm32"))]
mod drop_preview;
mod frame;
mod input;
use input::{TouchButtonFeedback, TouchButtonPhase};
mod placement;
mod track_import;
pub use input::{Event, PointerButton, PointerState, Requests};
pub mod pointer;
mod scrolling;
#[cfg(not(target_arch = "wasm32"))]
mod waveforms;

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub ruler_backdrop: RulerBackdrop,
}

#[derive(Clone, Copy, Default)]
pub enum RulerBackdrop {
    #[default]
    Opaque,
    ScrollShadow,
    GaussianBlur,
}

/// Owns timeline interaction, drawing, selection, media jobs and subscription lifetime.
/// Native hosts supply a canvas and translate OS events; no GPU context is stored here.
pub struct Scene {
    options: Options,
    theme: Option<nori_ui::ResolvedTheme>,
    snap_enabled: bool,
    beat_grid_enabled: bool,
    snap_radius_px: f64,
    cut_enabled: bool,
    pub drag_collision_mode: DragCollisionMode,
    suppress_double_click_selection: bool,
    started_at: Instant,
    pending_scrolls: Vec<TimelineScrollEvent>,
    overscroll: Option<TimelineOverscroll>,
    horizontal_scrollbar: nori::slider::Lifecycle,
    vertical_scrollbar: nori::slider::Lifecycle,
    modifiers: TimelineModifiers,
    pointer_pos: Option<Vec2>,
    touch_input: nori::input::TouchInput,
    touch_button_feedback: Option<TouchButtonFeedback>,
    button_feedback_owner: uuid::Uuid,
    button_feedback_serial: u64,
    native_button_indication: bool,
    pending_context_menu: Option<(Vec2, bool)>,
    touch_selection: Option<selection_state::SelectionSnapshot>,
    touch_playhead: Option<Time>,
    touch_playing: Option<bool>,
    software_cursor: Option<TimelineSoftwareCursor>,
    pointer_press_origin: Option<Vec2>,
    pointer_release_pos: Option<Vec2>,
    pointer_touch: bool,
    primary_pressed: bool,
    primary_down: bool,
    primary_released: bool,
    middle_pressed: bool,
    middle_down: bool,
    middle_released: bool,
    view: TimelineViewState,
    show_tools: bool,
    show_track_controls: bool,
    show_audio_monitor: bool,
    tools_progress: f64,
    audio_monitor_progress: f64,
    controls_animation: Option<(Instant, f64, f64, f64)>,
    pending_track_toggle: Option<TrackKey>,
    pending_sequence_toggle: Option<Vec<uuid::Uuid>>,
    pending_track_add_menu: Option<TrackAddMenuRequest>,
    pending_audio_record: Option<TrackRecordingRequest>,
    pending_video_record: Option<TrackRecordingRequest>,
    pub(crate) recording_available: (bool, bool),
    audio_source: Option<String>,
    pub(crate) video_source: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    active_audio_recording: Option<crate::recording::AudioRecording>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) active_video_recording: Option<crate::recording::ActiveVideoRecording>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) video_recording_commands:
        std::collections::VecDeque<crate::recording::VideoRecordingCommand>,
    pub(crate) active_caption_speech: Option<crate::caption_speech::Job>,
    pub(crate) caption_speech_updates: std::collections::VecDeque<crate::caption_speech::Update>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) active_transcription: Option<crate::transcription::Job>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) transcription_updates: std::collections::VecDeque<crate::transcription::Update>,
    pending_pause_playback: bool,
    track_content_height: f64,
    last_playhead_position: Option<Time>,
    initial_center: Option<Time>,
    track_buttons: HashMap<TrackButtonId, nori::button::Button>,
    hovered_track_button: Option<TrackButtonId>,
    pressed_track_button: Option<TrackButtonId>,
    pressed_track_selection: Option<TrackKey>,
    track_controls_animating: bool,
    dragged_group: Option<DraggedGroup>,
    folded_drag: Option<folded_sequence::FoldedDrag>,
    move_preview: drawing::MovePreview,
    resize_drag: Option<ResizeDrag>,
    transition_drag: Option<TransitionDrag>,
    clip_transition_drag: Option<ClipTransitionDrag>,
    clipboard: Option<Rc<TimelineClipboard>>,
    stabilization_handler: Option<fn(&project::VideoItem)>,
    pub property_clipboard: shrimply_property_transfer::SharedClipboard,
    #[cfg(target_arch = "wasm32")]
    pub media_info: HashMap<std::path::PathBuf, Arc<import::MediaInfo>>,
    import_preview: Option<TimelineImportPreview>,
    #[cfg(not(target_arch = "wasm32"))]
    text_drop_preview: Option<crate::external_content::TextPreview>,
    cut_preview: Option<TimelineCut>,
    scratch: nori_ui::frame::FrameArena,
    #[cfg(not(target_arch = "wasm32"))]
    waveforms: waveforms::Waveforms,
    #[cfg(not(target_arch = "wasm32"))]
    beats: BeatMap,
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
    pending_seek: Option<Time>,
    suspended: bool,
    pub(crate) wake: Option<Arc<dyn Fn() + Send + Sync>>,
    revision: u64,
    timeline_end: Time,
    expanded_paths: Vec<Vec<uuid::Uuid>>,
}
#[derive(Default)]
struct MediaRefresh {
    overlay: Cell<bool>,
    redraw: Cell<bool>,
    waveforms: Cell<bool>,
    beats: Cell<bool>,
}
pub fn selected_timeline_items(selection_state: &SharedSelectionState) -> Vec<ItemKey> {
    selection_state::selected_items(selection_state)
}

pub fn selected_timeline_tracks(selection_state: &SharedSelectionState) -> Vec<TrackKey> {
    selection_state::selected_tracks(selection_state)
}

pub fn focused_timeline_transition(
    selection_state: &SharedSelectionState,
    project: &Project,
) -> Option<(crate::project::ItemAddress, TransitionSide)> {
    selection_state::focused_transition_address(selection_state, project)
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

impl Scene {
    pub fn set_theme(&mut self, theme: nori_ui::ResolvedTheme) {
        self.theme = Some(theme);
        self.options.ruler_backdrop = match theme.style {
            nori_ui::Style::LiquidGlass => RulerBackdrop::GaussianBlur,
            _ => RulerBackdrop::ScrollShadow,
        };
    }

    pub fn with_options(mut self, options: Options) -> Self {
        self.options = options;
        self
    }

    pub fn focused_video_address(&self) -> Option<project::ItemAddress> {
        selection_state::focused_video_address(&self.selection, &self.project.borrow())
    }

    pub fn set_recording_available(&mut self, audio: bool, video: bool) {
        self.recording_available = (audio, video);
    }
    pub fn show_tools(&self) -> bool {
        self.show_tools
    }
    pub fn show_track_controls(&self) -> bool {
        self.show_track_controls
    }
    pub fn show_audio_monitor(&self) -> bool {
        self.show_audio_monitor
    }
    pub fn audio_monitor_progress(&self) -> f64 {
        self.audio_monitor_progress
    }
    pub fn tools_progress(&self) -> f64 {
        self.tools_progress
    }
    pub fn track_controls_progress(&self) -> f64 {
        self.view.track_controls_progress
    }
    pub fn track_label_width(&self) -> f64 {
        self.view.label_width()
    }
    pub fn timeline_x(&self) -> f64 {
        self.view.timeline_x()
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
                request.redraw.set(true);
            }
        });
        let mut view = TimelineViewState {
            track_index_width: crate::paint::math::track_index_width(&project.borrow()),
            ..Default::default()
        };
        view.restore_zoom(project.borrow().timeline_zoom);
        let initial_center = view
            .initialized
            .then(|| project.borrow().cursor_position)
            .flatten();
        let snapshot = preferences::snapshot(&preferences);
        #[cfg(not(target_arch = "wasm32"))]
        shrimply_video_recording::live_preview::set_enabled(snapshot.preview_video_recording);
        let tools = ToolState::from_preferences(&snapshot);
        view.track_controls_progress = if snapshot.editor_layout.timeline_track_controls_visible {
            1.0
        } else {
            0.0
        };

        let timeline_end = folded_sequence::expanded_timeline_end(&project.borrow());
        let expanded_paths = project.borrow().expanded_sequence_paths.clone();
        let revision = player_state::snapshot(&player).revision;
        #[cfg(not(target_arch = "wasm32"))]
        let performance =
            crate::performance::State::new(project.clone(), player.clone(), playback_performance);
        Self {
            options: Options::default(),
            theme: None,
            show_tools: snapshot.editor_layout.timeline_tools_visible,
            show_track_controls: snapshot.editor_layout.timeline_track_controls_visible,
            show_audio_monitor: snapshot.editor_layout.timeline_audio_monitor_visible,
            tools_progress: if snapshot.editor_layout.timeline_tools_visible {
                1.0
            } else {
                0.0
            },
            audio_monitor_progress: if snapshot.editor_layout.timeline_audio_monitor_visible {
                1.0
            } else {
                0.0
            },
            controls_animation: None,
            snap_enabled: tools.magnet,
            beat_grid_enabled: tools.beat_grid,
            snap_radius_px: f64::from(snapshot.timeline_snap_radius_px),
            cut_enabled: tools.cursor == CursorTool::Cut,
            drag_collision_mode: tools.drag_collision,
            suppress_double_click_selection: false,
            started_at: Instant::now(),
            pending_scrolls: Vec::new(),
            overscroll: None,
            horizontal_scrollbar: nori::slider::Lifecycle::default(),
            vertical_scrollbar: nori::slider::Lifecycle::default(),
            modifiers: TimelineModifiers::default(),
            pointer_pos: None,
            touch_input: Default::default(),
            touch_button_feedback: None,
            button_feedback_owner: uuid::Uuid::new_v4(),
            button_feedback_serial: 0,
            native_button_indication: false,
            touch_selection: None,
            touch_playhead: None,
            touch_playing: None,
            pending_context_menu: None,
            software_cursor: None,
            pointer_press_origin: None,
            pointer_release_pos: None,
            pointer_touch: false,
            primary_pressed: false,
            primary_down: false,
            primary_released: false,
            middle_pressed: false,
            middle_down: false,
            middle_released: false,
            view,
            pending_track_toggle: None,
            pending_sequence_toggle: None,
            pending_track_add_menu: None,
            pending_audio_record: None,
            pending_video_record: None,
            recording_available: (
                cfg!(not(target_arch = "wasm32")),
                cfg!(not(target_arch = "wasm32")),
            ),
            audio_source: None,
            video_source: None,
            #[cfg(not(target_arch = "wasm32"))]
            active_audio_recording: None,
            #[cfg(not(target_arch = "wasm32"))]
            active_video_recording: None,
            #[cfg(not(target_arch = "wasm32"))]
            video_recording_commands: std::collections::VecDeque::new(),
            active_caption_speech: None,
            caption_speech_updates: std::collections::VecDeque::new(),
            #[cfg(not(target_arch = "wasm32"))]
            active_transcription: None,
            #[cfg(not(target_arch = "wasm32"))]
            transcription_updates: std::collections::VecDeque::new(),
            pending_pause_playback: false,
            track_content_height: 0.0,
            last_playhead_position: None,
            initial_center,
            track_buttons: HashMap::new(),
            hovered_track_button: None,
            pressed_track_button: None,
            pressed_track_selection: None,
            track_controls_animating: false,
            dragged_group: None,
            folded_drag: None,
            move_preview: drawing::MovePreview::default(),
            resize_drag: None,
            transition_drag: None,
            clip_transition_drag: None,
            clipboard: None,
            stabilization_handler: None,
            property_clipboard,
            #[cfg(target_arch = "wasm32")]
            media_info: Default::default(),
            import_preview: None,
            #[cfg(not(target_arch = "wasm32"))]
            text_drop_preview: None,
            cut_preview: None,
            scratch: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            waveforms: waveforms::Waveforms::default(),
            #[cfg(not(target_arch = "wasm32"))]
            beats: BeatMap::new(),
            #[cfg(target_arch = "wasm32")]
            waveforms: WaveformMap::new(),
            snap_repository: crate::snapping::SnapRepo::default(),
            snapping_cache: crate::snapping::Cache::default(),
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
            context: context_menu::Context::default(),
            #[cfg(not(target_arch = "wasm32"))]
            drop_preview: None,
            #[cfg(not(target_arch = "wasm32"))]
            external_imports: crate::import_queue::ImportQueue::default(),
            #[cfg(not(target_arch = "wasm32"))]
            external_downloads: std::collections::VecDeque::new(),
            #[cfg(not(target_arch = "wasm32"))]
            external_import_events: std::collections::VecDeque::new(),
            #[cfg(not(target_arch = "wasm32"))]
            external_owned_files: HashMap::new(),
            pending_errors: std::collections::VecDeque::new(),
            pending_seek: None,
            suspended: false,
            wake: None,
            revision,
            timeline_end,
            expanded_paths,
        }
    }
    pub fn set_stabilization_handler(&mut self, handler: fn(&project::VideoItem)) {
        self.stabilization_handler = Some(handler);
    }

    fn finish_pointer_frame(&mut self) {
        self.primary_pressed = false;
        self.primary_released = false;
        self.pointer_release_pos = None;
        self.middle_pressed = false;
        self.middle_released = false;
    }

    /// Event-driven native hosts use this to schedule completed media work.
    /// Desktop hosts may retain their existing frame-clock polling.
    pub fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.performance.set_wake(Arc::downgrade(&wake));
        self.source_events.set_wake(Arc::downgrade(&wake));
        self.wake = Some(wake);
    }

    /// Native frame clocks also need to wake for overlay-only changes.
    pub fn wants_frame(&self) -> bool {
        self.overlay_pending() || self.tracks_pending()
    }

    /// Check the retained track surface before compositing the moving overlay.
    /// A seek only invalidates tracks when it moves the visible time range.
    pub fn tracks_changed(&mut self) -> bool {
        self.tracks_pending() || (self.media_refresh.overlay.get() && self.follow_playhead())
    }

    fn tracks_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.media_refresh.beats.get()
            || self.active_transcription.is_some()
            || !self.external_downloads.is_empty()
        {
            return true;
        }
        self.active_caption_speech.is_some()
            || self.redraw_pending()
            || self.source_events.pending()
    }

    fn redraw_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.active_audio_recording.is_some()
            || self.active_video_recording.is_some()
            || shrimply_editor_state::live_state::is_recording()
        {
            return true;
        }
        self.media_refresh.redraw.get() || self.suspended || self.tracks_animating()
    }

    fn update_snapping(&mut self, project: &Project, playhead: Time) {
        crate::snapping::update(
            project,
            self.revision,
            &mut self.snapping_cache,
            &mut self.snap_repository,
            crate::snapping::Request {
                folded_drag: self.folded_drag.as_ref(),
                dragged_group: self.dragged_group.as_ref(),
                resize_drag: self.resize_drag.as_ref(),
                #[cfg(not(target_arch = "wasm32"))]
                beats: if self.beat_grid_enabled && self.snap_enabled {
                    beat_grid::snap_targets(project, &self.beats, self.view)
                } else {
                    Vec::new()
                },
                #[cfg(target_arch = "wasm32")]
                beats: Vec::new(),
                playhead,
                distance: self
                    .snap_enabled
                    .then(|| crate::math::snap_distance(self.view, self.snap_radius_px)),
            },
        );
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

    /// Inspect shares the timeline cache even when the clip is offscreen.
    pub fn inspect_waveform(&mut self, id: Option<uuid::Uuid>) -> WaveformState<'_> {
        #[cfg(not(target_arch = "wasm32"))]
        self.waveforms.inspect(id);
        let Some(id) = id else {
            return WaveformState::Loaded(None);
        };
        #[cfg(not(target_arch = "wasm32"))]
        let waves = self.demand_waveforms(std::iter::empty());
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
    pub(crate) fn demand_waveforms(
        &mut self,
        items: impl Iterator<Item = uuid::Uuid>,
    ) -> &WaveformMap {
        if self.sync_waveforms() {
            self.media_refresh.redraw.set(true);
        }
        self.waveforms
            .explicit
            .extend(items.filter(|id| !self.waveforms.values.contains_key(id)));
        if self.waveforms.pending_inspection().is_some()
            || !self.waveforms.explicit.is_empty() && !self.waveforms.loading()
        {
            self.waveforms.request(
                &self.project.borrow(),
                &hashbrown::HashSet::new(),
                self.wake.clone(),
            );
        }
        &self.waveforms.values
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
        self.beat_cancel.store(true, Ordering::Relaxed);
        #[cfg(not(target_arch = "wasm32"))]
        if self.active_audio_recording.is_some() {
            player_state::set_playing(&self.player, false);
            let recording = self
                .active_audio_recording
                .take()
                .expect("active audio recording exists");
            if let Err(error) = recording.finish(&self.project, &self.player) {
                tracing::error!(%error, "Could not finish active timeline audio recording");
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.active_video_recording.is_some() {
            player_state::set_playing(&self.player, false);
        }
    }
}
