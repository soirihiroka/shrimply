use super::*;

#[cfg(not(target_arch = "wasm32"))]
use shrimply_resource_pipeline::process::ProcessTask;

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct ScenePrep {
    pub(super) fingerprint: String,
    pub(super) canvas: CanvasSize,
    pub(super) task: ProcessTask<PreparedScene>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct PreparedScene {
    scene: Scene,
    warm: Option<(Prewarmed, Box<Renderer>)>,
}

pub(super) fn prepare_scene(prepared: &Prepared, canvas: CanvasSize) -> Result<Scene, String> {
    Scene::new(
        prepared
            .animation_for_viewport(canvas.width, canvas.height)
            .map_err(|e| e.to_string())?,
    )
}

#[cfg(not(target_arch = "wasm32"))]
impl Source {
    pub(super) fn scene_matches(&self, fingerprint: &str, canvas: CanvasSize) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|(current, size, _)| *size == canvas && current == fingerprint)
    }

    pub(super) fn poll_scene(
        &mut self,
        prepared: &Arc<Prepared>,
        canvas: CanvasSize,
        prewarm: Option<(Time, ebi_core::Fraction)>,
    ) -> Result<bool, String> {
        if self.scene_matches(&prepared.fingerprint, canvas) {
            self.scene_prep = None;
            return Ok(true);
        }
        if let Some((fingerprint, size, error)) = &self.scene_error
            && *size == canvas
            && fingerprint == &prepared.fingerprint
        {
            return Err(error.clone());
        }
        if self
            .scene_prep
            .as_ref()
            .is_none_or(|prep| prep.fingerprint != prepared.fingerprint || prep.canvas != canvas)
        {
            let prepared = prepared.clone();
            self.scene_error = None;
            self.scene_prep = Some(ScenePrep {
                fingerprint: prepared.fingerprint.clone(),
                canvas,
                task: shrimply_dependency_queue::enqueue_setup("Prepare Ebi scene", move |ctx| {
                    let scene = prepare_scene(&prepared, canvas)?;
                    // Move the whole path and recording cache with the scene. Embedded
                    // video still needs the live decoder backend and its wake callback.
                    let warm = prewarm
                        .filter(|_| !ctx.is_cancelled() && !scene.has_video())
                        .map(|(position, time)| {
                            let mut renderer = Box::<Renderer>::default();
                            let outcome = match record(
                                &mut renderer,
                                &scene,
                                time,
                                VideoMode::Playback,
                                &prepared,
                                &Default::default(),
                            ) {
                                Ok(_) => WarmOutcome::Recorded,
                                Err(error) => {
                                    tracing::debug!(%error, "Could not prewarm Ebi clip");
                                    WarmOutcome::Failed
                                }
                            };
                            (
                                Prewarmed {
                                    fingerprint: prepared.fingerprint.clone(),
                                    canvas,
                                    position,
                                    outcome,
                                },
                                renderer,
                            )
                        });
                    Ok(PreparedScene { scene, warm })
                }),
            });
        }
        let prep = self.scene_prep.as_mut().expect("preparing Ebi scene");
        let std::task::Poll::Ready(result) = prep.task.poll_with_wake(self.waker.as_ref()) else {
            return Ok(false);
        };
        let prep = self.scene_prep.take().expect("finished Ebi scene");
        match result {
            Ok(PreparedScene { scene, warm }) => {
                self.scene = Some((prep.fingerprint, canvas, scene));
                self.prewarmed = if let Some((attempt, renderer)) = warm {
                    self.renderer = *renderer;
                    self.renderer.set_video_waker(self.waker.clone());
                    if let Some(backend) = &self.video_backend {
                        self.renderer.set_video_backend(backend.clone());
                    }
                    Some(attempt)
                } else {
                    self.renderer.clear_scene_cache();
                    None
                };
                Ok(true)
            }
            Err(error) => {
                self.scene_error = Some((prep.fingerprint, canvas, error.clone()));
                self.prewarmed = None;
                Err(error)
            }
        }
    }

    pub(super) fn record_frame(
        &mut self,
        prepared: &Prepared,
        time: ebi_core::Fraction,
        mode: VideoMode,
        inputs: &shrimply_project_evaluation::signals::Values,
    ) -> Result<Arc<Recording>, String> {
        let scene = &self.scene.as_ref().expect("prepared Ebi scene").2;
        record(&mut self.renderer, scene, time, mode, prepared, inputs)
    }
}

pub(super) fn record(
    renderer: &mut Renderer,
    scene: &Scene,
    time: ebi_core::Fraction,
    mode: VideoMode,
    prepared: &Prepared,
    inputs: &shrimply_project_evaluation::signals::Values,
) -> Result<Arc<Recording>, String> {
    let connected;
    let scene = if inputs.is_empty() {
        scene
    } else {
        connected = scene.with_inputs(&prepared.signal_cells(inputs)?)?;
        &connected
    };
    let mut options = Options::for_animation(scene.animation());
    options.encode_png = false;
    renderer.record_gpu_video(scene, time, &options, mode)
}

pub(super) use shrimply_project_evaluation::signals::sample_time;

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
