use super::*;
use std::sync::{Condvar, Mutex};

#[derive(Clone, Eq, PartialEq)]
struct PrepKey {
    fingerprint: String,
    canvas: CanvasSize,
}

struct PrepJob {
    key: PrepKey,
    prepared: Arc<Prepared>,
    warm_time: ebi_core::Fraction,
    video_mode: VideoMode,
}

struct PreparedScene {
    key: PrepKey,
    scene: Scene,
    initial_frame: Option<(ebi_core::Fraction, Arc<Recording>)>,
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

pub(super) struct ScenePrep {
    shared: Arc<PrepShared>,
}

impl ScenePrep {
    fn new(waker: Option<crate::generated::SourceWake>) -> Result<Self, String> {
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
            .map_err(|error| format!("Could not start Ebi scene preparation worker: {error}"))?;
        Ok(Self { shared })
    }

    pub(super) fn set_waker(&self, waker: Option<crate::generated::SourceWake>) {
        self.shared
            .state
            .lock()
            .expect("Ebi scene prep poisoned")
            .waker = waker;
    }

    pub(super) fn has_result(&self) -> bool {
        self.shared.has_result.load(Ordering::Acquire)
    }

    fn request(&self, job: PrepJob) {
        let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
        if state.in_flight.as_ref() == Some(&job.key)
            || state.pending.as_ref().is_some_and(|p| p.key == job.key)
        {
            return;
        }
        state.pending = Some(job);
        self.shared.wake.notify_one();
    }

    fn take_result_if(
        &self,
        matches: impl FnOnce(&PrepKey) -> bool,
    ) -> Option<(PrepKey, Result<PreparedScene, String>)> {
        if !self.has_result() {
            return None;
        }
        let mut state = self.shared.state.lock().expect("Ebi scene prep poisoned");
        if state.result.as_ref().is_some_and(|(key, _)| matches(key)) {
            self.shared.has_result.store(false, Ordering::Release);
            state.result.take()
        } else {
            None
        }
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
    animation.layers.iter().any(|l| element_has_video(&l.element))
        || animation.list_views.elements().any(element_has_video)
}

fn prepare_scene_job(job: &PrepJob) -> Result<PreparedScene, String> {
    let animation = job
        .prepared
        .animation_for_viewport(job.key.canvas.width, job.key.canvas.height)
        .map_err(|e| e.to_string())?;
    let mut renderer = Renderer::default();
    let scene = renderer.prepare(animation)?;
    let initial_frame = if !animation_has_video(scene.animation()) {
        let mut options = Options::for_animation(scene.animation());
        options.encode_png = false;
        let recording =
            renderer.record_gpu_video(&scene, job.warm_time, &options, job.video_mode)?;
        Some((job.warm_time, recording))
    } else {
        None
    };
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
            let superseded = state
                .pending
                .as_ref()
                .is_some_and(|next| next.key != job.key);
            if !superseded {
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

impl Source {
    fn scene_matches(&self, fingerprint: &str, canvas: CanvasSize) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|(current, size, _)| *size == canvas && current == fingerprint)
    }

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
            let key = PrepKey {
                fingerprint: prepared.fingerprint.clone(),
                canvas,
            };
            if let Some((_, ready)) = self
                .scene_prep
                .as_ref()
                .and_then(|prep| prep.take_result_if(|k| *k == key))
            {
                self.install_prepared_scene(ready?);
            } else {
                self.scene_error = None;
                self.initial_frame = None;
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
        }
        self.record_prepared_scene(time, mode)
    }

    pub(super) fn record_frame_async(
        &mut self,
        prepared: &Arc<Prepared>,
        time: ebi_core::Fraction,
        canvas: CanvasSize,
        mode: VideoMode,
    ) -> Result<Option<Arc<Recording>>, String> {
        if let Some((result_key, outcome)) = self
            .scene_prep
            .as_ref()
            .and_then(|prep| prep.take_result_if(|_| true))
            && result_key.canvas == canvas
            && result_key.fingerprint == prepared.fingerprint
        {
            match outcome {
                Ok(ready) => self.install_prepared_scene(ready),
                Err(error) => {
                    self.scene_error =
                        Some((result_key.fingerprint, result_key.canvas, error.clone()));
                    return Err(error);
                }
            }
        }
        if self.scene_matches(&prepared.fingerprint, canvas) {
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
        self.scene_prep
            .as_ref()
            .expect("Ebi scene prep")
            .request(PrepJob {
                key: PrepKey {
                    fingerprint: prepared.fingerprint.clone(),
                    canvas,
                },
                prepared: prepared.clone(),
                warm_time: time,
                video_mode: mode,
            });
        Ok(None)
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
