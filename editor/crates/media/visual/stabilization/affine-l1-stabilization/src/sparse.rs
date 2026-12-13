//! Shared source-faithful sparse tracking, with pure-wgpu WGSL dispatch.
use ika_video_render::Renderer as Device;
use shrimply_vision::{FlowOptions, GrayImage, Track, gpu::TrackingJob};

/// Reuses the compute context across all pairs in an analysis chunk.
pub struct Tracker {
    device: Option<Device>,
    calibrated: bool,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            device: match Device::new() {
                Ok(device) => Some(device),
                Err(error) => {
                    tracing::info!(%error, "GPU sparse tracking unavailable; using scalar reference");
                    None
                }
            },
            calibrated: false,
        }
    }
}

impl Tracker {
    pub fn track(
        &mut self,
        previous: &GrayImage,
        current: &GrayImage,
        points: &[[f32; 2]],
        options: FlowOptions,
    ) -> Result<Vec<Track>, String> {
        if points.is_empty() || options.window > shrimply_vision::gpu::MAX_WINDOW {
            return shrimply_vision::track(previous, current, points, options);
        }
        if let Some(device) = self.device.as_mut() {
            let packing_started = std::time::Instant::now();
            let job = TrackingJob::new(previous, current, points, options)?;
            let packing_time = packing_started.elapsed();
            let calibrate = !self.calibrated;
            self.calibrated = true;
            let mut execute = || dispatch(device, &job).and_then(|output| job.finish(&output));
            let result: Result<_, String> = (|| {
                let cpu = if calibrate {
                    execute()?;
                    shrimply_vision::track(previous, current, points, options)?;
                    let started = std::time::Instant::now();
                    let tracks = shrimply_vision::track(previous, current, points, options)?;
                    Some((tracks, started.elapsed()))
                } else {
                    None
                };
                let started = std::time::Instant::now();
                let tracks = execute()?;
                let gpu_time = started.elapsed() + packing_time;
                if let Some((cpu_tracks, cpu_time)) = cpu {
                    let keep_gpu = gpu_time < cpu_time;
                    tracing::debug!(
                        ?cpu_time,
                        ?gpu_time,
                        keep_gpu,
                        "Selected sparse tracking backend for analysis chunk"
                    );
                    if !keep_gpu {
                        return Ok((cpu_tracks, false));
                    }
                }
                Ok((tracks, true))
            })();
            match result {
                Ok((tracks, keep_gpu)) => {
                    if !keep_gpu {
                        self.device = None;
                    }
                    return Ok(tracks);
                }
                Err(error) => {
                    tracing::warn!(%error, "GPU sparse tracking failed; using scalar reference");
                    self.device = None;
                }
            }
        }
        shrimply_vision::track(previous, current, points, options)
    }
}

fn dispatch(device: &mut Device, job: &TrackingJob) -> Result<Vec<u8>, String> {
    let previous = device.upload(&job.previous)?;
    let current = device.upload(&job.current)?;
    let derivatives = device.allocate(job.derivative_bytes)?;
    let levels = device.upload(&job.levels)?;
    let points = device.upload(&job.points)?;
    let output = device.allocate(job.output_bytes())?;
    let mut stages = Vec::with_capacity(job.preparation.len() + 1);
    for step in &job.preparation {
        use shrimply_vision::gpu::PreparationStep;
        let (name, image, level, threads) = match *step {
            PreparationStep::Pyramid {
                previous: early,
                level,
                threads,
            } => (
                "vision_pyr_down",
                if early { &previous } else { &current },
                level,
                threads,
            ),
            PreparationStep::Derivatives { level, threads } => {
                ("vision_scharr", &previous, level, threads)
            }
        };
        let mut arguments = device.arguments(name)?;
        arguments
            .set_buffer("image", image)?
            .set_buffer("levels", &levels)?
            .set_val("level", level)?;
        if matches!(step, PreparationStep::Derivatives { .. }) {
            arguments.set_buffer("derivatives", &derivatives)?;
        }
        stages.push((arguments, [threads, 1, 1]));
    }
    let mut arguments = device.arguments("vision_sparse_lk")?;
    for (name, buffer) in [
        ("previous", &previous),
        ("current", &current),
        ("derivatives", &derivatives),
        ("levels", &levels),
        ("points", &points),
        ("output", &output),
    ] {
        arguments.set_buffer(name, buffer)?;
    }
    arguments
        .set_val("count", job.count)?
        .set_val("level_count", job.level_count)?
        .set_val("window", job.window)?
        .set_val("iterations", job.iterations)?
        .set_val("epsilon_squared", job.epsilon_squared)?
        .set_val("minimum_eigenvalue", job.minimum_eigenvalue)?;
    stages.push((arguments, job.dispatch_extent()));
    device
        .dispatch_batch_extents(stages.iter().map(|(a, e)| (a, *e)))?
        .wait()?;
    device.readback(&output)
}
