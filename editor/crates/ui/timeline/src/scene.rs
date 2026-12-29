use super::*;
use crate::items::*;
use crate::timeline_operation::SequenceTimeline;
use selection_state::SharedSelectionState;
use shrimply_playback::{self as playback_state, ProjectChange, SharedPlaybackState};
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
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use drop_preview::FilePreview;
mod export_selection;
mod frame;
mod input;
mod keyboard;
mod roll;
pub use keyboard::{TimelineCommand, TrackDeletion};
mod placement;
pub(crate) use placement::ImportDrag;
pub mod pointer;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod screen_recording;
mod scrolling;
mod sequences;
mod track_import;
pub use track_import::TrackAddOutcome;
#[cfg(not(target_arch = "wasm32"))]
mod waveforms;
use nori::input::{Cursor, PointerButton, PointerEvent, PointerInput, ScrollUnit};

#[derive(Clone, Copy)]
pub(super) struct TouchButtonState {
    pub button: TrackButtonId,
    pub bounds: Rect,
    pub cancelled: bool,
}

#[derive(Default)]
pub(crate) struct ActiveDrags {
    pub cue: Option<cues::Drag>,
    pub dragged_group: Option<DraggedGroup>,
    pub move_preview: drawing::MovePreview,
    pub resize_drag: Option<ResizeDrag>,
    pub transition: crate::transitions::Gesture,
    pub cut_preview: Option<TimelineCut>,
}

impl ActiveDrags {
    pub(crate) fn active_group(&self, drag_moved: bool) -> Option<&DraggedGroup> {
        self.dragged_group.as_ref().filter(|_| drag_moved)
    }
}

#[derive(Default)]
pub(super) struct TrackControlsState {
    pub buttons: HashMap<TrackButtonId, nori::button::Button>,
    pub hovered: Option<TrackButtonId>,
    pub pressed: Option<TrackButtonId>,
    pub pressed_selection: Option<TrackKey>,
    pub animating: bool,
}

impl TrackControlsState {
    pub(super) fn button_event(
        &mut self,
        id: TrackButtonId,
        event: nori::button::Event,
    ) -> nori::button::Response {
        let response = self.buttons.entry(id).or_default().event(event);
        self.animating |= response.animating;
        response
    }
}

#[derive(Default)]
pub(super) struct ScrollState {
    pub overscroll: Option<TimelineOverscroll>,
    behavior: nori_theme::ScrollBehavior,
    axes: [nori_ui::VirtualList; 2],
    displacement: Vec2,
    stretch: Vec2,
    pub horizontal: nori::slider::Lifecycle,
    pub vertical: nori::slider::Lifecycle,
}

pub(super) struct TouchSnapshot {
    pub selection: selection_state::SelectionSnapshot,
    pub playhead: Time,
    pub playing: bool,
}

#[derive(Default)]
pub(super) struct TouchState {
    pub input: nori::input::TouchInput,
    pub button: Option<TouchButtonState>,
    pub snapshot: Option<TouchSnapshot>,
    pub software_cursor: Option<TimelineSoftwareCursor>,
}

