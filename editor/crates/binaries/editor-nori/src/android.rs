#![cfg(target_os = "android")]
#![recursion_limit = "256"]

mod app;
mod cross_ui;
mod editor;
mod framegraph;
mod gpu;
mod inspect;
mod view;
mod window;

static EVENTS: std::sync::OnceLock<winit::event_loop::EventLoopProxy<app::Event>> =
    std::sync::OnceLock::new();

fn send(event: app::Event) {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(event);
    }
}

pub fn request_back() {
    send(app::Event::Back);
}

pub fn back_progress(progress: f32, swipe_edge: i32, touch_y: f32) {
    send(app::Event::BackProgress(
        progress.clamp(0.0, 1.0),
        swipe_edge as u8,
        touch_y,
    ));
}

pub fn back_cancel() {
    send(app::Event::BackCancel);
}

pub fn set_window_insets(safe: [f32; 4], caption: [f32; 3]) {
    send(app::Event::WindowInsets(safe, caption));
}

pub fn theme_changed() {
    send(app::Event::WindowPreferences);
}

fn run_android_benchmark(spec: &str) {
    let log = |msg: &str| {
        let _ = nori_sys::android::call("benchLog", msg);
    };
    let out_dir = nori_sys::android::call("benchDir", "")
        .ok()
        .flatten()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/sdcard/Android/data/dev.shrimply.app/files"));
    let result_path = out_dir.join("bench_result.json");
    let _ = std::fs::remove_file(&result_path);
    log(&format!("START spec={spec} out={}", result_path.display()));
    let outcome: Result<serde_json::Value, String> = (|| {
        let (frames_str, project_str) = spec
            .split_once(':')
            .ok_or_else(|| format!("expected <frames>:<project>, got {spec}"))?;
        let requested = if frames_str.is_empty() {
            None
        } else {
            Some(
                frames_str
                    .parse::<u64>()
                    .map_err(|e| format!("bad frames {frames_str}: {e}"))?,
            )
        };
        if let Ok(cache_dir) = shrimply_path_core::cache_directory() {
            ika::gpu::wgpu_util::set_default_pipeline_cache_dir(cache_dir.join("wgpu-pipelines"));
        }
        let staged_token = out_dir.join("bench_server_token");
        if let Ok(token_bytes) = std::fs::read(&staged_token) {
            let cfg = shrimply_path_core::config_directory();
            let dir = cfg.join("project-server-sessions");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                dir.join("9e9f01a1a4d7e17c80681a913d16d634ba8f699394ee572faef0feacbcf03ff9"),
                token_bytes,
            );
        }
        ffmpeg_next::init().map_err(|e| format!("ffmpeg init: {e}"))?;
        let project = shrimply_editing_runtime::attached::load_saved_snapshot(
            std::path::Path::new(project_str),
        )?;
        let frames = shrimply_preview_render_core::benchmark::frame_count(&project, requested)?;
        log(&format!("LOADED project frames={frames}"));
        let report =
            shrimply_preview_render_core::benchmark::run(project, frames, |project, observer| {
                shrimply_preview_render_vulkan::worker::spawn_worker(
                    project,
                    Default::default(),
                    Some(observer),
                    None,
                )
            })?;
        Ok(serde_json::json!({"success": true, "passes": report.passes}))
    })();
    match outcome {
        Ok(val) => {
            let text = serde_json::to_string_pretty(&val).unwrap_or_default();
            let _ = std::fs::write(&result_path, &text);
            log(&format!("DONE ok bytes={}", text.len()));
        }
        Err(err) => {
            let text = serde_json::json!({"success": false, "error": err}).to_string();
            let _ = std::fs::write(&result_path, &text);
            log(&format!("DONE err={err}"));
        }
    }
}

#[unsafe(no_mangle)]
pub fn android_main(activity: winit::platform::android::activity::AndroidApp) {
    nori_sys::android::attach(activity.clone());
    if let Ok(Some(spec)) = nori_sys::android::call("project", "")
        && let Some(rest) = spec.strip_prefix("benchmark:")
    {
        let rest = rest.to_owned();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done_flag = done.clone();
        let worker = std::thread::spawn(move || {
            run_android_benchmark(&rest);
            done_flag.store(true, std::sync::atomic::Ordering::Release);
        });
        while !done.load(std::sync::atomic::Ordering::Acquire) {
            activity.poll_events(Some(std::time::Duration::from_millis(20)), |_| {});
        }
        let _ = worker.join();
        nori_sys::android::detach();
        return;
    }
    if let Err(error) = app::run(activity) {
        eprintln!("Shrimply Nori: {error}");
        let _ = nori_sys::android::call("error", &error);
    }
    nori_sys::android::detach();
}
