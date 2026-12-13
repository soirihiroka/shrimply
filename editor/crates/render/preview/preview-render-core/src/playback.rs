use shrimply_preview_interaction_nori::surface::Surface;
use shrimply_preview_provider_nori::{PreviewRefresh, PreviewResponse};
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

pub mod toolbar;
use panko_core::Time;
use shrimply_editor_state::player_state::{self, SharedPlayerState};
pub fn visible_times(snapshot: player_state::Snapshot, range: Option<[Time; 2]>) -> (Time, Time) {
    range.map_or((snapshot.position, snapshot.duration), |[start, end]| {
        (
            snapshot.position.clamp(start, end).saturating_sub(start),
            end.saturating_sub(start),
        )
    })
}

pub fn toggle_in_range(player: &SharedPlayerState, range: Option<[Time; 2]>) {
    let snapshot = player_state::snapshot(player);
    if !snapshot.playing
        && let Some([start, end]) = range
        && (snapshot.position < start || snapshot.position >= end)
    {
        player_state::seek_time(player, start);
    }
    player_state::toggle_playing(player);
}

pub fn step_in_range(player: &SharedPlayerState, delta: i32, range: Option<[Time; 2]>) {
    player_state::set_playing(player, false);
    let Some([start, end]) = range else {
        player_state::step_frames(player, delta);
        return;
    };
    let snapshot = player_state::snapshot(player);
    let first = start.as_frame_ceil(snapshot.frame_rate);
    let past_last = end.as_frame_ceil(snapshot.frame_rate);
    let time = if first < past_last {
        let frame = snapshot
            .position
            .as_frame(snapshot.frame_rate)
            .saturating_add_signed(i64::from(delta))
            .clamp(first, past_last - 1);
        panko_core::time_from_frame(frame, snapshot.frame_rate).unwrap_or(start)
    } else {
        start
    };
    player_state::seek_step(player, time);
}

