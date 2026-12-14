//! End-to-end CPU + WebGPU + Video sequential and random-seek benchmark.
use ebi_core::{Fraction, Viewport};
use ebi_lang::{Engine, FileSources, Preparation};
use ebi_render::{GpuRenderer, Options, Renderer, VideoMode, wgpu};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FPS: u64 = 60;

fn create_gpu() -> Result<(wgpu::Device, wgpu::Queue, GpuRenderer, wgpu::TextureView), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .map_err(|e| format!("adapter: {e}"))?;
    let info = adapter.get_info();
    eprintln!(
        "GPU: {} ({:?}, {:?})",
        info.name, info.device_type, info.backend
    );
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
        .map_err(|e| format!("device: {e}"))?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench target"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&Default::default());
    let gpu = GpuRenderer::new(device.clone(), queue.clone(), format);
    Ok((device, queue, gpu, view))
}

fn stats(mut values: Vec<u128>) -> (u128, u128, u128, f64) {
    values.sort_unstable();
    let total: u128 = values.iter().sum();
    let median = values[values.len() / 2];
    let p95 = values[(values.len() - 1) * 95 / 100];
    let fps = (values.len() as f64) / (total as f64 / 1_000_000.0);
    (total, median, p95, fps)
}

fn random_frames(count: usize, max_frame: u64, seed: u64) -> Vec<u64> {
    let mut state = seed;
    (0..count)
        .map(|_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) % max_frame.max(1)
        })
        .collect()
}

fn wait_gpu(device: &wgpu::Device, index: Option<wgpu::SubmissionIndex>) {
    let poll = match index {
        Some(idx) => wgpu::PollType::Wait {
            submission_index: Some(idx),
            timeout: None,
        },
        None => wgpu::PollType::wait_indefinitely(),
    };
    let _ = device.poll(poll);
}

fn wait_video_ready(renderer: &Renderer, woke: &AtomicBool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while renderer.video_pending() && !woke.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_micros(200));
    }
    woke.store(false, Ordering::Release);
}

