use super::*;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Condvar, Mutex};

#[cfg(not(target_arch = "wasm32"))]
mod prep {
    use super::*;

    #[derive(Clone, Eq, PartialEq)]
    pub(super) struct PrepKey {
        pub(super) fingerprint: String,
        pub(super) canvas: CanvasSize,
    }

    pub(super) struct PrepJob {
        pub(super) key: PrepKey,
        pub(super) prepared: Arc<Prepared>,
        pub(super) warm_time: ebi_core::Fraction,
    }

    pub(super) struct PreparedScene {
        pub(super) key: PrepKey,
        pub(super) scene: Arc<Scene>,
        pub(super) has_video: bool,
        pub(super) initial_frame: Option<(ebi_core::Fraction, Arc<Recording>)>,
    }

    struct PrefetchJob {
        scene: Arc<Scene>,
        time: ebi_core::Fraction,
    }

    struct PrepState {
        pending: Option<PrepJob>,
        in_flight: Option<PrepKey>,
        result: Option<(PrepKey, Result<PreparedScene, String>)>,
        prefetch_pending: Option<PrefetchJob>,
        prefetch_in_flight: Option<(usize, ebi_core::Fraction)>,
        prefetch_result: Option<(usize, ebi_core::Fraction, Result<Arc<Recording>, String>)>,
        waker: Option<crate::generated::SourceWake>,
        stopped: bool,
    }

    struct PrepShared {
        state: Mutex<PrepState>,
        wake: Condvar,
        prefetch_done: Condvar,
        has_result: AtomicBool,
    }

    pub(in super::super) struct ScenePrep {
        shared: Arc<PrepShared>,
    }

    impl ScenePrep {
        pub(super) fn new(waker: Option<crate::generated::SourceWake>) -> Result<Self, String> {
            let shared = Arc::new(PrepShared {
                state: Mutex::new(PrepState {
                    pending: None,
                    in_flight: None,
                    result: None,
                    prefetch_pending: None,
                    prefetch_in_flight: None,
                    prefetch_result: None,
                    waker,
                    stopped: false,
                }),
                wake: Condvar::new(),
                prefetch_done: Condvar::new(),
                has_result: AtomicBool::new(false),
            });
            let worker = shared.clone();
            std::thread::Builder::new()
                .name("ebi-scene-prep".into())
                .spawn(move || run_scene_prep(worker))
                .map_err(|error| {
                    format!("Could not start Ebi scene preparation worker: {error}")
                })?;
            Ok(Self { shared })
        }

        pub(in super::super) fn set_waker(&self, waker: Option<crate::generated::SourceWake>) {
            self.shared
                .state
                .lock()
                .expect("Ebi scene prep poisoned")
                .waker = waker;
        }

        pub(in super::super) fn has_result(&self) -> bool {
            self.shared.has_result.load(Ordering::Acquire)
        }

        pub(super) fn take_result(&self) -> Option<(PrepKey, Result<PreparedScene, String>)> {
            if !self.has_result() {
                return None;
            }
            let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
            self.shared.has_result.store(false, Ordering::Release);
            state.result.take()
        }

        pub(super) fn poll_or_request(
            &self,
            job: PrepJob,
        ) -> Option<Result<PreparedScene, String>> {
            let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
            self.shared.has_result.store(false, Ordering::Release);
            if let Some((key, outcome)) = state.result.take()
                && key == job.key
            {
                return Some(outcome);
            }
            if state.in_flight.as_ref() != Some(&job.key)
                && state.pending.as_ref().is_none_or(|p| p.key != job.key)
            {
                state.pending = Some(job);
                state.prefetch_pending = None;
                state.prefetch_result = None;
                self.shared.wake.notify_one();
            }
            None
        }

        /// Take a prefetched Ebi command recording if already ready or in-flight for
        /// `(scene, time)`.
        pub(super) fn take_prefetch(
            &self,
            scene: &Arc<Scene>,
            time: ebi_core::Fraction,
        ) -> Option<Result<Arc<Recording>, String>> {
            let scene_id = Arc::as_ptr(scene) as usize;
            let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
            while !state.stopped && state.prefetch_in_flight == Some((scene_id, time)) {
                state = self
                    .shared
                    .prefetch_done
                    .wait(state)
                    .expect("Ebi scene prep poisoned");
            }
            if state
                .prefetch_result
                .as_ref()
                .is_some_and(|(id, t, _)| *id == scene_id && *t == time)
            {
                state.prefetch_result.take().map(|(_, _, r)| r)
            } else {
                None
            }
        }

