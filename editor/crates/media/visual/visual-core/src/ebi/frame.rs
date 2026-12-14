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
        pub(super) scene: Scene,
        pub(super) initial_frame: Option<(ebi_core::Fraction, Arc<Recording>)>,
    }

    struct PrepState {
        pending: Option<PrepJob>,
        in_flight: Option<PrepKey>,
        result: Option<(PrepKey, Result<PreparedScene, String>)>,
        waker: Option<crate::generated::SourceWake>,
        stopped: bool,
    }

    struct PrepShared {
        state: Mutex<PrepState>,
        wake: Condvar,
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
                    waker,
                    stopped: false,
                }),
                wake: Condvar::new(),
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
                self.shared.wake.notify_one();
            }
            None
        }
    }

    impl Drop for ScenePrep {
        fn drop(&mut self) {
            let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
            state.stopped = true;
            state.pending = None;
            state.waker = None;
            self.shared.wake.notify_one();
        }
    }

    fn element_has_video(element: &ebi_core::Element) -> bool {
        matches!(
            element.geometry.as_ref(),
            ebi_core::Geometry::Media { asset, .. } if asset.kind == ebi_core::media::Kind::Video
        ) || element
            .geometry
            .children()
            .is_some_and(|children| children.iter().any(element_has_video))
    }

    fn animation_has_video(animation: &ebi_core::Animation) -> bool {
        animation
            .layers
            .iter()
            .any(|l| element_has_video(&l.element))
            || animation.list_views.elements().any(element_has_video)
    }

    fn prepare_scene_job(job: &PrepJob) -> Result<PreparedScene, String> {
        let animation = job
            .prepared
            .animation_for_viewport(job.key.canvas.width, job.key.canvas.height)
            .map_err(|e| e.to_string())?;
        let mut renderer = Renderer::default();
        let scene = renderer.prepare(animation)?;
        // Warm up global font/code/media caches off the compositor thread without
        // letting a timestamp-specific error poison scene preparation for other times.
        let initial_frame = (!animation_has_video(scene.animation()))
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
            initial_frame,
        })
    }

    fn run_scene_prep(shared: Arc<PrepShared>) {
        loop {
            let job = {
                let mut state = shared.state.lock().expect("Ebi scene prep poisoned");
                while state.pending.is_none() && !state.stopped {
                    state = shared.wake.wait(state).expect("Ebi scene prep poisoned");
                }
                if state.stopped {
                    return;
                }
                let job = state.pending.take().expect("pending Ebi scene prep");
                state.in_flight = Some(job.key.clone());
                job
            };
            let outcome = prepare_scene_job(&job);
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
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) use prep::ScenePrep;
#[cfg(not(target_arch = "wasm32"))]
use prep::{PrepJob, PrepKey, PreparedScene};

impl Source {
    fn scene_matches(&self, fingerprint: &str, canvas: CanvasSize) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|(current, size, _)| *size == canvas && current == fingerprint)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn install_prepared_scene(&mut self, ready: PreparedScene) {
        self.renderer.clear_cache();
        self.scene_error = None;
        self.scene = Some((ready.key.fingerprint, ready.key.canvas, ready.scene));
        self.initial_frame = ready.initial_frame;
    }

    fn record_prepared_scene(
        &mut self,
        time: ebi_core::Fraction,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((cached_time, recording)) = self.initial_frame.take()
            && mode != VideoMode::Export
            && cached_time == time
        {
            return Ok(recording);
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
                    return self.record_prepared_scene(time, mode);
                }
                self.scene_error = None;
                self.initial_frame = None;
            }
            self.scene = Some((
                prepared.fingerprint.clone(),
                canvas,
                self.renderer.prepare(
                    prepared
                        .animation_for_viewport(canvas.width, canvas.height)
                        .map_err(|e| e.to_string())?,
                )?,
            ));
        }
        self.record_prepared_scene(time, mode)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn record_frame_async(
        &mut self,
        prepared: &Arc<Prepared>,
        time: ebi_core::Fraction,
        canvas: CanvasSize,
        mode: VideoMode,
    ) -> Result<Option<Arc<Recording>>, String> {
        if self.scene_matches(&prepared.fingerprint, canvas) {
            if let Some(prep) = &self.scene_prep {
                let _ = prep.take_result();
            }
            return self.record_prepared_scene(time, mode).map(Some);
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
        let outcome = self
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
            });
        let Some(outcome) = outcome else {
            return Ok(None);
        };
        match outcome {
            Ok(ready) => {
                self.install_prepared_scene(ready);
                self.record_prepared_scene(time, mode).map(Some)
            }
            Err(error) => {
                self.scene_error = Some((prepared.fingerprint.clone(), canvas, error.clone()));
                Err(error)
            }
        }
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