#[derive(Default)]
pub struct Requests {
    pub context_menu: Option<(Vec2, bool)>,
    track_toggle: Option<TrackKey>,
    open_keyboard: Option<project::ItemAddress>,
    open_sequence: Option<(uuid::Uuid, Option<Time>)>,
    pub track_add: Option<TrackAddMenuRequest>,
    pub track_record: Option<TrackRecordingRequest>,
    pause_playback: bool,
    seek: Option<Time>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct ExternalContentState {
    drop_preview: Option<drop_preview::DropPreview>,
    pub(crate) file_hover: Box<[FilePreview]>,
    pub(crate) imports: crate::import_queue::ImportQueue,
}

struct BeatState {
    map: BeatMap,
    revision: u64,
    #[cfg(not(target_arch = "wasm32"))]
    updates: mpsc::Receiver<(uuid::Uuid, audio::beat::BeatUpdate)>,
    #[cfg(not(target_arch = "wasm32"))]
    cancel: Arc<AtomicBool>,
}

impl BeatState {
    fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (_, updates) = mpsc::channel();
        Self {
            map: BeatMap::new(),
            revision: 0,
            #[cfg(not(target_arch = "wasm32"))]
            updates,
            #[cfg(not(target_arch = "wasm32"))]
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((key, update)) = self.updates.try_recv() {
            audio::beat::apply_update(&mut self.map, key, update);
            self.revision = self.revision.wrapping_add(1);
            changed = true;
        }
        changed
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reload(&mut self, snapshot: Project, wake: Option<Arc<dyn Fn() + Send + Sync>>) {
        self.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let (sender, receiver) = mpsc::channel();
        self.updates = receiver;
        audio::beat::begin_loading(&snapshot);
        audio::beat::retain_enabled(&mut self.map, &snapshot);
        self.revision = self.revision.wrapping_add(1);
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

/// Owns timeline interaction, drawing, selection, media jobs and subscription lifetime.
pub struct Scene {
    scrollbar_layout: nori::scrollbar::ScrollbarLayout,
    scroll: ScrollState,
    pointer: nori::input::PointerState<bool>,
    touch: TouchState,
    view: TimelineViewState,
    pending: Requests,
    audio_source: Option<String>,
    pub(crate) video_source: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    active_audio_recording: Option<crate::recording::AudioRecording>,
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    screen_recording: Option<screen_recording::ScreenRecording>,
    pub(crate) active_caption_speech: Option<crate::caption_speech::Job>,
    pub(crate) caption_speech_update: Option<crate::caption_speech::Update>,
    track_layout: Option<rows::TrackLayout>,
    last_playhead_position: Option<Time>,
    initial_center: Option<Time>,
    controls: TrackControlsState,
    drags: ActiveDrags,
    clipboard: Option<Rc<context_edits::ClipboardContent>>,
    pub property_clipboard: shrimply_property_transfer::SharedClipboard,
    #[cfg(target_arch = "wasm32")]
    pub media_info: HashMap<std::path::PathBuf, Arc<import::MediaInfo>>,
    import_preview: Option<ImportDrag>,
    scratch: nori_ui::frame::FrameArena,
    waveform_demand: RefCell<hashbrown::HashSet<uuid::Uuid>>,
    #[cfg(not(target_arch = "wasm32"))]
    waveforms: waveforms::Waveforms,
    beats: BeatState,
    #[cfg(target_arch = "wasm32")]
    pub waveforms: WaveformMap,
    snap_repository: crate::snapping::SnapRepo,
    snapping_cache: crate::snapping::Cache,
    source_events: Arc<shrimply_project_document::source_events::Change>,
    #[cfg(target_arch = "wasm32")]
    pub recording_key: Option<TrackKey>,
    pub(crate) project: Rc<RefCell<Project>>,
    pub(crate) player: SharedPlaybackState,
    pub(crate) selection: SharedSelectionState,
    app_settings: TimelinePreferences,
    #[cfg(not(target_arch = "wasm32"))]
    _recording_preview: nori_signals::Effect,
    performance: crate::performance::State,
    media_refresh: Rc<MediaRefresh>,
    roll: roll::View,
    viewport: Rect,
    context: context_menu::Context,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) external: ExternalContentState,
    pub(crate) pending_errors: std::collections::VecDeque<String>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) wake: Option<Arc<dyn Fn() + Send + Sync>>,
    revision: u64,
    active_sequence: Option<uuid::Uuid>,
    timeline_end: Time,
}

#[derive(Default)]
struct MediaRefresh {
    overlay: Cell<bool>,
    redraw: Cell<bool>,
    waveforms: Cell<bool>,
    beats: Cell<bool>,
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
    pub fn focused_video_address(&self) -> Option<project::ItemAddress> {
        selection_state::focused_video_address(&self.selection, &self.project.borrow())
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
        player: SharedPlaybackState,
        selection: SharedSelectionState,
        app_settings: TimelinePreferences,
        property_clipboard: shrimply_property_transfer::SharedClipboard,
        playback_performance: playback_performance::SharedCollector,
    ) -> Self {
        let media_refresh = Rc::new(MediaRefresh {
            redraw: Cell::new(true),
            beats: Cell::new(true),
            ..Default::default()
        });
        let refresh_alive = Rc::downgrade(&media_refresh);
        let refresh_request = refresh_alive.clone();
        playback_state::connect_while_alive_named(
            &player,
            "timeline media refresh",
            move || refresh_alive.strong_count() > 0,
            move |event| {
                let Some(request) = refresh_request.upgrade() else {
                    return;
                };
                let playback_state::PlaybackEvent::Project(change) = event else {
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
        #[cfg(not(target_arch = "wasm32"))]
        let recording_preview = app_settings.runtime.create_effect(
            app_settings.snapshot.select(|p| p.preview_video_recording),
            |enabled| shrimply_video_recording::live_preview::set_enabled(*enabled),
        );
        let (view, initial_center, timeline_end) = {
            let p = project.borrow();
            let mut view = TimelineViewState {
                track_index_width: crate::math::track_index_width(&p),
                ..Default::default()
            };
            view.restore_zoom(p.timeline_zoom);
            let center = view.initialized.then_some(p.cursor_position).flatten();
            (view, center, timeline_end(&p))
        };
        let revision = playback_state::snapshot(&player).revision;
        let performance =
            crate::performance::State::new(project.clone(), player.clone(), playback_performance);
        Self {
            scrollbar_layout: Default::default(),
            scroll: Default::default(),
            pointer: Default::default(),
            touch: Default::default(),
            view,
            pending: Default::default(),
            audio_source: None,
            video_source: None,
            #[cfg(not(target_arch = "wasm32"))]
            active_audio_recording: None,
            #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
            screen_recording: None,
            active_caption_speech: None,
            caption_speech_update: None,
            track_layout: None,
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
            beats: BeatState::new(),
            #[cfg(target_arch = "wasm32")]
            waveforms: WaveformMap::new(),
            snap_repository: Default::default(),
            snapping_cache: Default::default(),
            source_events: shrimply_project_document::source_events::Change::subscribe(),
            #[cfg(target_arch = "wasm32")]
            recording_key: None,
            project,
            player,
            selection,
            app_settings,
            #[cfg(not(target_arch = "wasm32"))]
            _recording_preview: recording_preview,
            performance,
            media_refresh,
            roll: Default::default(),
            viewport: Rect::from_min_size(Vec2::ZERO, Vec2::ZERO),
            context: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            external: Default::default(),
            pending_errors: Default::default(),
            wake: None,
            revision,
            active_sequence: None,
            timeline_end,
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
        playback_state::refresh_project(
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

    pub fn track_label_width(&self) -> f32 {
        if self.in_roll() {
            roll::KEYS
        } else {
            self.view.label_width() as f32
        }
    }

    pub fn tracks_changed(&mut self) -> bool {
        self.tracks_pending() || (self.media_refresh.overlay.get() && self.follow_playhead())
    }

    fn tracks_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.media_refresh.beats.get() {
            return true;
        }
        self.active_caption_speech.is_some()
            || self.redraw_pending()
            || self.source_events.pending()
            || self
                .performance
                .clip_cache_changed(&self.performance.snapshot())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn recording_track(&self) -> bool {
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        if self.screen_recording.is_some() {
            return true;
        }
        self.active_audio_recording.is_some() || self.recording_notes()
    }

    fn redraw_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.recording_track() || shrimply_editor_state::live_state::is_recording() {
            return true;
        }
        self.media_refresh.redraw.get() || self.tracks_animating()
    }

    pub fn default_visual_duration(&self) -> Time {
        self.app_settings
            .snapshot
            .with(|p| p.default_visual_duration)
    }

    fn snap_radius(&self, invert: bool) -> Option<u32> {
        match (self.app_settings.tools.get().snap_radius_px, invert) {
            (Some(_), true) => None,
            (None, true) => Some(
                self.app_settings
                    .snapshot
                    .with(|p| p.timeline_snap_radius_px),
            ),
            (radius, false) => radius,
        }
    }

    fn update_snapping(&mut self, project: &Project, playhead: Time) {
        let tools = self.app_settings.tools.get();
        let invert_snap = matches!(
            self.view.drag_mode,
            DragMode::Seek
                | DragMode::Item
                | DragMode::ResizeItem
                | DragMode::Transition
                | DragMode::Cut
        ) && self.pointer.modifiers.shift;
        let snap_radius = self.snap_radius(invert_snap);
        let distance =
            snap_radius.map(|radius| crate::math::snap_distance(self.view, f64::from(radius)));
        crate::snapping::update(
            project,
            self.revision,
            &mut self.snapping_cache,
            &mut self.snap_repository,
            crate::snapping::Request {
                dragged_group: self.drags.dragged_group.as_ref(),
                resize_drag: self.drags.resize_drag.as_ref(),
                beats: (tools.beat_grid && distance.is_some()).then_some((
                    &self.beats.map,
                    self.beats.revision,
                    self.view,
                )),
                playhead,
                distance,
            },
        );
    }

    #[cfg(target_arch = "wasm32")]
    pub fn finish_sequence_waveform(&mut self, id: uuid::Uuid, wave: Option<waveform::Waveform>) {
        self.waveforms.insert(id, wave);
        self.media_refresh.redraw.set(true);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn pending_sequence_waveform(&self, current: Option<uuid::Uuid>) -> Option<uuid::Uuid> {
        let visible = self.waveform_demand.borrow();
        current.filter(|id| visible.contains(id)).or_else(|| {
            visible
                .iter()
                .find(|id| !self.waveforms.contains_key(*id))
                .copied()
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub fn refresh_waveforms(
        &mut self,
        attached: bool,
        decoded: bool,
    ) -> Option<(&mut WaveformMap, &mut BeatMap)> {
        let waves = self.media_refresh.waveforms.replace(false) || attached;
        let beats = self.media_refresh.beats.replace(false) || attached;
        if !waves && !beats && !decoded {
            return None;
        }
        if waves {
            self.waveforms.clear();
        }
        if beats {
            self.beats.map.clear();
        }
        self.beats.revision = self.beats.revision.wrapping_add(1);
        self.media_refresh.redraw.set(true);
        Some((&mut self.waveforms, &mut self.beats.map))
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
            self.waveforms
                .refresh(&self.project.borrow(), &self.waveform_demand.borrow());
        }
        self.waveforms.poll()
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        if self.view.drag_mode == DragMode::Seek {
            playback_state::set_scrubbing(&self.player, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.beats.cancel.store(true, Ordering::Relaxed);
            if let Some(recording) = self.active_audio_recording.take() {
                playback_state::set_playing(&self.player, false);
                if let Err(error) = recording.finish(&self.project, &self.player) {
                    tracing::error!(%error, "Could not finish active timeline audio recording");
                }
            }
        }
    }
}

fn timeline_end(project: &Project) -> Time {
    project
        .comment_tracks
        .iter()
        .flat_map(|t| &t.items)
        .map(|i| i.end)
        .max()
        .unwrap_or_default()
        .max(project.duration())
}
