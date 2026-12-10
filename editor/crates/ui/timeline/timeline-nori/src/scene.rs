use super::*;
use crate::items::*;
use crate::timeline_operation::SequenceTimeline;
use project::FontFamily;
use selection_state::SharedSelectionState;
use shrimply_player_core::{self as player_state, ProjectChange, SharedPlayerState};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

mod context_edits;
pub use context_edits::{ClipSpeedAdjustment, ClipboardPaste};
mod context_menu;
pub use context_menu::TimelineContextTarget;
mod keyboard;
pub use keyboard::{KeyAction, TrackDeletion};
mod drop_preview;
mod frame;
mod input;
use input::{TouchButtonFeedback, TouchButtonPhase};
mod track_import;
pub use input::{Event, PointerButton, PointerState, Requests};
pub mod pointer;
mod scrolling;
mod waveforms;
pub use frame::Frame;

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
    active_audio_recording: Option<crate::recording::AudioRecording>,
    pub(crate) active_video_recording: Option<crate::recording::ActiveVideoRecording>,
    pub(crate) video_recording_commands:
        std::collections::VecDeque<crate::recording::VideoRecordingCommand>,
    pub(crate) active_caption_speech: Option<crate::caption_speech::Job>,
    pub(crate) caption_speech_updates: std::collections::VecDeque<crate::caption_speech::Update>,
    pub(crate) active_transcription: Option<crate::transcription::Job>,
    pub(crate) transcription_updates: std::collections::VecDeque<crate::transcription::Update>,
    pending_pause_playback: bool,
    playhead_visibility_requested: Rc<Cell<bool>>,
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
    clipboard: Option<TimelineClipboard>,
    stabilization_handler: Option<fn(&project::VideoItem)>,
    pub property_clipboard: shrimply_property_transfer::SharedClipboard,
    import_preview: Option<TimelineImportPreview>,
    text_drop_preview: Option<crate::external_content::TextPreview>,
    cut_preview: Option<TimelineCut>,
    waveforms: waveforms::Waveforms,
    beats: BeatMap,
    pub snap_repository: crate::snapping::SnapRepo,
    snapping_cache: crate::snapping::Cache,
    source_events: Arc<shrimply_project_document::source_events::Change>,
    pub default_visual_duration: Time,
    pub default_text_font_family: FontFamily,
    pub(crate) project: Rc<RefCell<Project>>,
    pub(crate) player: SharedPlayerState,
    pub(crate) selection: SharedSelectionState,
    preferences: SharedPreferences,
    performance: crate::performance::State,
    beat_updates: mpsc::Receiver<(uuid::Uuid, audio::beat::BeatUpdate)>,
    beat_cancel: Arc<AtomicBool>,
    media_refresh: Rc<MediaRefresh>,
    viewport: Rect,
    context: context_menu::Context,
    drop_preview: Option<drop_preview::DropPreview>,
    pub(crate) external_imports: crate::import_queue::ImportQueue,
    pub(crate) external_downloads:
        std::collections::VecDeque<crate::external_content::PendingDownload>,
    pub(crate) external_import_events:
        std::collections::VecDeque<crate::external_content::ExternalImportEvent>,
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
        playback_performance: playback_performance::SharedCollector,
    ) -> Self {
        let (_, beat_updates) = mpsc::channel();
        let playhead_visibility_requested = Rc::new(Cell::new(false));
        let visibility_alive = Rc::downgrade(&playhead_visibility_requested);
        let visibility_request = visibility_alive.clone();
        player_state::connect_while_alive_named(
            &player,
            "timeline playhead visibility",
            move || visibility_alive.strong_count() > 0,
            move |event| {
                if matches!(event, player_state::PlayerEvent::State(_))
                    && let Some(request) = visibility_request.upgrade()
                {
                    request.set(true);
                }
            },
        );
        let media_refresh = Rc::new(MediaRefresh {
            redraw: Cell::new(true),
            waveforms: Cell::new(false),
            beats: Cell::new(true),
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
                request.redraw.set(true);
                if let player_state::PlayerEvent::Project(change) = event {
                    if change.audio
                        || change.audio_waveforms
                        || change.frame_rate.is_some()
                        || change.remote_media_reconnected
                    {
                        request.waveforms.set(true);
                    }
                    request
                        .beats
                        .set(request.beats.get() || change.audio || change.audio_beats);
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
        preferences::connect(&preferences, move |snapshot| {
            shrimply_video_recording::live_preview::set_enabled(snapshot.preview_video_recording);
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
        let performance =
            crate::performance::State::new(project.clone(), player.clone(), playback_performance);
        Self {
            options: Options::default(),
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
            recording_available: (true, true),
            audio_source: None,
            video_source: None,
            active_audio_recording: None,
            active_video_recording: None,
            video_recording_commands: std::collections::VecDeque::new(),
            active_caption_speech: None,
            caption_speech_updates: std::collections::VecDeque::new(),
            active_transcription: None,
            transcription_updates: std::collections::VecDeque::new(),
            pending_pause_playback: false,
            playhead_visibility_requested: playhead_visibility_requested.clone(),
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
            import_preview: None,
            text_drop_preview: None,
            cut_preview: None,
            waveforms: waveforms::Waveforms::default(),
            beats: BeatMap::new(),
            snap_repository: crate::snapping::SnapRepo::default(),
            snapping_cache: crate::snapping::Cache::default(),
            source_events: shrimply_project_document::source_events::Change::subscribe(),
            default_visual_duration: snapshot.default_visual_duration,
            default_text_font_family: snapshot.default_text_font_family,
            project,
            player,
            selection,
            preferences,
            performance,
            beat_updates,
            beat_cancel: Arc::new(AtomicBool::new(false)),
            media_refresh,
            viewport: Rect::from_min_size(Vec2::ZERO, Vec2::ZERO),
            context: context_menu::Context::default(),
            drop_preview: None,
            external_imports: crate::import_queue::ImportQueue::default(),
            external_downloads: std::collections::VecDeque::new(),
            external_import_events: std::collections::VecDeque::new(),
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
        self.performance.set_wake(Arc::downgrade(&wake));
        self.source_events.set_wake(Arc::downgrade(&wake));
        self.wake = Some(wake);
    }

    /// Whether an on-demand host should request another native display frame.
    pub fn wants_frame(&self) -> bool {
        self.redraw_pending()
            || self.media_refresh.beats.get()
            || self.source_events.pending()
            || self.active_caption_speech.is_some()
            || self.active_transcription.is_some()
            || !self.external_downloads.is_empty()
    }

    fn redraw_pending(&self) -> bool {
        self.media_refresh.redraw.get()
            || self.suspended
            || self.active_audio_recording.is_some()
            || self.active_video_recording.is_some()
            || shrimply_editor_state::live_state::is_recording()
            || self.animating()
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
                beats: if self.beat_grid_enabled && self.snap_enabled {
                    beat_grid::snap_targets(project, &self.beats, self.view)
                } else {
                    Vec::new()
                },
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
    fn sync_waveforms(&mut self) -> bool {
        if self.media_refresh.waveforms.replace(false) {
            self.waveforms.refresh(&self.project.borrow());
        }
        self.waveforms.poll()
    }

    pub(crate) fn demand_waveforms(
        &mut self,
        items: impl Iterator<Item = uuid::Uuid>,
    ) -> &WaveformMap {
        self.sync_waveforms();
        self.waveforms
            .explicit
            .extend(items.filter(|id| !self.waveforms.values.contains_key(id)));
        if !self.waveforms.explicit.is_empty() && !self.waveforms.loading() {
            self.waveforms.request(
                &self.project.borrow(),
                &hashbrown::HashSet::new(),
                self.wake.clone(),
            );
        }
        &self.waveforms.values
    }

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
        self.beat_cancel.store(true, Ordering::Relaxed);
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
        if self.active_video_recording.is_some() {
            player_state::set_playing(&self.player, false);
        }
    }
}
