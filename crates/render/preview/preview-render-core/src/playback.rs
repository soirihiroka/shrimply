pub mod toolbar;

use crate::{
    CompositeAccuracy, ProjectInvalidation,
    worker::{
        PlaybackRenderObserver, RenderResourceConfig, VideoCommand, VideoCommandSender, VideoEvent,
    },
};
use shrimply_editor_state::player_state::{self, SharedPlayerState};
use shrimply_playback_performance as playback_performance;
use shrimply_preferences_core as preferences_store;
use shrimply_preview_interaction_nori::surface::Surface;
use shrimply_preview_interaction_nori::{ocr, surface::Clock};
use shrimply_preview_provider_nori::playback::playback_lagging;
use shrimply_preview_provider_nori::{PreviewRefresh, PreviewResponse};
use shrimply_project_document::project::{
    ItemAddress, Project, Time, commit_edit_checked, scaled_time_delta,
};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use shrimply_preview_provider_nori::accuracy::{FINAL_PREVIEW_DELAY, LOCAL_SCRUB_WINDOW_SECONDS};
const SETTLED_RENDER_RETRY_DELAY: Duration = Duration::from_millis(100);
const OCR_SERVER_CHECK_INTERVAL: Duration = Duration::from_secs(10);
type SettledRender = (Instant, u64, Time, CompositeAccuracy);
pub type TextCapture = ocr::Capture;

pub trait PreviewFrameCapture {
    fn text_capture(&self) -> Option<TextCapture>;
}

/// Apply a preview interaction response to player state and interaction
/// history without holding the caller's surface borrow across player callbacks.
pub fn apply_interaction_edit(
    player_state: &SharedPlayerState,
    response: &PreviewResponse,
    mut with_surface: impl FnMut(&mut dyn FnMut(&mut Surface)),
) -> bool {
    let mut committed = false;
    with_surface(&mut |surface| committed = surface.take_committed());
    if response.edit.refresh != PreviewRefresh::NONE {
        player_state::refresh_project(
            player_state,
            player_state::ProjectChange {
                video: response.edit.refresh.contains(PreviewRefresh::PREVIEW),
                live_preview: response.edit.is_live(),
                inspector: response.edit.refresh.contains(PreviewRefresh::INSPECTOR),
                ..Default::default()
            },
        );
    }
    if response.edit.commits() {
        let revision = player_state::snapshot(player_state).revision;
        with_surface(&mut |surface| surface.project_committed(revision));
    }
    committed
}

pub struct PreviewMediaUpdate<F> {
    pub visual: Option<VideoEvent<F>>,
    pub toolbar_changed: bool,
    pub running: bool,
    pub errors: Vec<String>,
}

pub struct PreviewMedia<F> {
    inner: Rc<State<F>>,
}

struct State<F> {
    video_tx: VideoCommandSender,
    video_rx: RefCell<Receiver<VideoEvent<F>>>,
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    displayed_position: Cell<Option<Time>>,
    toolbar: RefCell<toolbar::Toolbar>,
    expected_revision: Cell<u64>,
    latest_revision: Rc<Cell<u64>>,
    settled: RefCell<Option<SettledRender>>,
    retry: RefCell<Option<(Instant, Time)>>,
    generation: Cell<u64>,
    generation_completed: Cell<bool>,
    stopped: Cell<bool>,
    visible: Cell<bool>,
    preferences: preferences_store::SharedPreferences,
    text_selection_enabled: Cell<bool>,
    text_toolbar: Cell<toolbar::TextSelection>,
    compute_server: RefCell<OcrServer>,
}

#[derive(Default)]
struct OcrServer {
    url: String,
    available: bool,
    next_check: Option<Instant>,
    pending: Option<Receiver<bool>>,
}

impl OcrServer {
    fn set_url(&mut self, url: &str) {
        if self.url != url {
            *self = Self {
                url: url.to_owned(),
                ..Self::default()
            };
        }
    }