        /// Enqueue a background prefetch for `(scene, next_time)` if the prep worker is idle.
        /// Returns `true` when `next_time` is now queued or already ready.
        pub(super) fn schedule_prefetch(
            &self,
            scene: &Arc<Scene>,
            next_time: ebi_core::Fraction,
        ) -> bool {
            let scene_id = Arc::as_ptr(scene) as usize;
            let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
            if state.pending.is_some() || state.in_flight.is_some() {
                return false;
            }
            if state
                .prefetch_result
                .as_ref()
                .is_some_and(|(id, t, _)| *id == scene_id && *t == next_time)
            {
                return true;
            }
            if state.prefetch_in_flight.is_some() {
                return false;
            }
            state.prefetch_pending = Some(PrefetchJob {
                scene: scene.clone(),
                time: next_time,
            });
            self.shared.wake.notify_one();
            true
        }
    }

    impl Drop for ScenePrep {
        fn drop(&mut self) {
            let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
            state.stopped = true;
            state.pending = None;
            state.prefetch_pending = None;
            state.waker = None;
            self.shared.wake.notify_one();
            self.shared.prefetch_done.notify_all();
        }
    }

    pub(super) fn element_has_video(element: &ebi_core::Element) -> bool {
        matches!(
            element.geometry.as_ref(),
            ebi_core::Geometry::Media { asset, .. } if asset.kind == ebi_core::media::Kind::Video
        ) || element
            .geometry
            .children()
            .is_some_and(|children| children.iter().any(element_has_video))
    }

    pub(super) fn animation_has_video(animation: &ebi_core::Animation) -> bool {
        animation
            .layers
            .iter()
            .any(|l| element_has_video(&l.element))
            || animation.list_views.elements().any(element_has_video)
    }

    fn prepare_scene_job(renderer: &mut Renderer, job: &PrepJob) -> Result<PreparedScene, String> {
        let animation = job
            .prepared
            .animation_for_viewport(job.key.canvas.width, job.key.canvas.height)
            .map_err(|e| e.to_string())?;
        renderer.clear_cache();
        let scene = Arc::new(renderer.prepare(animation)?);
        let has_video = animation_has_video(scene.animation());
        // Warm up global font/code/media caches off the compositor thread without
        // letting a timestamp-specific error poison scene preparation for other times.
        let initial_frame = (!has_video)
            .then(|| {
                let mut options = Options::for_animation(scene.animation());
                options.encode_png = false;
                renderer
                    .record_gpu(&scene, job.warm_time, &options)
                    .ok()
                    .map(|recording| (job.warm_time, recording))
            })
            .flatten();
        Ok(PreparedScene {
            key: job.key.clone(),
            scene,
            has_video,
            initial_frame,
        })
    }

