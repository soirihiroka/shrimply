pub mod toolbar;
use panko_core::Time;
use shrimply_editor_state::player_state::{self, SharedPlayerState};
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
    let (first, past_last) = (
        start.as_frame_ceil(snapshot.frame_rate),
        end.as_frame_ceil(snapshot.frame_rate),
    );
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
    use shrimply_components_nori::{MediaScreen, MediaStatus};
    use shrimply_playback_performance as playback_performance;
    use shrimply_preferences_core as preferences_store;
    use shrimply_preview_interaction_nori::ocr;
    use shrimply_preview_provider_nori::{
        accuracy::LOCAL_SCRUB_WINDOW_SECONDS, playback::playback_lagging,
    };
    use shrimply_project_document::project::{ItemAddress, Project, scaled_time_delta};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        sync::{
            Arc,
            mpsc::{self, Receiver, TryRecvError},
        },
        time::{Duration, Instant},
    };

    const OCR_SERVER_CHECK_INTERVAL: Duration = Duration::from_secs(10);
    pub use pipeline::PngCapture;

    pub trait PreviewFrameCapture {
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
        media_status: MediaStatus,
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
        urls: Vec<String>,
        active_url: String,
        next_check: Option<Instant>,
        pending: Option<Receiver<String>>,
    }

    impl OcrServer {
        fn set_urls(&mut self, urls: &[String]) {
            if self.urls != urls {
                *self = Self {
                    urls: urls.to_vec(),
                    ..Self::default()
                };
            }
        }

        fn available(&self) -> bool {
            !self.active_url.is_empty()
        }

        fn poll(&mut self) {
            if let Some(pending) = &self.pending {
                self.active_url = match pending.try_recv() {
                    Ok(url) => url,
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => String::new(),
                };
                self.pending = None;
            }
            let now = Instant::now();
            if self.urls.is_empty() || self.next_check.is_some_and(|next| next > now) {
                return;
            }
            self.next_check = Some(now + OCR_SERVER_CHECK_INTERVAL);
            let urls = self.urls.clone();
            let (send, reply) = mpsc::channel();
            match shrimply_rpc::spawn(async move {
                let mut found = String::new();
                for url in urls {
                    if preferences_store::compute_server_status(&url)
                        .await
                        .is_ok_and(|s| s.capabilities.iter().any(|svc| svc.starts_with("ocr:")))
                    {
                        found = url;
                        break;
                    }
                }
                let _ = send.send(found);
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

    fn resource_config(pref: &preferences_store::PreferencesSnapshot) -> RenderResourceConfig {
        RenderResourceConfig {
            maximum_temporal_decoders: pref.temporal_decoder_pool_size as usize,
            gpu_host_memory_gib: pref.gpu_host_memory_gib,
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
            let pref = preferences_store::snapshot(&preferences);
            let config = resource_config(&pref);
            let record_performance = playback_performance.is_some();
            let observer = playback_performance.map(|perf| -> PlaybackRenderObserver {
                Arc::new(move |event| playback_performance::record_render_event(&perf, event))
            });
            let (video_tx, video_rx) = spawn(project.borrow().clone(), config, observer);
            let snapshot = player_state::snapshot(&player_state);
            let media = Self {
                inner: Rc::new(State {
                    video_tx,
                    video_rx: RefCell::new(video_rx),
                    project: project.clone(),
                    player_state: player_state.clone(),
                    displayed_position: Cell::new(None),
                    media_status: MediaStatus::default(),
                    toolbar: RefCell::default(),
                    expected_revision: Cell::new(snapshot.revision),
                    latest_revision: Rc::new(Cell::new(snapshot.revision)),
                    pipeline: RefCell::default(),
                    stopped: Cell::new(false),
                    record_performance,
                    visible: Cell::new(true),
                    scope_target: RefCell::default(),
                    preview_extent: Cell::default(),
                    preferences: preferences.clone(),
                    text_selection_enabled: Cell::new(!read_only && pref.preview_ocr_enabled),
                    text_toolbar: Cell::default(),
                    compute_server: RefCell::new(OcrServer {
                        urls: if read_only {
                            Vec::new()
                        } else {
                            pref.compute_server_urls.clone()
                        },
                        ..OcrServer::default()
                    }),
                }),
            };
            let configured = Cell::new(config);
            preferences_store::connect_weak(&preferences, &media.inner, move |media, pref| {
                if media.stopped.get() {
                    return;
                }
                if !read_only {
                    shrimply_audio_engine::pneuma::set_server_urls(&pref.compute_server_urls);
                    media.text_selection_enabled.set(pref.preview_ocr_enabled);
                    media
                        .compute_server
                        .borrow_mut()
                        .set_urls(&pref.compute_server_urls);
                }
                let next = resource_config(pref);
                if configured.replace(next) != next {
                    send(&media.video_tx, VideoCommand::ConfigureResources(next));
                }
            });
            media.connect();
            send(
                &media.inner.video_tx,
                VideoCommand::SetProject {
                    project: Arc::new(project.borrow().clone()),
                    revision: snapshot.revision,
                    invalidation: ProjectInvalidation::Assets,
                    live_preview: false,
                },
            );
            media.schedule_render(
                snapshot.position,
                snapshot.revision,
                CompositeAccuracy::FULLY_ACCURATE,
                snapshot.playing,
            );
            media
        }

        pub fn text_selection_toolbar(&self) -> toolbar::TextSelection {
            self.inner.text_toolbar.get()
        }

        pub fn sync_scope_selection(
            &self,
            selection: Option<&shrimply_timeline_edit::selection_state::SharedSelectionState>,
        ) {
            let target = selection.and_then(|s| crate::scope_clip(&self.inner.project.borrow(), s));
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
                with_surface(apply)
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

        pub fn poll_with_surface(
            &self,
            mut with_surface: impl FnMut(&mut dyn FnMut(&mut Surface)),
        ) -> PreviewMediaUpdate<F> {
            let status = &self.inner.media_status;
            let previous = status.screen();
            let mut update = PreviewMediaUpdate {
                visual: None,
                toolbar_changed: false,
                running: true,
                errors: Vec::new(),
            };
            let (mut render_loading, mut loading_position) = (None, None);
            let expected_revision = self.inner.expected_revision.get();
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
                        if revision >= expected_revision {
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
                        if revision >= expected_revision {
                            update.visual = Some(event);
                        }
                    }
                    VideoEvent::Manim(u) => {
                        shrimply_editor_state::manim_status::apply(
                            &self.inner.project,
                            &self.inner.player_state,
                            u,
                        );
                    }
                    VideoEvent::RenderError {
                        render_generation, ..
                    } if !self
                        .inner
                        .video_tx
                        .render_generation_is_current(render_generation) => {}
                    VideoEvent::RenderError {
                        media_offline,
                        error,
                        ..
                    } => {
                        status.update(media_offline.then_some(MediaScreen::Offline));
                        if media_offline {
                            update.visual = None;
                        }
                        update.errors.push(error);
                    }
                    VideoEvent::Error(error) => update.errors.push(error),
                    _ => {}
                }
            }
            let mut render_elapsed = None;
            if let Some(event) = &update.visual {
                let mut accepted = false;
                with_surface(&mut |surface| {
                    accepted = match event {
                        VideoEvent::Frame { loading: true, .. } => true,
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
                            let ok = surface.presented(
                                *revision,
                                *position,
                                *excluded_item_id,
                                audio_analysis,
                            );
                            if ok {
                                self.inner.displayed_position.set(Some(*position));
                            }
                            ok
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
                            loading,
                            settled,
                            render_elapsed: elapsed,
                            ..
                        } => {
                            render_elapsed = Some(*elapsed);
                            let capture = (excluded_item_id.is_none()
                                && accuracy.content_accurate()
                                && *settled)
                                .then(|| frame.text_capture())
                                .flatten();
                            pipeline.on_frame(*position, *revision, *accuracy, *settled, capture);
                            status.update(loading.then_some(MediaScreen::Loading));
                            if *loading {
                                update.visual = None;
                            }
                        }
                        VideoEvent::Clear {
                            position,
                            revision,
                            render_elapsed: elapsed,
                            ..
                        } => {
                            render_elapsed = Some(*elapsed);
                            pipeline.on_clear(*position, *revision);
                            status.update(None);
                        }
                        _ => {}
                    }
                } else {
                    update.visual = None;
                }
            }
            let now = Instant::now();
            if let Some(pos) = loading_position {
                self.inner.pipeline.borrow_mut().on_loading(pos, now);
            }
            if !update.errors.is_empty() {
                for error in &update.errors {
                    tracing::error!(%error, "video compositor error");
                }
                render_loading = Some(false);
                self.inner.pipeline.borrow_mut().on_error();
            }
            self.flush_live_base(&mut with_surface);
            let player = player_state::snapshot(&self.inner.player_state);
            // Nearby seeks and playback frames can share a generation. An older
            // picture is useful, but the newest position is still outstanding.
            if update.visual.is_some()
                && self.inner.visible.get()
                && self.inner.displayed_position.get() != Some(player.position)
            {
                status.request();
            }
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
                text.available = server.available();
                let mut pipeline = self.inner.pipeline.borrow_mut();
                let step = pipeline.poll(pipeline::Environment {
                    now,
                    visible: self.inner.visible.get(),
                    position: player.position,
                    revision: self.inner.latest_revision.get(),
                    still,
                    ocr_enabled: text.available && text.enabled,
                    server_url: &server.active_url,
                });
                text.recognizing = pipeline.recognizing();
                step
            };
            if let Some((position, accuracy)) = step.render {
                self.render(position, accuracy);
            }
            if let Some(mut ocr_update) = step.ocr {
                with_surface(&mut |surface| match std::mem::replace(
                    &mut ocr_update,
                    pipeline::OcrUpdate::Reset,
                ) {
                    pipeline::OcrUpdate::Reset => surface.reset_text(),
                    pipeline::OcrUpdate::Started => surface.begin_text_recognition(),
                    pipeline::OcrUpdate::Finished {
                        position,
                        revision,
                        result,
                    } => {
                        surface.finish_text_recognition(
                            ocr::Frame {
                                position,
                                revision,
                                latest_revision: self.inner.latest_revision.clone(),
                            },
                            result,
                        );
                    }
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
            if update.running && self.inner.visible.get() {
                status.poll();
            } else {
                status.update(None);
            }
            update.toolbar_changed =
                self.inner
                    .toolbar
                    .borrow_mut()
                    .update(render_loading, render_elapsed, lagging)
                    || text_changed
                    || previous != status.screen();
            update
        }

        pub fn media_status(&self) -> &MediaStatus {
            &self.inner.media_status
        }

        pub fn toolbar(&self) -> toolbar::Presentation {
            let speed = player_state::snapshot(&self.inner.player_state).playback_speed;
            self.inner.toolbar.borrow().presentation(speed)
        }

        pub fn poll_stopped(&self) -> bool {
            self.inner.stop();
            let events = self.inner.video_rx.borrow();
            loop {
                match events.try_recv() {
                    Ok(_) => continue,
                    Err(TryRecvError::Empty) => return false,
                    Err(TryRecvError::Disconnected) => return true,
                }
            }
        }

        pub fn stop_and_wait(&self) {
            self.inner.stop();
            let events = self.inner.video_rx.borrow();
            while events.recv().is_ok() {}
        }

        pub fn set_preview_extent(&self, extent: Option<[u32; 2]>) {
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

        pub fn set_visible(&self, visible: bool) {
            if self.inner.visible.replace(visible) == visible {
                return;
            }
            if visible {
                self.request_current_frame();
            } else {
                self.inner.pipeline.borrow_mut().clear();
                self.inner.media_status.update(None);
            }
        }

        fn request_current_frame(&self) {
            if self.inner.visible.get() && !self.inner.stopped.get() {
                let s = player_state::snapshot(&self.inner.player_state);
                self.schedule_render(
                    s.position,
                    self.inner.latest_revision.get(),
                    CompositeAccuracy::FULLY_ACCURATE,
                    s.playing,
                );
            }
        }

        fn render(&self, position: Time, accuracy: CompositeAccuracy) {
            if send(
                &self.inner.video_tx,
                VideoCommand::Render { position, accuracy },
            ) {
                self.inner.media_status.request();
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
                self.render(position, accuracy);
            }
        }

        fn connect(&self) {
            let player_state = &self.inner.player_state;
            let alive = Rc::downgrade(&self.inner);
            let weak = alive.clone();
            let init = player_state::snapshot(player_state);
            let last_position = Rc::new(Cell::new(init.position));
            let last_playing = Rc::new(Cell::new(init.playing));
            player_state::connect_while_alive_named(
                player_state,
                "preview media sync",
                move || alive.upgrade().is_some_and(|s| !s.stopped.get()),
                move |event| {
                    let Some(inner) = weak.upgrade().filter(|s| !s.stopped.get()) else {
                        return;
                    };
                    let media = Self { inner };
                    let snapshot = player_state::snapshot(&media.inner.player_state);
                    let pos_changed = last_position.get() != snapshot.position;
                    let play_changed = last_playing.get() != snapshot.playing;
                    let (step, natural_playback, project_change) = match event {
                        player_state::PlayerEvent::State(s) => (
                            matches!(s.position, Some(player_state::PositionChange::Step)),
                            matches!(s.position, Some(player_state::PositionChange::Playback)),
                            None,
                        ),
                        player_state::PlayerEvent::Project(change) => (false, false, Some(change)),
                        player_state::PlayerEvent::Presence => (false, false, None),
                    };
                    if let Some(change) = project_change
                        && (change.audio || change.video)
                    {
                        let invalidation = ProjectInvalidation::from_change(&change);
                        send(
                            &media.inner.video_tx,
                            VideoCommand::SetProject {
                                project: Arc::new(media.inner.project.borrow().clone()),
                                revision: snapshot.revision,
                                invalidation,
                                live_preview: change.live_preview,
                            },
                        );
                        media.inner.latest_revision.set(snapshot.revision);
                        if !change.live_preview || invalidation.invalidates_audio() {
                            media.inner.expected_revision.set(snapshot.revision);
                        }
                    }
                    if media.inner.visible.get()
                        && (pos_changed
                            || play_changed
                            || project_change.is_some_and(|c| c.video || c.audio))
                    {
                        let prev_pos = last_position.get();
                        if media.inner.record_performance
                            && snapshot.playing
                            && natural_playback
                            && pos_changed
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
                                    .saturating_sub(prev_pos.as_frame(snapshot.frame_rate));
                                shrimply_profiling::add_to_counter(
                                    "Preview requests / Project frames skipped by clock",
                                    advanced.saturating_sub(1),
                                );
                            }
                        }
                        let local_scrub = pos_changed
                            && !snapshot.playing
                            && !project_change.is_some_and(|c| c.video)
                            && snapshot.position.abs_diff(prev_pos)
                                <= Time::from_seconds(LOCAL_SCRUB_WINDOW_SECONDS);
                        let accuracy = if snapshot.playing {
                            if pos_changed && !natural_playback && !play_changed {
                                CompositeAccuracy::TIME_ACCURATE
                            } else {
                                CompositeAccuracy::CONTINUOUS_TIME_ACCURATE
                            }
                        } else if project_change.is_some_and(|c| c.video && c.live_preview) {
                            CompositeAccuracy::TIME_ACCURATE
                        } else if project_change.is_some_and(|c| c.video) {
                            CompositeAccuracy::BEST_EFFORT
                        } else if pos_changed && !step {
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
                    if pos_changed || play_changed {
                        last_position.set(snapshot.position);
                        last_playing.set(snapshot.playing);
                    }
                },
            );
        }
    }

    fn send(sender: &VideoCommandSender, command: VideoCommand) -> bool {
        if let Err(error) = sender.send(command) {
            tracing::warn!(%error, "could not send video compositor command");
            return false;
        }
        true
    }
}