    fn poll(&mut self) {
        if let Some(pending) = &self.pending {
            self.available = match pending.try_recv() {
                Ok(available) => available,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => false,
            };
            self.pending = None;
        }
        let now = Instant::now();
        if self.url.is_empty() || self.next_check.is_some_and(|next| next > now) {
            return;
        }
        self.next_check = Some(now + OCR_SERVER_CHECK_INTERVAL);
        let url = self.url.clone();
        let (send, reply) = mpsc::channel();
        match std::thread::Builder::new()
            .name("preview-ocr-status".into())
            .spawn(move || {
                let available =
                    preferences_store::compute_server_status(&url).is_ok_and(|status| {
                        status
                            .capabilities
                            .iter()
                            .any(|service| service.starts_with("ocr:"))
                    });
                let _ = send.send(available);
            }) {
            Ok(_) => self.pending = Some(reply),
            Err(error) => tracing::warn!(%error, "Could not check preview OCR availability"),
        }
    }
}

impl<F> Clone for PreviewMedia<F> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<F> Drop for State<F> {
    fn drop(&mut self) {
        if !self.stopped.replace(true) {
            send(&self.video_tx, VideoCommand::Stop);
        }
    }
}

impl<F: PreviewFrameCapture + 'static> PreviewMedia<F> {
    pub fn new(
        project: Rc<RefCell<Project>>,
        player_state: SharedPlayerState,
        playback_performance: playback_performance::SharedCollector,
        preferences: preferences_store::SharedPreferences,
        read_only: bool,
        spawn: impl FnOnce(
            Project,
            RenderResourceConfig,
            Option<PlaybackRenderObserver>,
        ) -> (VideoCommandSender, Receiver<VideoEvent<F>>),
    ) -> Self {
        let initial_project = project.borrow().clone();
        let preference = preferences_store::snapshot(&preferences);
        let resource_config = RenderResourceConfig {
            maximum_temporal_decoders: preference.temporal_decoder_pool_size as usize,
            gpu_host_memory_gib: preference.gpu_host_memory_gib,
            live_inputs: !read_only,
        };
        let performance_observer = playback_performance.clone();
        let observer = Arc::new(move |event| {
            playback_performance::record_render_event(&performance_observer, event);
        });
        let (video_tx, video_rx) = spawn(initial_project, resource_config, Some(observer));
        let snapshot = player_state::snapshot(&player_state);
        let media = Self {
            inner: Rc::new(State {
                video_tx,
                video_rx: RefCell::new(video_rx),
                project: project.clone(),
                player_state: player_state.clone(),
                displayed_position: Cell::new(None),
                toolbar: RefCell::default(),
                expected_revision: Cell::new(snapshot.revision),
                latest_revision: Rc::new(Cell::new(snapshot.revision)),
                settled: RefCell::new(None),
                retry: RefCell::new(None),
                generation: Cell::new(0),
                generation_completed: Cell::new(false),
                stopped: Cell::new(false),
                visible: Cell::new(true),
                preferences: preferences.clone(),
                text_selection_enabled: Cell::new(!read_only && preference.preview_ocr_enabled),
                text_toolbar: Cell::new(toolbar::TextSelection::default()),
                compute_server: RefCell::new(OcrServer {
                    url: preference.compute_server_url.clone(),
                    ..OcrServer::default()
                }),
            }),
        };
        let configured_resources = Cell::new(resource_config);
        let preference_media = Rc::downgrade(&media.inner);
        preferences_store::connect(&preferences, move |preference| {
            let Some(media) = preference_media
                .upgrade()
                .filter(|state| !state.stopped.get())
            else {
                return;
            };
            shrimply_audio_engine::pneuma::set_server_url(&preference.compute_server_url);
            media
                .text_selection_enabled
                .set(!read_only && preference.preview_ocr_enabled);
            media
                .compute_server
                .borrow_mut()
                .set_url(&preference.compute_server_url);
            let config = RenderResourceConfig {
                maximum_temporal_decoders: preference.temporal_decoder_pool_size as usize,
                gpu_host_memory_gib: preference.gpu_host_memory_gib,
                live_inputs: !read_only,
            };
            if configured_resources.replace(config) != config {
                send(&media.video_tx, VideoCommand::ConfigureResources(config));
            }
        });
        media.connect();
        send(
            &media.inner.video_tx,
            VideoCommand::set_project(
                Arc::new(project.borrow().clone()),
                snapshot.revision,
                ProjectInvalidation::Assets,
                false,
            ),
        );
        send(
            &media.inner.video_tx,
            VideoCommand::Render {
                position: snapshot.position,
                accuracy: CompositeAccuracy::FULLY_ACCURATE,
            },
        );
        media
    }

    pub fn sender(&self) -> VideoCommandSender {
        self.inner.video_tx.clone()
    }

    pub fn text_selection_toolbar(&self) -> toolbar::TextSelection {
        self.inner.text_toolbar.get()
    }

    pub fn insert_text_highlights(&self, surface: &Surface) -> Result<Vec<ItemAddress>, String> {
        let player = player_state::snapshot(&self.inner.player_state);
        let selection = surface
            .recognized_text(Clock {
                position: player.position,
                revision: player.revision,
                moving: player.playing || player.scrubbing,
            })
            .ok_or_else(|| {
                shrimply_i18n::text("Select text again on the current frame").into_owned()
            })?;
        let settings = preferences_store::snapshot(&self.inner.preferences);
        let mut project = self.inner.project.borrow().clone();
        let items = selection.insert_highlights(
            &mut project,
            player.position,
            settings.default_visual_duration,
            settings.text_selection_color,
        )?;
        commit_edit_checked(&project, "create-ocr-highlights")?;
        *self.inner.project.borrow_mut() = project;
        Ok(items)
    }

    pub fn select_text_highlights(
        &self,
        selection: &shrimply_timeline_edit::selection_state::SharedSelectionState,
        items: Vec<ItemAddress>,
    ) {
        let focus = items.first().cloned();
        shrimply_timeline_edit::selection_state::set_selected_item_addresses(
            selection,
            &self.inner.project.borrow(),
            items,
            focus,
        );
        player_state::refresh_project(
            &self.inner.player_state,
            player_state::ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        );
    }

    pub fn accepts_revision(&self, revision: u64) -> bool {
        revision >= self.inner.expected_revision.get()
    }

    pub fn sync_exclusion(&self, exclusion: Option<Option<uuid::Uuid>>) {
        if let Some(exclusion) = exclusion {
            send(
                &self.inner.video_tx,
                VideoCommand::SetPreviewExclusion(exclusion),
            );
            self.request_current_frame();
        }
    }

    /// Apply a preview interaction response and dispatch any ready live base
    /// request directly, without holding the caller's surface borrow across
    /// synchronous player-state notifications.
    pub fn apply_interaction(
        &self,
        response: &PreviewResponse,
        mut with_surface: impl FnMut(&mut dyn FnMut(&mut Surface)),
    ) -> bool {
        let mut exclusion = None;
        with_surface(&mut |surface| exclusion = surface.exclusion_update());
        if let Some(exclusion) = exclusion {
            send(
                &self.inner.video_tx,
                VideoCommand::SetPreviewExclusion(exclusion),
            );
        }
        let committed = apply_interaction_edit(&self.inner.player_state, response, |apply| {
            with_surface(apply);
        });
        let live_render = self.flush_live_base(with_surface);
        if exclusion.is_some()
            && !live_render
            && !response.edit.refresh.contains(PreviewRefresh::PREVIEW)
        {
            self.request_current_frame();
        }
        committed
    }

    fn flush_live_base(&self, mut with_surface: impl FnMut(&mut dyn FnMut(&mut Surface))) -> bool {
        if !self.inner.visible.get() {
            return false;
        }
        let mut requested = false;
        with_surface(&mut |surface| requested = surface.take_live_base_request());
        if !requested {
            return false;
        }
        player_state::refresh_project(
            &self.inner.player_state,
            player_state::ProjectChange {
                video: true,
                live_preview: true,
                ..Default::default()
            },
        );
        let revision = player_state::snapshot(&self.inner.player_state).revision;
        with_surface(&mut |surface| surface.live_base_requested(revision));
        true
    }

    /// Poll completed preview frames, notify the interaction surface, and
    /// immediately dispatch the next queued live edit if one is waiting.
    pub fn poll_with_surface(
        &self,
        mut with_surface: impl FnMut(&mut dyn FnMut(&mut Surface)),
    ) -> PreviewMediaUpdate<F> {
        self.poll_deferred_renders();
        let mut update = PreviewMediaUpdate {
            visual: None,
            toolbar_changed: false,
            running: true,
            errors: Vec::new(),
        };
        let mut render_loading = None;
        let mut elapsed = None;
        loop {
            let event = match self.inner.video_rx.borrow().try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    update.running = false;
                    break;
                }
            };
            match event {
                VideoEvent::Loading {
                    position,
                    show_spinner,
                    render_elapsed,
                    render_generation,
                } if self
                    .inner
                    .video_tx
                    .render_generation_is_current(render_generation) =>
                {
                    render_loading = Some(show_spinner);
                    elapsed = Some(render_elapsed);
                    let mut retry = self.inner.retry.borrow_mut();
                    if retry.is_none() {
                        *retry = Some((Instant::now() + SETTLED_RENDER_RETRY_DELAY, position));
                    }
                }
                event @ VideoEvent::Frame {
                    revision,
                    settled,
                    render_elapsed,
                    render_generation,
                    ..
                } if self
                    .inner
                    .video_tx
                    .render_generation_is_current(render_generation) =>
                {
                    if revision >= self.inner.latest_revision.get() {
                        self.inner.generation_completed.set(true);
                    }
                    if settled {
                        self.inner.retry.borrow_mut().take();
                    }
                    render_loading = Some(!settled);
                    elapsed = Some(render_elapsed);
                    if self.accepts_revision(revision) {
                        update.visual = Some(event);
                    } else {
                        shrimply_profiling::increment("Preview / Stale project frames discarded");
                    }
                }
                event @ VideoEvent::Clear {
                    revision,
                    render_elapsed,
                    render_generation,
                    ..
                } if self
                    .inner
                    .video_tx
                    .render_generation_is_current(render_generation) =>
                {
                    if revision >= self.inner.latest_revision.get() {
                        self.inner.generation_completed.set(true);
                    }
                    self.inner.retry.borrow_mut().take();
                    render_loading = Some(false);
                    elapsed = Some(render_elapsed);
                    if self.accepts_revision(revision) {
                        update.visual = Some(event);
                    }
                }
                VideoEvent::Manim(update) => shrimply_editor_state::manim_status::apply(
                    &self.inner.project,
                    &self.inner.player_state,
                    update,
                ),
                VideoEvent::Error(error) => {
                    tracing::error!(%error, "video compositor error");
                    self.inner.generation_completed.set(true);
                    render_loading = Some(false);
                    update.errors.push(error);
                }
                _ => {}
            }
        }
        if let Some(event) = &update.visual {
            let mut accepted = false;
            with_surface(&mut |surface| {
                accepted = match event {
                    VideoEvent::Frame {
                        audio_analysis,
                        position,
                        revision,
                        excluded_item_id,
                        ..
                    }
                    | VideoEvent::Clear {
                        audio_analysis,
                        position,
                        revision,
                        excluded_item_id,
                        ..
                    } => {
                        let accepted = surface.presented(
                            *revision,
                            *position,
                            *excluded_item_id,
                            audio_analysis,
                        );
                        if accepted {
                            self.inner.displayed_position.set(Some(*position));
                        }
                        accepted
                    }
                    _ => false,
                };
                if accepted {
                    let frame = match event {
                        VideoEvent::Frame {
                            frame,
                            position,
                            revision,
                            settled: true,
                            excluded_item_id: None,
                            ..
                        } => frame.text_capture().map(|capture| ocr::Frame {
                            position: *position,
                            revision: *revision,
                            latest_revision: self.inner.latest_revision.clone(),
                            capture,
                        }),
                        _ => None,
                    };
                    surface.set_text_frame(frame);
                }
            });
            if !accepted {
                update.visual = None;
            }
        }
        self.flush_live_base(&mut with_surface);
        let player = player_state::snapshot(&self.inner.player_state);
        let mut text = toolbar::TextSelection {
            enabled: self.inner.text_selection_enabled.get(),
            ..Default::default()
        };
        {
            let mut server = self.inner.compute_server.borrow_mut();
            server.poll();
            text.available = server.available;
            with_surface(&mut |surface| {
                surface.set_ocr_enabled(text.available && text.enabled);
                surface.poll_text(
                    Clock {
                        revision: player.revision,
                        position: player.position,
                        moving: player.playing
                            || player.scrubbing
                            || !self.inner.visible.get()
                            || !server.available,
                    },
                    &server.url,
                );
                text.recognizing = matches!(surface.text_status(), ocr::Status::Recognizing);
            });
        }
        let text_changed = self.inner.text_toolbar.replace(text) != text;
        let lagging = player.playing
            && playback_lagging(
                true,
                player.position,
                self.inner.displayed_position.get(),
                scaled_time_delta(
                    self.inner.project.borrow().frame_step(),
                    player.playback_speed,
                ),
            );
        update.toolbar_changed =
            self.inner
                .toolbar
                .borrow_mut()
                .update(render_loading, elapsed, lagging)
                || text_changed;
        update
    }

    pub fn toolbar(&self) -> toolbar::Presentation {
        let speed = player_state::snapshot(&self.inner.player_state).playback_speed;
        self.inner.toolbar.borrow().presentation(speed)
    }

    pub fn render_loading(&self) -> bool {
        self.inner.toolbar.borrow().render_loading
    }

    pub fn stop(&self) {
        if !self.inner.stopped.replace(true) {
            send(&self.inner.video_tx, VideoCommand::Stop);
        }
    }

    /// Hidden native surfaces can retain the player clock without rendering frames.
    pub fn set_visible(&self, visible: bool) {
        if self.inner.visible.replace(visible) == visible {
            return;
        }
        self.inner.settled.borrow_mut().take();
        self.inner.retry.borrow_mut().take();
        self.request_current_frame();
    }

    fn request_current_frame(&self) {
        if self.inner.visible.get() && !self.inner.stopped.get() {
            send(
                &self.inner.video_tx,
                VideoCommand::Render {
                    position: player_state::snapshot(&self.inner.player_state).position,
                    accuracy: CompositeAccuracy::FULLY_ACCURATE,
                },
            );
        }
    }

    pub fn next_update(&self) -> Option<Duration> {
        if !self.inner.visible.get() {
            return None;
        }
        let now = Instant::now();
        [
            self.inner
                .generation_completed
                .get()
                .then(|| {
                    self.inner
                        .settled
                        .borrow()
                        .filter(|(_, generation, ..)| *generation == self.inner.generation.get())
                        .map(|(deadline, ..)| deadline)
                })
                .flatten(),
            self.inner.retry.borrow().map(|(deadline, _)| deadline),
        ]
        .into_iter()
        .flatten()
        .map(|deadline| deadline.saturating_duration_since(now))
        .min()
    }

    fn poll_deferred_renders(&self) {
        if !self.inner.visible.get() {
            return;
        }
        let settled = *self.inner.settled.borrow();
        if let Some((deadline, generation, position, accuracy)) = settled
            && self.inner.generation_completed.get()
            && Instant::now() >= deadline
        {
            self.inner.settled.borrow_mut().take();
            if self.inner.generation.get() == generation {
                send(
                    &self.inner.video_tx,
                    VideoCommand::Render { position, accuracy },
                );
            }
        }
        let retry = *self.inner.retry.borrow();
        if let Some((deadline, position)) = retry
            && Instant::now() >= deadline
        {
            self.inner.retry.borrow_mut().take();
            let snapshot = player_state::snapshot(&self.inner.player_state);
            if !snapshot.playing && snapshot.position == position {
                send(
                    &self.inner.video_tx,
                    VideoCommand::Render {
                        position,
                        accuracy: CompositeAccuracy::FULLY_ACCURATE,
                    },
                );
            }
        }
    }

    fn connect(&self) {
        let player_state = &self.inner.player_state;
        let alive = Rc::downgrade(&self.inner);
        let weak = alive.clone();
        let last_snapshot = player_state::snapshot(player_state);
        let last_position = Rc::new(Cell::new(last_snapshot.position));
        let last_playing = Rc::new(Cell::new(last_snapshot.playing));
        player_state::connect_while_alive_named(
            player_state,
            "preview media sync",
            move || alive.upgrade().is_some_and(|state| !state.stopped.get()),
            move |event| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                if inner.stopped.get() {
                    return;
                }
                let media = Self { inner };
                let snapshot = player_state::snapshot(&media.inner.player_state);
                let position_changed = last_position.get() != snapshot.position;
                let playing_changed = last_playing.get() != snapshot.playing;
                let step = matches!(
                    event,
                    player_state::PlayerEvent::State(player_state::StateChange {
                        position: Some(player_state::PositionChange::Step),
                        ..
                    })
                );
                let project_change = match event {
                    player_state::PlayerEvent::Project(change) => Some(change),
                    player_state::PlayerEvent::State(_) | player_state::PlayerEvent::Presence => {
                        None
                    }
                };
                let natural_playback = matches!(
                    event,
                    player_state::PlayerEvent::State(player_state::StateChange {
                        position: Some(player_state::PositionChange::Playback),
                        ..
                    })
                );
                if let Some(change) = project_change
                    && (change.audio || change.video)
                {
                    let invalidation = ProjectInvalidation::from_change(&change);
                    let next_project = Arc::new(media.inner.project.borrow().clone());
                    send(
                        &media.inner.video_tx,
                        VideoCommand::set_project(
                            next_project,
                            snapshot.revision,
                            invalidation,
                            change.live_preview,
                        ),
                    );
                    media.inner.latest_revision.set(snapshot.revision);
                    if !change.live_preview || invalidation.invalidates_audio() {
                        media.inner.expected_revision.set(snapshot.revision);
                    }
                }
                if media.inner.visible.get()
                    && (position_changed
                        || playing_changed
                        || project_change.is_some_and(|change| change.video || change.audio))
                {
                    let previous_position = last_position.get();
                    if snapshot.playing && natural_playback && position_changed {
                        shrimply_profiling::increment("Preview requests / Playback clock steps");
                        if snapshot.playback_speed
                            == shrimply_project_document::project::default_playback_speed()
                        {
                            let advanced = snapshot
                                .position
                                .as_frame(snapshot.frame_rate)
                                .saturating_sub(previous_position.as_frame(snapshot.frame_rate));
                            shrimply_profiling::add_to_counter(
                                "Preview requests / Project frames skipped by clock",
                                advanced.saturating_sub(1),
                            );
                        }
                    }
                    let local_scrub = position_changed
                        && !snapshot.playing
                        && !project_change.is_some_and(|change| change.video)
                        && snapshot
                            .position
                            .max(previous_position)
                            .saturating_sub(snapshot.position.min(previous_position))
                            <= Time::from_seconds(LOCAL_SCRUB_WINDOW_SECONDS);
                    let accuracy = if snapshot.playing {
                        if position_changed && !natural_playback && !playing_changed {
                            CompositeAccuracy::TIME_ACCURATE
                        } else {
                            CompositeAccuracy::CONTINUOUS_TIME_ACCURATE
                        }
                    } else if project_change
                        .is_some_and(|change| change.video && change.live_preview)
                    {
                        CompositeAccuracy::TIME_ACCURATE
                    } else if project_change.is_some_and(|change| change.video) {
                        CompositeAccuracy::BEST_EFFORT
                    } else if position_changed && !step {
                        if local_scrub {
                            CompositeAccuracy::LOCAL_TIME_ACCURATE
                        } else {
                            CompositeAccuracy::BEST_EFFORT
                        }
                    } else if local_scrub {
                        CompositeAccuracy::LOCAL_FULLY_ACCURATE
                    } else {
                        CompositeAccuracy::FULLY_ACCURATE
                    };
                    let generation = media.inner.generation.get().wrapping_add(1);
                    media.inner.generation.set(generation);
                    media.inner.generation_completed.set(false);
                    send(
                        &media.inner.video_tx,
                        VideoCommand::Render {
                            position: snapshot.position,
                            accuracy,
                        },
                    );
                    if !accuracy.content_accurate() && !snapshot.playing {
                        let final_accuracy = if accuracy.local_scrub() {
                            CompositeAccuracy::LOCAL_FULLY_ACCURATE
                        } else {
                            CompositeAccuracy::FULLY_ACCURATE
                        };
                        *media.inner.settled.borrow_mut() = Some((
                            Instant::now() + FINAL_PREVIEW_DELAY,
                            generation,
                            snapshot.position,
                            final_accuracy,
                        ));
                    } else {
                        media.inner.settled.borrow_mut().take();
                    }
                }
                if position_changed || playing_changed {
                    last_position.set(snapshot.position);
                    last_playing.set(snapshot.playing);
                }
            },
        );
    }
}

fn send(sender: &VideoCommandSender, command: VideoCommand) {
    if let Err(error) = sender.send(command) {
        tracing::warn!(%error, "could not send video compositor command");
    }
}
