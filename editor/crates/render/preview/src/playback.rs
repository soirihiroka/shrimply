pub mod toolbar;
use panko_core::Time;
use shrimply_editor_state::playback_state::{self, SharedPlaybackState};
use shrimply_preview_interaction::surface::Surface;
use shrimply_preview_provider::{PreviewRefresh, PreviewResponse};

pub fn apply_interaction_edit(
    playback_state: &SharedPlaybackState,
    response: &PreviewResponse,
    surface: &mut Surface,
) {
    if response.edit.refresh != PreviewRefresh::NONE {
        playback_state::refresh_project(
            playback_state,
            playback_state::ProjectChange {
                video: response.edit.refresh.contains(PreviewRefresh::PREVIEW),
                live_preview: response.edit.is_live(),
                inspector: response.edit.refresh.contains(PreviewRefresh::INSPECTOR),
                ..Default::default()
            },
        );
    }
    if response.edit.commits() {
        let revision = playback_state::snapshot(playback_state).revision;
        surface.project_committed(revision);
    }
}

pub fn visible_times(snapshot: playback_state::Snapshot, range: Option<[Time; 2]>) -> (Time, Time) {
    range.map_or((snapshot.position, snapshot.duration), |[start, end]| {
        (
            snapshot.position.clamp(start, end).saturating_sub(start),
            end.saturating_sub(start),
        )
    })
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
            EventReceiver, PlaybackRenderObserver, PlaybackTiming, RenderResourceConfig,
            VideoCommand, VideoCommandSender, VideoEvent,
        },
    };
    use shrimply_nori_components::MediaStatus;
    use shrimply_playback_performance as playback_performance;
    use shrimply_preview_interaction::ocr;
    use shrimply_preview_provider::{
        accuracy::LOCAL_SCRUB_WINDOW_SECONDS, playback::playback_lagging,
    };
    use shrimply_project_document::project::{ItemAddress, Project, scaled_time_delta};
    use shrimply_settings as preferences_store;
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
        fn media_screens(&self) -> &crate::MediaScreens;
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
        playback_state: SharedPlaybackState,
        displayed_position: Cell<Option<Time>>,
        pending_presentation: Cell<Option<(PlaybackTiming, Time)>>,
        media_status: MediaStatus<ItemAddress>,
        toolbar: RefCell<toolbar::Toolbar>,
        expected_revision: Cell<u64>,
        latest_revision: Rc<Cell<u64>>,
        pipeline: RefCell<pipeline::Pipeline>,
        stopped: Cell<bool>,
        visible: Cell<bool>,
        scope_target: RefCell<Option<Arc<ItemAddress>>>,
        rgb_scope: Cell<bool>,
        preview_extent: Cell<Option<[u32; 2]>>,
        app_settings: preferences_store::SharedSettings,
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

    fn resource_config(pref: &preferences_store::SettingsSnapshot) -> RenderResourceConfig {
        RenderResourceConfig {
            maximum_temporal_decoders: pref.temporal_decoder_pool_size as usize,
            gpu_host_memory_gib: pref.gpu_host_memory_gib,
        }
    }

    impl<F: PreviewFrameCapture + 'static> PreviewMedia<F> {
        pub fn new(
            project: Rc<RefCell<Project>>,
            playback_state: SharedPlaybackState,
            playback_performance: Option<playback_performance::SharedCollector>,
            app_settings: preferences_store::SharedSettings,
            read_only: bool,
            spawn: impl FnOnce(
                Project,
                RenderResourceConfig,
                Option<PlaybackRenderObserver>,
            ) -> (VideoCommandSender, EventReceiver<VideoEvent<F>>),
        ) -> Self {
            let pref = preferences_store::snapshot(&app_settings);
            let config = resource_config(&pref);
            let observer = playback_performance.map(|perf| -> PlaybackRenderObserver {
                Arc::new(move |event| playback_performance::record_render_event(&perf, event))
            });
            let (video_tx, video_rx) = spawn(project.borrow().clone(), config, observer);
            let snapshot = playback_state::snapshot(&playback_state);
            let media = Self {
                inner: Rc::new(State {
                    video_tx,
                    video_rx: RefCell::new(video_rx),
                    project: project.clone(),
                    playback_state: playback_state.clone(),
                    displayed_position: Cell::new(None),
                    pending_presentation: Cell::new(None),
                    media_status: MediaStatus::default(),
                    toolbar: RefCell::default(),
                    expected_revision: Cell::new(snapshot.revision),
                    latest_revision: Rc::new(Cell::new(snapshot.revision)),
                    pipeline: RefCell::default(),
                    stopped: Cell::new(false),
                    visible: Cell::new(true),
                    scope_target: RefCell::default(),
                    rgb_scope: Cell::default(),
                    preview_extent: Cell::default(),
                    app_settings: app_settings.clone(),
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
            preferences_store::connect_weak(&app_settings, &media.inner, move |media, pref| {
                if media.stopped.get() {
                    return;
                }
                if !read_only {
                    shrimply_visual::inochi::set_server_urls(&pref.compute_server_urls);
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
            rgb: bool,
        ) {
            let rgb = selection.is_some() && rgb;
            let was_rgb = self.inner.rgb_scope.replace(rgb);
            let target = selection.and_then(|s| crate::scope_clip(&self.inner.project.borrow(), s));
            let mut current = self.inner.scope_target.borrow_mut();
            let changed = current.as_deref() != target.as_ref();
            if changed || was_rgb != rgb {
                *current = target.map(Arc::new);
                send(
                    &self.inner.video_tx,
                    VideoCommand::SetScopeTarget(current.clone(), rgb),
                );
            }
            if (changed && current.is_some()) || (rgb && !was_rgb) {
                self.request_current_frame();
            }
        }

        pub fn scope_target(&self) -> Option<Arc<ItemAddress>> {
            self.inner.scope_target.borrow().clone()
        }

        pub fn apply_interaction(&self, response: &PreviewResponse, surface: &mut Surface) {
            let exclusion = surface.exclusion_update();
            if let Some(exclusion) = exclusion {
                send(
                    &self.inner.video_tx,
                    VideoCommand::SetPreviewExclusion(exclusion),
                );
            }
            apply_interaction_edit(&self.inner.playback_state, response, surface);
            let live_render = self.flush_live_base(surface);
            if exclusion.is_some()
                && !live_render
                && !response.edit.refresh.contains(PreviewRefresh::PREVIEW)
            {
                self.request_current_frame();
            }
        }

        fn flush_live_base(&self, surface: &mut Surface) -> bool {
            if !self.inner.visible.get() || !surface.take_live_base_request() {
                return false;
            }
            playback_state::refresh_project(
                &self.inner.playback_state,
                playback_state::ProjectChange {
                    video: true,
                    live_preview: true,
                    ..Default::default()
                },
            );
            let revision = playback_state::snapshot(&self.inner.playback_state).revision;
            surface.live_base_requested(revision);
            true
        }

        pub fn presentation_pending(&self) -> bool {
            self.inner.pending_presentation.get().is_some()
        }

        pub fn frame_presented(&self) -> Option<(PlaybackTiming, Time)> {
            let (timing, position) = self.inner.pending_presentation.take()?;
            if let Some(observer) = &self.inner.video_tx.playback_observer {
                shrimply_profiling::record(
                    "Preview / Worker ready to presentation",
                    timing.ready.elapsed(),
                );
                observer(playback_performance::RenderEvent::Completed {
                    request_id: timing.request_id,
                    position,
                    elapsed: timing.requested.elapsed(),
                });
            }
            Some((timing, position))
        }

        pub fn preview_extent(&self) -> Option<[u32; 2]> {
            self.inner.preview_extent.get()
        }

        pub fn poll(&self, surface: &mut Surface) -> PreviewMediaUpdate<F> {
            let status = &self.inner.media_status;
            let mut update = PreviewMediaUpdate {
                visual: None,
                toolbar_changed: false,
                running: true,
                errors: Vec::new(),
            };
            let mut render_loading = None;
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
                    event @ (VideoEvent::Frame {
                        revision,
                        render_generation,
                        ..
                    }
                    | VideoEvent::Clear {
                        revision,
                        render_generation,
                        ..
                    }) if self
                        .inner
                        .video_tx
                        .render_generation_is_current(render_generation) =>
                    {
                        if revision >= expected_revision {
                            update.visual = Some(event);
                        } else {
                            shrimply_profiling::increment(
                                "Preview / Stale project frames discarded",
                            );
                        }
                    }
                    VideoEvent::Manim(u) => {
                        shrimply_editor_state::manim_status::apply(
                            &self.inner.project,
                            &self.inner.playback_state,
                            u,
                        );
                    }
                    VideoEvent::RenderError {
                        render_generation, ..
                    } if !self
                        .inner
                        .video_tx
                        .render_generation_is_current(render_generation) => {}
                    VideoEvent::RenderError { error, .. } => {
                        status.finish_request();
                        update.errors.push(error);
                    }
                    VideoEvent::Error(error) => update.errors.push(error),
                    _ => {}
                }
            }
            let mut render_elapsed = None;
            if let Some(event) = &update.visual {
                let accepted = match event {
                    VideoEvent::Frame {
                        audio_analysis,
                        position,
                        revision,
                        excluded_item_id,
                        playback,
                        ..
                    }
                    | VideoEvent::Clear {
                        audio_analysis,
                        position,
                        revision,
                        excluded_item_id,
                        playback,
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
                            // A newer picture can replace this one before the next redraw.
                            self.inner
                                .pending_presentation
                                .set(playback.map(|timing| (timing, *position)));
                        }
                        ok
                    }
                    _ => false,
                };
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
                            render_loading =
                                Some(*loading || !*settled && frame.media_screens().is_empty());
                        }
                        VideoEvent::Clear {
                            position,
                            revision,
                            render_elapsed: elapsed,
                            ..
                        } => {
                            render_elapsed = Some(*elapsed);
                            pipeline.on_clear(*position, *revision);
                            render_loading = Some(false);
                        }
                        _ => {}
                    }
                } else {
                    update.visual = None;
                }
            }
            match &update.visual {
                Some(VideoEvent::Frame { frame, .. }) => status.update(frame.media_screens()),
                Some(VideoEvent::Clear { .. }) => status.update(&Default::default()),
                _ => {}
            }
            let now = Instant::now();
            if !update.errors.is_empty() {
                for error in &update.errors {
                    tracing::error!(%error, "video compositor error");
                }
                render_loading = Some(false);
                self.inner.pipeline.borrow_mut().on_error();
            }
            self.flush_live_base(surface);
            let player = playback_state::snapshot(&self.inner.playback_state);
            if !update.running
                || !update.errors.is_empty()
                || (self.inner.displayed_position.get() == Some(player.position)
                    && render_loading == Some(false))
            {
                playback_state::set_preview_pending(&self.inner.playback_state, false);
            }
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
            surface.sync_text_selection();
            let still = !player.playing
                && !player.scrubbing
                && !surface.editing()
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
            if let Some(ocr_update) = step.ocr {
                match ocr_update {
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
                }
            }
            let text_changed = self.inner.text_toolbar.replace(text) != text;
            let lagging = player.playing
                && playback_lagging(
                    true,
                    player.position,
                    self.inner.displayed_position.get(),
                    scaled_time_delta(
                        self.inner.project.borrow().frame_step(),
                        player.playback_speed.abs(),
                    ),
                );
            if !update.running || !self.inner.visible.get() {
                status.update(&Default::default());
            }
            update.toolbar_changed =
                self.inner
                    .toolbar
                    .borrow_mut()
                    .update(render_loading, render_elapsed, lagging)
                    || text_changed;
            update
        }

        pub fn media_status(&self) -> &MediaStatus<ItemAddress> {
            &self.inner.media_status
        }

        pub fn toolbar(&self) -> std::cell::Ref<'_, toolbar::Toolbar> {
            self.inner.toolbar.borrow()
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
                preferences_store::preview_downsample_method(&self.inner.app_settings)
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
                self.inner.media_status.update(&Default::default());
                playback_state::set_preview_pending(&self.inner.playback_state, false);
            }
        }

        fn request_current_frame(&self) {
            if self.inner.visible.get() && !self.inner.stopped.get() {
                let s = playback_state::snapshot(&self.inner.playback_state);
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
                if !playing {
                    playback_state::set_preview_pending(&self.inner.playback_state, true);
                }
                self.render(position, accuracy);
            }
        }

        fn connect(&self) {
            let playback_state = &self.inner.playback_state;
            let alive = Rc::downgrade(&self.inner);
            let weak = alive.clone();
            let init = playback_state::snapshot(playback_state);
            let last_position = Rc::new(Cell::new(init.position));
            let last_playing = Rc::new(Cell::new(init.playing));
            playback_state::connect_while_alive_named(
                playback_state,
                "preview media sync",
                move || alive.upgrade().is_some_and(|s| !s.stopped.get()),
                move |event| {
                    let Some(inner) = weak.upgrade().filter(|s| !s.stopped.get()) else {
                        return;
                    };
                    let media = Self { inner };
                    let snapshot = playback_state::snapshot(&media.inner.playback_state);
                    let pos_changed = last_position.get() != snapshot.position;
                    let play_changed = last_playing.get() != snapshot.playing;
                    let (step, natural_playback, project_change) = match event {
                        playback_state::PlaybackEvent::State(s) => (
                            matches!(s.position, Some(playback_state::PositionChange::Step)),
                            matches!(s.position, Some(playback_state::PositionChange::Playback)),
                            None,
                        ),
                        playback_state::PlaybackEvent::Project(change) => {
                            (false, false, Some(change))
                        }
                        playback_state::PlaybackEvent::Presence => (false, false, None),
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
                        if invalidation.cancels_render(change.live_preview) {
                            media.inner.expected_revision.set(snapshot.revision);
                        }
                    }
                    if media.inner.visible.get()
                        && (pos_changed
                            || play_changed
                            || project_change.is_some_and(|c| c.video || c.audio))
                    {
                        let prev_pos = last_position.get();
                        if media.inner.video_tx.playback_observer.is_some()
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

#[cfg(test)]
mod tests {
    use super::*;
    use panko_core::Fraction;
    use std::rc::Rc;

    #[test]
    fn item_preview_publishes_one_valid_position_per_refresh() {
        let player =
            playback_state::new_item_preview(Time::from_seconds(10), Fraction::from(24_u8));
        playback_state::seek_step(&player, Time::from_seconds(3));
        let (send, updates) = std::sync::mpsc::channel();
        let weak = Rc::downgrade(&player);
        playback_state::connect_named(&player, "item preview", move |_| {
            let snapshot = playback_state::snapshot(&weak.upgrade().unwrap());
            send.send((snapshot.duration, snapshot.position)).unwrap();
        });

        for (fps, duration, expected) in [
            (24_u8, Time::from_seconds(5), Time::from_seconds(3)),
            (24, Time::from_seconds(12), Time::from_seconds(3)),
            (24, Time::from_seconds(3), Time::from_fraction(71, 24)),
            // At 10 fps the previous frame rounds up to the exclusive end.
            (10, Time::from_seconds(3), Time::from_fraction(29, 10)),
            (10, Time::from_fraction(201, 100), Time::from_seconds(2)),
            (10, Time::ZERO, Time::ZERO),
        ] {
            playback_state::refresh_project(
                &player,
                playback_state::ProjectChange {
                    duration: Some(duration),
                    frame_rate: Some(Fraction::from(fps)),
                    video: true,
                    ..Default::default()
                },
            );
            assert_eq!(updates.try_recv().unwrap(), (duration, expected));
            assert!(updates.try_recv().is_err());
        }
    }

    #[test]
    fn item_preview_bounds_seeks_after_snapping_without_limiting_other_players() {
        let fps = Fraction::new(30_000_u64, 1_001_u64);
        let end = Time::from_fraction(1001, 1000);
        let item = playback_state::new_item_preview(end, fps);
        let last = Time::from_fraction(29 * 1_001, 30_000);
        playback_state::seek_step(&item, Time::from_seconds(1));
        assert_eq!(playback_state::current_time(&item), last);
        playback_state::seek_time(&item, Time::from_seconds(3));
        assert_eq!(playback_state::current_time(&item), last);
        let other = playback_state::new(end, fps);
        playback_state::seek_step(&other, end);
        assert_eq!(playback_state::current_time(&other), end);
        playback_state::seek_time(&other, end.saturating_add(end));
        assert_eq!(
            playback_state::current_time(&other),
            end.saturating_add(end)
        );
    }
}