    fn run_scene_prep(shared: Arc<PrepShared>) {
        let mut renderer = Renderer::default();
        loop {
            enum Work {
                Prep(PrepJob),
                Prefetch(PrefetchJob),
            }
            let work = {
                let mut state = shared.state.lock().expect("Ebi scene prep poisoned");
                while state.pending.is_none() && state.prefetch_pending.is_none() && !state.stopped
                {
                    state = shared.wake.wait(state).expect("Ebi scene prep poisoned");
                }
                if state.stopped {
                    return;
                }
                if let Some(job) = state.pending.take() {
                    state.in_flight = Some(job.key.clone());
                    Work::Prep(job)
                } else {
                    let job = state.prefetch_pending.take().expect("pending Ebi prefetch");
                    state.prefetch_in_flight = Some((Arc::as_ptr(&job.scene) as usize, job.time));
                    Work::Prefetch(job)
                }
            };
            match work {
                Work::Prep(job) => {
                    let outcome = prepare_scene_job(&mut renderer, &job);
                    let wake = {
                        let mut state = shared.state.lock().expect("Ebi scene prep poisoned");
                        state.in_flight = None;
                        if state.stopped {
                            return;
                        }
                        if state.pending.is_none() {
                            state.result = Some((job.key, outcome));
                            shared.has_result.store(true, Ordering::Release);
                            state.waker.clone()
                        } else {
                            None
                        }
                    };
                    if let Some(wake) = wake {
                        wake();
                    }
                }
                Work::Prefetch(job) => {
                    let scene_id = Arc::as_ptr(&job.scene) as usize;
                    let mut options = Options::for_animation(job.scene.animation());
                    options.encode_png = false;
                    let outcome = renderer.record_gpu_video(
                        &job.scene,
                        job.time,
                        &options,
                        VideoMode::Playback,
                    );
                    let mut state = shared.state.lock().expect("Ebi scene prep poisoned");
                    state.prefetch_in_flight = None;
                    if !state.stopped && state.pending.is_none() {
                        state.prefetch_result = Some((scene_id, job.time, outcome));
                    }
                    shared.prefetch_done.notify_all();
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) use prep::ScenePrep;
#[cfg(not(target_arch = "wasm32"))]
use prep::{PrepJob, PrepKey, PreparedScene};

impl Source {
    pub(super) fn scene_matches(&self, fingerprint: &str, canvas: CanvasSize) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|(current, size, _, _)| *size == canvas && current == fingerprint)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn install_prepared_scene(&mut self, ready: PreparedScene) {
        self.renderer.clear_cache();
        self.scene_error = None;
        self.scene = Some((
            ready.key.fingerprint,
            ready.key.canvas,
            ready.scene,
            ready.has_video,
        ));
        self.initial_frame = ready.initial_frame;
        self.last_playback_time = None;
        self.prefetch_expected = false;
        self.prefetch_misses = 0;
    }

    fn record_prepared_scene(
        &mut self,
        time: ebi_core::Fraction,
        next_time: Option<ebi_core::Fraction>,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        #[cfg(target_arch = "wasm32")]
        let _ = next_time;
        #[cfg(not(target_arch = "wasm32"))]
        if mode != VideoMode::Playback {
            self.last_playback_time = None;
            self.prefetch_expected = false;
            self.prefetch_misses = 0;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let predicted_next = if mode == VideoMode::Playback {
            let predicted = match (self.last_playback_time, next_time) {
                (Some(prev), Some(step_next)) if time > prev => {
                    let observed = time - prev;
                    let base = step_next - time;
                    let max_step = base + base + base + base;
                    (base > ebi_core::Fraction::from(0) && observed <= max_step)
                        .then_some(time + observed)
                }
                (Some(_), _) => None,
                (None, nt) => nt,
            };
            self.last_playback_time = Some(time);
            predicted
        } else {
            None
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((cached_time, recording)) = self.initial_frame.take()
            && mode != VideoMode::Export
            && cached_time == time
        {
            if mode == VideoMode::Playback
                && let Some((_, _, scene, false)) = &self.scene
                && let Some(nt) = predicted_next
            {
                self.prefetch_misses = 0;
                if self.scene_prep.is_none() {
                    self.scene_prep = Some(ScenePrep::new(self.waker.clone())?);
                }
                self.prefetch_expected = self
                    .scene_prep
                    .as_ref()
                    .is_some_and(|prep| prep.schedule_prefetch(scene, nt));
            }
            return Ok(recording);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if mode == VideoMode::Playback
            && let Some((_, _, scene, false)) = &self.scene
        {
            let scene = scene.clone();
            if self.scene_prep.is_none() {
                self.scene_prep = Some(ScenePrep::new(self.waker.clone())?);
            }
            let hit = self
                .scene_prep
                .as_ref()
                .and_then(|prep| prep.take_prefetch(&scene, time));
            if let Some(prefetched) = hit {
                self.prefetch_misses = 0;
                self.prefetch_expected = predicted_next.is_some_and(|nt| {
                    self.scene_prep
                        .as_ref()
                        .is_some_and(|prep| prep.schedule_prefetch(&scene, nt))
                });
                return prefetched;
            }
            if self.prefetch_expected {
                self.prefetch_misses = self.prefetch_misses.saturating_add(1);
                self.prefetch_expected = false;
            }
            if self.prefetch_misses >= 2 {
                // After 2 consecutive misses, skip one frame of prefetching and reset
                // once a clean forward stride is observed so playback can recover cleanly.
                if predicted_next.is_some() {
                    self.prefetch_misses = 0;
                }
            } else if let Some(nt) = predicted_next {
                self.prefetch_expected = self
                    .scene_prep
                    .as_ref()
                    .is_some_and(|prep| prep.schedule_prefetch(&scene, nt));
            }
        }
        let scene = &self.scene.as_ref().expect("prepared Ebi scene").2;
        let mut options = Options::for_animation(scene.animation());
        options.encode_png = false;
        self.renderer.record_gpu_video(scene, time, &options, mode)
    }

    pub(super) fn record_frame(
        &mut self,
        prepared: &Prepared,
        time: ebi_core::Fraction,
        next_time: Option<ebi_core::Fraction>,
        canvas: CanvasSize,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        if !self.scene_matches(&prepared.fingerprint, canvas) {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let key = PrepKey {
                    fingerprint: prepared.fingerprint.clone(),
                    canvas,
                };
                if let Some((result_key, ready)) =
                    self.scene_prep.as_ref().and_then(ScenePrep::take_result)
                    && result_key == key
                {
                    self.install_prepared_scene(ready?);
                    return self.record_prepared_scene(time, next_time, mode);
                }
                self.scene_error = None;
                self.initial_frame = None;
            }
            let scene = Arc::new(
                self.renderer.prepare(
                    prepared
                        .animation_for_viewport(canvas.width, canvas.height)
                        .map_err(|e| e.to_string())?,
                )?,
            );
            #[cfg(not(target_arch = "wasm32"))]
            let has_video = prep::animation_has_video(scene.animation());
            #[cfg(target_arch = "wasm32")]
            let has_video = false;
            self.scene = Some((prepared.fingerprint.clone(), canvas, scene, has_video));
        }
        self.record_prepared_scene(time, next_time, mode)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn ensure_scene_async(
        &mut self,
        prepared: &Arc<Prepared>,
        time: ebi_core::Fraction,
        canvas: CanvasSize,
    ) -> Result<bool, String> {
        if self.scene_matches(&prepared.fingerprint, canvas) {
            if let Some(prep) = &self.scene_prep {
                let _ = prep.take_result();
            }
            return Ok(true);
        }
        if let Some((fingerprint, size, error)) = &self.scene_error
            && *size == canvas
            && fingerprint == &prepared.fingerprint
        {
            return Err(error.clone());
        }
        self.scene_error = None;
        if self.scene_prep.is_none() {
            self.scene_prep = Some(ScenePrep::new(self.waker.clone())?);
        }
        let Some(outcome) = self
            .scene_prep
            .as_ref()
            .expect("Ebi scene prep")
            .poll_or_request(PrepJob {
                key: PrepKey {
                    fingerprint: prepared.fingerprint.clone(),
                    canvas,
                },
                prepared: prepared.clone(),
                warm_time: time,
            })
        else {
            return Ok(false);
        };
        match outcome {
            Ok(ready) => {
                self.install_prepared_scene(ready);
                Ok(true)
            }
            Err(error) => {
                self.scene_error = Some((prepared.fingerprint.clone(), canvas, error.clone()));
                Err(error)
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn record_frame_async(
        &mut self,
        prepared: &Arc<Prepared>,
        time: ebi_core::Fraction,
        next_time: Option<ebi_core::Fraction>,
        canvas: CanvasSize,
        mode: VideoMode,
    ) -> Result<Option<Arc<Recording>>, String> {
        if !self.ensure_scene_async(prepared, time, canvas)? {
            return Ok(None);
        }
        self.record_prepared_scene(time, next_time, mode).map(Some)
    }
}

/// Preview and inspection must use exactly the same source clock.
pub(super) fn sample_time(
    item: &VideoItem,
    position: Time,
    prepared: &ebi_runtime::ebi_lang::Prepared,
) -> Option<ebi_core::Fraction> {
    let extent = prepared.source_extent().map(|seconds| Time { seconds });
    generated_source_time_with_extent(item, position, extent).map(|time| time.seconds)
}

pub(super) fn publish(
    clip: &shrimply_project_document::source_events::ClipContext,
    prepared: &Prepared,
) {
    use shrimply_project_document::source_events::{Events, publish_clip};
    publish_clip(
        clip,
        Events {
            duration: Time {
                seconds: prepared.animation.duration,
            },
            natural_duration: prepared.natural_duration().map(|seconds| Time { seconds }),
            index: prepared.time_map.event_index(),
        },
    );
}
