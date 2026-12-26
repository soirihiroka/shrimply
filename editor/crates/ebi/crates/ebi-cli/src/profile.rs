//! Measure the same requested-frame path used by preview, without raster readback.
use crate::{Args, elapsed_micros, prepare_scene};
use ebi_lang::Prepared;
use ebi_render::Renderer;
use serde_json::{Value, json};
use std::time::Instant;

pub(crate) const MAX_SAMPLES: u32 = 10_000;

pub(crate) fn run(prepared: &Prepared, args: &Args) -> Result<Value, String> {
    let mut renderer = Renderer::default();
    let started = Instant::now();
    let (scene, options) = prepare_scene(prepared, &mut renderer)?;
    let scene_micros = elapsed_micros(started);
    let frames = ebi_core::math::frame_count(scene.animation().duration, scene.animation().rate)?;
    let samples = u64::from(args.samples.unwrap_or(30)).min(frames.max(1));
    let times = (0..samples)
        .map(|i| {
            let frame = if samples == 1 {
                0
            } else {
                i.checked_mul(frames - 1)
                    .ok_or("profile frame index overflow")?
                    / (samples - 1)
            };
            scene.animation().frame_time(frame)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut passes = Vec::new();
    for name in ["cold", "warm"] {
        let b = (
            renderer.states_computed,
            renderer.state_cache_hits,
            renderer.cache_hits,
            renderer.geometry_cache_hits,
            renderer.geometries_prepared,
            renderer.geometry_key_hits,
        );
        let started = Instant::now();
        let mut latencies = Vec::with_capacity(times.len());
        for &time in &times {
            let frame_started = Instant::now();
            renderer.record(&scene, time, &options)?;
            latencies.push(elapsed_micros(frame_started));
        }
        let elapsed = elapsed_micros(started);
        latencies.sort_unstable();
        passes.push(json!({
            "memory": renderer.memory_usage(None),
            "name": name, "samples": samples, "elapsed_micros": elapsed,
            "median_micros": latencies[latencies.len() / 2],
            "p95_micros": latencies[(latencies.len() - 1) * 95 / 100],
            "max_micros": latencies.last(),
            "states_computed": renderer.states_computed - b.0,
            "state_cache_hits": renderer.state_cache_hits - b.1,
            "recording_cache_hits": renderer.cache_hits - b.2,
            "geometry_cache_hits": renderer.geometry_cache_hits - b.3,
            "geometries_prepared": renderer.geometries_prepared - b.4,
            "geometry_key_hits": renderer.geometry_key_hits - b.5,
        }));
    }
    Ok(json!({
        "evaluation": "demand", "scene_prepare_micros": scene_micros, "frame_count": frames,
        "width": options.width, "height": options.height, "passes": passes,
        "note": "Debug/release build and cache budgets affect measurements. No rasterization, PNG encoding, or GPU readback is included."
    }))
}