fn bench_scene(
    path: &Path,
    device: &wgpu::Device,
    gpu: &mut GpuRenderer,
    view: &wgpu::TextureView,
    save_ref: Option<&Path>,
) -> Result<(), String> {
    let sources = FileSources::new(path.parent().unwrap_or(Path::new(".")))?;
    let entry = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("bad name")?;
    let mut engine = Engine::new(Viewport {
        width: WIDTH,
        height: HEIGHT,
        rate: Fraction::from(FPS),
        ..Viewport::default()
    });
    engine.preparation = Preparation::Demand;
    let t0 = Instant::now();
    let prepared = engine
        .prepare(entry, &sources, &BTreeMap::new())
        .map_err(|e| e.to_string())?;
    let eval_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut renderer = Renderer::default();
    let woke = Arc::new(AtomicBool::new(false));
    let w = woke.clone();
    renderer.set_video_waker(Some(Arc::new(move || w.store(true, Ordering::Release))));

    let t1 = Instant::now();
    let scene = renderer.prepare(prepared.animation)?;
    let scene_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let options = Options {
        width: WIDTH,
        height: HEIGHT,
        encode_png: false,
        ..Options::for_animation(scene.animation())
    };
    let total_frames =
        ebi_core::math::frame_count(scene.animation().duration, scene.animation().rate)?.max(1);

    let first_t = Instant::now();
    let first_rec = renderer.record_gpu_video(
        &scene,
        Fraction::new(0u64, FPS),
        &options,
        VideoMode::Export,
    )?;
    let idx = gpu.render(&first_rec, view)?;
    wait_gpu(device, idx);
    let first_ms = first_t.elapsed().as_secs_f64() * 1000.0;

    if let Some(out) = save_ref {
        let t = Fraction::new((total_frames / 4).min(total_frames - 1), FPS);
        let mut opts = options.clone();
        opts.encode_png = true;
        let frame = renderer.render(&scene, t, &opts)?;
        std::fs::write(out, &frame.png).map_err(|e| e.to_string())?;
    }

    let is_video = entry.contains("media");
    let seq_count = if is_video { 120usize } else { 60usize };
    let mut seq_cpu = Vec::with_capacity(seq_count);
    let mut seq_total = Vec::with_capacity(seq_count);
    let mode = if is_video {
        VideoMode::Export
    } else {
        VideoMode::Playback
    };
    for i in 0..seq_count {
        let frame = ((i as u64) * 2 + 1) % total_frames;
        let time = Fraction::new(frame, FPS);
        let s = Instant::now();
        let rec = renderer.record_gpu_video(&scene, time, &options, mode)?;
        let cpu_us = s.elapsed().as_micros();
        let idx = gpu.render(&rec, view)?;
        wait_gpu(device, idx);
        seq_cpu.push(cpu_us);
        seq_total.push(s.elapsed().as_micros());
    }
    let (_, seq_cpu_med, _, _) = stats(seq_cpu);
    let (seq_tot, seq_med, seq_p95, seq_fps) = stats(seq_total);

    // Random seek (uncached distinct frames)
    renderer.clear_cache();
    let seek_frames = random_frames(24, total_frames, 0x1234_5678_9abc_def0);
    let mut seek_exact = Vec::with_capacity(seek_frames.len());
    for &frame in &seek_frames {
        let time = Fraction::new(frame, FPS);
        let s = Instant::now();
        let rec = renderer.record_gpu_video(&scene, time, &options, VideoMode::Export)?;
        let idx = gpu.render(&rec, view)?;
        wait_gpu(device, idx);
        seek_exact.push(s.elapsed().as_micros());
    }
    let (_, exact_med, exact_p95, exact_fps) = stats(seek_exact);

    let scrub_summary = if is_video {
        renderer.clear_cache();
        let mut scrub_first = Vec::with_capacity(seek_frames.len());
        let mut scrub_settled = Vec::with_capacity(seek_frames.len());
        for &frame in &seek_frames {
            let time = Fraction::new(frame, FPS);
            let s = Instant::now();
            // Trigger scrub seek
            woke.store(false, Ordering::Release);
            let _ = renderer.record_gpu_video(&scene, time, &options, VideoMode::Scrub)?;
            wait_video_ready(&renderer, &woke);
            let rec = renderer.record_gpu_video(&scene, time, &options, VideoMode::Scrub)?;
            let idx = gpu.render(&rec, view)?;
            wait_gpu(device, idx);
            scrub_first.push(s.elapsed().as_micros());
            // Now measure settled exact completion
            let rec2 = renderer.record_gpu_video(&scene, time, &options, VideoMode::Export)?;
            let idx2 = gpu.render(&rec2, view)?;
            wait_gpu(device, idx2);
            scrub_settled.push(s.elapsed().as_micros());
        }
        let (_, f_med, f_p95, f_fps) = stats(scrub_first);
        let (_, s_med, s_p95, _) = stats(scrub_settled);
        format!(
            " | scrub_first_med={:.2}ms p95={:.2}ms ({:.1}fps) scrub_exact_med={:.2}ms p95={:.2}ms",
            f_med as f64 / 1000.0,
            f_p95 as f64 / 1000.0,
            f_fps,
            s_med as f64 / 1000.0,
            s_p95 as f64 / 1000.0,
        )
    } else {
        String::new()
    };

    println!(
        "{entry:24} eval={eval_ms:6.1}ms prep={scene_ms:6.1}ms first={first_ms:6.1}ms | seq({seq_count}): cpu_med={:.2}ms tot_med={:.2}ms p95={:.2}ms ({seq_fps:6.1}fps, {:.0}ms) | rand_exact(24): med={:.2}ms p95={:.2}ms ({exact_fps:6.1}fps){scrub_summary}",
        seq_cpu_med as f64 / 1000.0,
        seq_med as f64 / 1000.0,
        seq_p95 as f64 / 1000.0,
        seq_tot as f64 / 1000.0,
        exact_med as f64 / 1000.0,
        exact_p95 as f64 / 1000.0,
    );
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Err(
            "pass one or more .ebi paths (optional: --save-ref=PATH before a scene)".into(),
        );
    }
    let (device, _queue, mut gpu, view) = create_gpu()?;
    let mut save_ref: Option<String> = None;
    for arg in &args {
        if let Some(path) = arg.strip_prefix("--save-ref=") {
            save_ref = Some(path.to_owned());
            continue;
        }
        let out = save_ref.take();
        bench_scene(
            Path::new(arg),
            &device,
            &mut gpu,
            &view,
            out.as_deref().map(Path::new),
        )?;
    }
    Ok(())
}