#[cfg(not(target_arch = "wasm32"))]
mod pipeline;
#[cfg(not(target_arch = "wasm32"))]
pub use desktop::*;
#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use crate::{
        CompositeAccuracy, ProjectInvalidation,
        worker::{
            EventReceiver, PlaybackRenderObserver, RenderResourceConfig, VideoCommand,
            VideoCommandSender, VideoEvent,
        },
    };
    use shrimply_playback_performance as playback_performance;
    use shrimply_preferences_core as preferences_store;
    use shrimply_preview_interaction_nori::{ocr, surface::Clock};
    use shrimply_preview_provider_nori::playback::playback_lagging;
    use shrimply_project_document::project::{
        ItemAddress, Project, commit_edit_checked, scaled_time_delta,
    };
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        sync::Arc,
        time::{Duration, Instant},
    };

    use shrimply_preview_provider_nori::accuracy::LOCAL_SCRUB_WINDOW_SECONDS;
    const OCR_SERVER_CHECK_INTERVAL: Duration = Duration::from_secs(10);
    pub use pipeline::PngCapture;

    pub trait PreviewFrameCapture {
        /// Retain an immutable frame without reading pixels until called.
        fn png_capture(&self) -> PngCapture;
        fn contains_live_input(&self) -> bool;
        fn text_capture(&self) -> Option<PngCapture> {
            (!self.contains_live_input()).then(|| self.png_capture())
        }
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
        video_rx: RefCell<EventReceiver<VideoEvent<F>>>,
        project: Rc<RefCell<Project>>,
        player_state: SharedPlayerState,
        displayed_position: Cell<Option<Time>>,
        toolbar: RefCell<toolbar::Toolbar>,
        expected_revision: Cell<u64>,
        latest_revision: Rc<Cell<u64>>,
        pipeline: RefCell<pipeline::Pipeline>,
        stopped: Cell<bool>,
        record_performance: bool,
        visible: Cell<bool>,
        scope_target: RefCell<Option<Arc<ItemAddress>>>,
        preview_extent: Cell<Option<[u32; 2]>>,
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

    impl<F> State<F> {
        fn stop(&self) {
            if !self.stopped.replace(true) {
                self.pipeline.borrow_mut().clear();
                send(&self.video_tx, VideoCommand::Stop);
            }
        }
    }

    impl<F> Drop for State<F> {
        fn drop(&mut self) {
            self.stop();
        }
    }

    impl<F: PreviewFrameCapture + 'static> PreviewMedia<F> {
        pub fn new(
            project: Rc<RefCell<Project>>,
            player_state: SharedPlayerState,
            playback_performance: Option<playback_performance::SharedCollector>,
            preferences: preferences_store::SharedPreferences,
            read_only: bool,
            spawn: impl FnOnce(
                Project,
                RenderResourceConfig,
                Option<PlaybackRenderObserver>,
            ) -> (VideoCommandSender, EventReceiver<VideoEvent<F>>),
        ) -> Self {
            let initial_project = project.borrow().clone();
            let preference = preferences_store::snapshot(&preferences);
            let resource_config = RenderResourceConfig {
                maximum_temporal_decoders: preference.temporal_decoder_pool_size as usize,
                gpu_host_memory_gib: preference.gpu_host_memory_gib,
            };
            let record_performance = playback_performance.is_some();
            let observer = playback_performance.map(|performance| -> PlaybackRenderObserver {
                Arc::new(move |event| {
                    playback_performance::record_render_event(&performance, event)
                })
            });
            let (video_tx, video_rx) = spawn(initial_project, resource_config, observer);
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
                    pipeline: RefCell::new(pipeline::Pipeline::default()),
                    stopped: Cell::new(false),
                    record_performance,
                    visible: Cell::new(true),
                    scope_target: RefCell::default(),
                    preview_extent: Cell::default(),
                    preferences: preferences.clone(),
                    text_selection_enabled: Cell::new(!read_only && preference.preview_ocr_enabled),
                    text_toolbar: Cell::new(toolbar::TextSelection::default()),
                    compute_server: RefCell::new(OcrServer {
                        url: if read_only {
                            String::new()
                        } else {
                            preference.compute_server_url.clone()
                        },
                        ..OcrServer::default()
                    }),
                }),
            };
            let configured_resources = Cell::new(resource_config);
            preferences_store::connect_weak(
                &preferences,
                &media.inner,
                move |media, preference| {
                    if media.stopped.get() {
                        return;
                    }
                    if !read_only {
                        shrimply_audio_engine::pneuma::set_server_url(
                            &preference.compute_server_url,
                        );
                        media
                            .text_selection_enabled
                            .set(preference.preview_ocr_enabled);
                        media
                            .compute_server
                            .borrow_mut()
                            .set_url(&preference.compute_server_url);
                    }
                    let config = RenderResourceConfig {
                        maximum_temporal_decoders: preference.temporal_decoder_pool_size as usize,
                        gpu_host_memory_gib: preference.gpu_host_memory_gib,
                    };
                    if configured_resources.replace(config) != config {
                        send(&media.video_tx, VideoCommand::ConfigureResources(config));
                    }
                },
            );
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
            media.schedule_render(
                snapshot.position,
                snapshot.revision,
                CompositeAccuracy::FULLY_ACCURATE,
                snapshot.playing,
            );
            media
        }

        pub fn sender(&self) -> VideoCommandSender {
            self.inner.video_tx.clone()
        }

        pub fn text_selection_toolbar(&self) -> toolbar::TextSelection {
            self.inner.text_toolbar.get()
        }

        pub fn insert_text_highlights(
            &self,
            surface: &Surface,
        ) -> Result<Vec<ItemAddress>, String> {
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

        pub fn sync_scope_selection(
            &self,
            selection: Option<&shrimply_timeline_edit::selection_state::SharedSelectionState>,
        ) {
            let target = selection
                .and_then(|selection| crate::scope_clip(&self.inner.project.borrow(), selection));
            let mut current = self.inner.scope_target.borrow_mut();
            if current.as_deref() == target.as_ref() {
                return;
            }
            *current = target.map(Arc::new);
            send(
                &self.inner.video_tx,
                VideoCommand::SetScopeTarget(current.clone()),
            );
            if current.is_some() {
                self.request_current_frame();
            }
        }

        pub fn scope_target(&self) -> Option<Arc<ItemAddress>> {
            self.inner.scope_target.borrow().clone()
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

        fn flush_live_base(
            &self,
            mut with_surface: impl FnMut(&mut dyn FnMut(&mut Surface)),
        ) -> bool {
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
            let mut update = PreviewMediaUpdate {
                visual: None,
                toolbar_changed: false,
                running: true,
                errors: Vec::new(),
            };
            let mut render_loading = None;
            let mut loading_position = None;
            let mut render_error = false;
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
                    event @ VideoEvent::Frame {
                        position,
                        revision,
                        settled,
                        loading,
                        render_generation,
                        ..
                    } if self
                        .inner
                        .video_tx
                        .render_generation_is_current(render_generation) =>
                    {
                        loading_position = if loading {
                            Some(position)
                        } else if settled {
                            None
                        } else {
                            loading_position
                        };
                        render_loading = Some(!settled);
                        if self.accepts_revision(revision) {
                            update.visual = Some(event);
                        } else {
                            shrimply_profiling::increment(
                                "Preview / Stale project frames discarded",
                            );
                        }
                    }
                    event @ VideoEvent::Clear {
                        revision,
                        render_generation,
                        ..
                    } if self
                        .inner
                        .video_tx
                        .render_generation_is_current(render_generation) =>
                    {
                        loading_position = None;
                        render_loading = Some(false);
                        if self.accepts_revision(revision) {
                            update.visual = Some(event);
                        }
                    }
                    VideoEvent::Manim(update) => shrimply_editor_state::manim_status::apply(
                        &self.inner.project,
                        &self.inner.player_state,
                        update,
                    ),
                    VideoEvent::RenderError {
                        render_generation, ..
                    } if !self
                        .inner
                        .video_tx
                        .render_generation_is_current(render_generation) => {}
                    VideoEvent::RenderError { error, .. } | VideoEvent::Error(error) => {
                        tracing::error!(%error, "video compositor error");
                        render_loading = Some(false);
                        render_error = true;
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
                });
                if accepted {
                    let mut pipeline = self.inner.pipeline.borrow_mut();
                    match event {
                        VideoEvent::Frame {
                            frame,
                            position,
                            revision,
                            excluded_item_id,
                            accuracy,
                            settled,
                            ..
                        } => {
                            let capture = (excluded_item_id.is_none()
                                && accuracy.content_accurate()
                                && *settled)
                                .then(|| frame.text_capture())
                                .flatten();
                            pipeline.on_frame(*position, *revision, *accuracy, *settled, capture);
                        }
                        VideoEvent::Clear {
                            position, revision, ..
                        } => {
                            pipeline.on_clear(*position, *revision);
                        }
                        _ => {}
                    }
                } else {
                    update.visual = None;
                }
            }
            let now = Instant::now();
            if let Some(position) = loading_position {
                self.inner.pipeline.borrow_mut().on_loading(position, now);
            }
            if render_error {
                self.inner.pipeline.borrow_mut().on_error();
            }
            self.flush_live_base(&mut with_surface);
            let player = player_state::snapshot(&self.inner.player_state);
            let mut text = toolbar::TextSelection {
                enabled: self.inner.text_selection_enabled.get(),
                ..Default::default()
            };
            let mut editing = false;
            with_surface(&mut |surface| {
                surface.sync_text_selection();
                editing = surface.editing();
            });
            let still = !player.playing
                && !player.scrubbing
                && !editing
                && !shrimply_project_document::project::provisional_gesture_active();
            let step = {
                let mut server = self.inner.compute_server.borrow_mut();
                server.poll();
                text.available = server.available;
                let mut pipeline = self.inner.pipeline.borrow_mut();
                let step = pipeline.poll(pipeline::Environment {
                    now,
                    visible: self.inner.visible.get(),
                    position: player.position,
                    revision: self.inner.latest_revision.get(),
                    still,
                    ocr_enabled: text.available && text.enabled,
                    server_url: &server.url,
                });
                text.recognizing = pipeline.recognizing();
                step
            };
            if let Some((position, accuracy)) = step.render {
                send(
                    &self.inner.video_tx,
                    VideoCommand::Render { position, accuracy },
                );
            }
            let mut ocr_update = step.ocr;
            if ocr_update.is_some() {
                with_surface(&mut |surface| match ocr_update.take() {
                    Some(pipeline::OcrUpdate::Reset) => surface.reset_text(),
                    Some(pipeline::OcrUpdate::Started) => surface.begin_text_recognition(),
                    Some(pipeline::OcrUpdate::Finished {
                        position,
                        revision,
                        result,
                    }) => surface.finish_text_recognition(
                        ocr::Frame {
                            position,
                            revision,
                            latest_revision: self.inner.latest_revision.clone(),
                        },
                        result,
                    ),
                    None => {}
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
            let render_elapsed = match update.visual.as_ref() {
                Some(
                    VideoEvent::Frame { render_elapsed, .. }
                    | VideoEvent::Clear { render_elapsed, .. },
                ) => Some(*render_elapsed),
                _ => None,
            };
            update.toolbar_changed =
                self.inner
                    .toolbar
                    .borrow_mut()
                    .update(render_loading, render_elapsed, lagging)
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
            self.inner.stop();
        }

        /// Drain a retiring compositor without blocking the UI between frames.
        pub fn poll_stopped(&self) -> bool {
            self.stop();
            let events = self.inner.video_rx.borrow();
            loop {
                match events.try_recv() {
                    Ok(_) => continue,
                    Err(TryRecvError::Empty) => return false,
                    Err(TryRecvError::Disconnected) => return true,
                }
            }
        }

        /// Stop the compositor before the host tears down its graphics runtime.
        /// Drain the bounded mailbox so a producer blocked on a final frame can
        /// reach Stop. run_gpu_worker drops its backend before closing the channel.
        pub fn stop_and_wait(&self) {
            self.stop();
            let events = self.inner.video_rx.borrow();
            while events.recv().is_ok() {}
        }

        pub fn set_preview_extent(&self, extent: Option<[u32; 2]>) {
            // Preserve explicit pixel sampling when the user requests it.
            let extent = extent.filter(|_| {
                preferences_store::preview_downsample_method(&self.inner.preferences)
                    != preferences_store::PreviewDownsampleMethod::Nearest
            });
            if self.inner.preview_extent.replace(extent) == extent {
                return;
            }
            send(&self.inner.video_tx, VideoCommand::SetPreviewExtent(extent));
            if extent.is_none() {
                self.request_current_frame();
            }
        }

        /// Hidden native surfaces can retain the player clock without rendering frames.
        pub fn set_visible(&self, visible: bool) {
            if self.inner.visible.replace(visible) == visible {
                return;
            }
            if visible {
                self.request_current_frame();
            } else {
                self.inner.pipeline.borrow_mut().clear();
            }
        }

        fn request_current_frame(&self) {
            if self.inner.visible.get() && !self.inner.stopped.get() {
                let snapshot = player_state::snapshot(&self.inner.player_state);
                self.schedule_render(
                    snapshot.position,
                    self.inner.latest_revision.get(),
                    CompositeAccuracy::FULLY_ACCURATE,
                    snapshot.playing,
                );
            }
        }

        fn schedule_render(
            &self,
            position: Time,
            revision: u64,
            accuracy: CompositeAccuracy,
            playing: bool,
        ) {
            if let Some((position, accuracy)) = self.inner.pipeline.borrow_mut().schedule(
                position,
                revision,
                accuracy,
                playing,
                Instant::now(),
            ) {
                send(
                    &self.inner.video_tx,
                    VideoCommand::Render { position, accuracy },
                );
            }
        }

        pub fn next_update(&self) -> Option<Duration> {
            if !self.inner.visible.get() {
                return None;
            }
            self.inner.pipeline.borrow().next_update(Instant::now())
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
                        player_state::PlayerEvent::State(_)
                        | player_state::PlayerEvent::Presence => None,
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
                        if media.inner.record_performance
                            && snapshot.playing
                            && natural_playback
                            && position_changed
                        {
                            shrimply_profiling::increment(
                                "Preview requests / Playback clock steps",
                            );
                            if snapshot.playback_speed
                                == shrimply_project_document::project::default_playback_speed()
                            {
                                let advanced = snapshot
                                    .position
                                    .as_frame(snapshot.frame_rate)
                                    .saturating_sub(
                                        previous_position.as_frame(snapshot.frame_rate),
                                    );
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
                        media.schedule_render(
                            snapshot.position,
                            media.inner.latest_revision.get(),
                            accuracy,
                            snapshot.playing,
                        );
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
}
