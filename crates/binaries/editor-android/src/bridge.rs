mod code_editor;
pub(crate) mod export;
mod recording;

use crate::runtime::{Runtime, SharedLifecycle};
use ika::gpu::{
    scene::{GpuRenderer, SurfacePresenter},
    wgpu,
};
use jni::sys::{JNIEnv, jboolean, jfloat, jfloatArray, jint, jlong, jobject};
use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{JObject, JString},
};
use ndk::native_window::NativeWindow;
use panko_core as math;
use serde_json::{Value, json};
use shrimply_player_core as player;
use shrimply_preview_render_core::capture::{PresentedFrame, RgbaFrame};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const ANDROID_LOG_INFO: i32 = 4;
use crate::input::{INPUT_STRIDE, MAX_INPUT_VALUES};
const BENCHMARK_FRAMES: usize = 1200;
const PREVIEW_ROLE: usize = 1;
// Keep only neighboring graph areas warm when lazy inspector rows leave composition.
const MAX_IDLE_GRAPH_SURFACES: usize = 2;
const FRAME_BUDGET_NS: u128 = 1_000_000_000 / 60;
const SYNC_RESIZE_TIMEOUT: Duration = Duration::from_millis(8);
static FONT_RESOURCES: std::sync::OnceLock<(Vec<std::path::PathBuf>, std::path::PathBuf)> =
    std::sync::OnceLock::new();
static APPLICATION: std::sync::OnceLock<jni::refs::Global<JObject<'static>>> =
    std::sync::OnceLock::new();

fn initialize_fonts() {
    let (directories, cache) = FONT_RESOURCES
        .get()
        .expect("Android font resources configured");
    ika_fonts::native::fontconfig::initialize(directories, cache)
        .expect("initialize shared native font resources");
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(
        priority: i32,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> i32;
}
fn log(text: String) {
    let text = std::ffi::CString::new(text).expect("Android log text");
    unsafe {
        __android_log_write(
            ANDROID_LOG_INFO,
            c"ShrimplyTimeline".as_ptr(),
            text.as_ptr(),
        );
    }
}

enum RenderCommand {
    Surface(Option<NativeWindow>, u32, u32, f32, bool, SyncSender<()>),
    Resize(u32, u32, SyncSender<()>),
    Active(bool, SyncSender<()>),
    Wake,
    Stop,
}
enum ProjectCommand {
    Request(
        Value,
        Option<std::fs::File>,
        SyncSender<Result<Value, String>>,
    ),
    Wake,
    Stop,
}
enum TimelineNotification<'a> {
    State(&'a str),
    RequestFrame,
}
struct Frame {
    size: (u32, u32),
    palette: Option<crate::runtime::palette::NativePalette>,
    content: FrameContent,
    density: f32,
    input_at: Option<Instant>,
    record_ns: u128,
}

enum FrameContent {
    Canvas(Option<ika::gpu::canvas::Canvas>),
    Preview(crate::preview::Frame),
    Scopes(crate::preview::ScopeFrame),
}
#[derive(Default)]
struct RenderSlot {
    frame: Option<Frame>,
    visible: Option<bool>,
    resize: Option<(u32, u32)>,
}

type RenderTargets = Arc<Mutex<std::collections::BTreeMap<usize, RenderTarget>>>;

struct RenderTarget {
    latest: Arc<Mutex<RenderSlot>>,
    frame_ready: Arc<Condvar>,
    send: SyncSender<RenderCommand>,
    thread: JoinHandle<()>,
    detached: Option<Instant>,
    width: u32,
    height: u32,
    density: f32,
    visible: bool,
}

struct Session {
    targets: RenderTargets,
    input: Arc<Mutex<crate::input::Queue>>,
    lifecycle: SharedLifecycle,
    active: AtomicBool,
    benchmark: bool,
    benchmark_submitted: Arc<AtomicUsize>,
    display_frame: Arc<AtomicBool>,
    project: SyncSender<ProjectCommand>,
    project_thread: Option<JoinHandle<()>>,
}

struct ProjectWorker {
    receive: mpsc::Receiver<ProjectCommand>,
    wake: SyncSender<ProjectCommand>,
    targets: RenderTargets,
    input: Arc<Mutex<crate::input::Queue>>,
    lifecycle: SharedLifecycle,
    benchmark_submitted: Arc<AtomicUsize>,
    display_frame: Arc<AtomicBool>,
}

fn publish_frame(targets: &RenderTargets, surface: usize, frame: Frame) {
    if let Some(target) = targets
        .lock()
        .expect("Android surfaces poisoned")
        .get(&surface)
        .filter(|target| target.detached.is_none())
    {
        target
            .latest
            .lock()
            .expect("Android frame slot poisoned")
            .frame = Some(frame);
        target.frame_ready.notify_all();
        let _ = target.send.try_send(RenderCommand::Wake);
    }
}

/// The canonical document, its history and scene stay on one worker. The
/// Vulkan worker receives an Ika recording or a retained video texture.
fn run_project(
    worker: ProjectWorker,
    benchmark: Option<bool>,
    notify_host: impl Fn(TimelineNotification<'_>),
    mirror_listener: crate::project::MirrorListener,
) {
    initialize_fonts();
    let ProjectWorker {
        receive,
        wake,
        targets,
        input,
        lifecycle,
        benchmark_submitted,
        display_frame,
    } = worker;
    let stress = benchmark.unwrap_or(false);
    let benchmark = benchmark.is_some();
    let project_wake = wake.clone();
    let mut runtime = Runtime::with_lifecycle(
        move || {
            let _ = wake.try_send(ProjectCommand::Wake);
        },
        lifecycle,
        Some(mirror_listener),
    )
    .expect("initialize Android project services");
    input
        .lock()
        .expect("Android input queue poisoned")
        .shortcuts = shrimply_preferences_core::shortcuts::keymap(&runtime.backend.preferences);
    shrimply_preferences_core::connect(&runtime.backend.preferences, {
        let input = input.clone();
        move |snapshot| {
            input
                .lock()
                .expect("Android input queue poisoned")
                .shortcuts = snapshot.shortcuts
        }
    });
    if benchmark {
        let path = shrimply_path_core::cache_directory()
            .expect("Android benchmark cache")
            .join("timeline-benchmark.shrimp");
        shrimply_project_document::create_project_file(&path, &crate::benchmark::project(stress))
            .expect("create benchmark project");
        runtime
            .request(&json!({"op":"open","path":path}))
            .expect("open actual benchmark project");
    }
    let mut viewport = crate::input::Viewport::default();
    let mut graph_viewports = std::collections::BTreeMap::<usize, crate::input::Viewport>::new();
    let mut preview_viewport = crate::input::Viewport::default();
    let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = project_wake.try_send(ProjectCommand::Wake);
    });
    if let Some(scene) = runtime.timeline.as_mut() {
        scene.set_wake(notify.clone());
    }
    let mut generation = runtime.generation;
    let mut changed = true;
    let mut timeline_dirty = true;
    let mut audio_meter = shrimply_components_nori::audio_meter::AudioMeter::default();
    let mut meter_animating = false;
    let mut benchmark_frames = 0;
    let mut input_at = None;
    let mut last_preview = None;
    let mut last_scope = None;
    let mut last_update = Instant::now();
    let mut frame_requested = false;
    loop {
        let benchmark_running =
            benchmark && benchmark_submitted.load(Ordering::Acquire) < BENCHMARK_FRAMES;
        if changed {
            notify_host(TimelineNotification::State(&runtime.event()));
            changed = false;
        }
        let frame_interval = Duration::from_nanos(FRAME_BUDGET_NS as u64);
        let frame_delay = frame_interval.saturating_sub(last_update.elapsed());
        let playback_delay = (runtime.foreground || runtime.recording_clock_active())
            .then(|| player::next_update(&runtime.player, frame_interval))
            .flatten();
        let timeline_frame = viewport.visible
            && runtime.timeline.as_ref().is_some_and(|scene| {
                timeline_dirty
                    || scene.wants_frame()
                    || benchmark_running
                    || (meter_animating && scene.audio_monitor_progress() > 0.0)
            });
        let graph_frame = graph_viewports.iter().any(|(surface, viewport)| {
            viewport.visible
                && runtime
                    .framegraphs
                    .sessions
                    .get(surface)
                    .is_some_and(|graph| {
                        runtime.graph_dirty
                            || graph.core.is_animating()
                            || graph.core.waiting_long_press()
                    })
        });
        if runtime.foreground && (timeline_frame || graph_frame) && !frame_requested {
            frame_requested = true;
            notify_host(TimelineNotification::RequestFrame);
        }
        let delay = [
            ((runtime.foreground && runtime.timeline.is_some()) || runtime.streaming_video)
                .then_some(shrimply_inspector_ffi::POLL_INTERVAL),
            playback_delay,
            runtime.live_recording_active().then_some(frame_delay),
            runtime.media.as_ref().and_then(|media| media.next_update()),
        ]
        .into_iter()
        .flatten()
        .min();
        let mut command = if let Some(delay) = delay {
            match receive.recv_timeout(delay) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    panic!("Android project sender disappeared")
                }
            }
        } else {
            Some(receive.recv().expect("Android project sender disappeared"))
        };
        last_update = Instant::now();
        changed |= runtime.poll_inspector();
        let mut readonly_request_changed = false;
        let mut mutating_request = false;
        while let Some(next) = command {
            match next {
                ProjectCommand::Request(request, source, response) => {
                    if request["op"] == "file_drop_project_file" {
                        input
                            .lock()
                            .expect("Android input queue poisoned")
                            .external_drag
                            .take();
                    }
                    let result = runtime.request_with_source(&request, source);
                    if request["op"] == "native_palette" && result.is_ok() {
                        last_preview = None;
                        last_scope = None;
                    }
                    let mutating = request["action"] != "category_search"
                        && !matches!(
                            request["op"].as_str(),
                            Some(
                                "status"
                                    | "settings_schema"
                                    | "preferences_schema"
                                    | "shortcut_settings"
                                    | "project_settings_navigation"
                                    | "preview_copy_text"
                                    | "preview_scope_mode"
                                    | "performance"
                                    | "performance_copy"
                                    | "export_schema"
                                    | "export_destination"
                            )
                        );
                    if mutating {
                        mutating_request = true;
                        changed = true;
                        timeline_dirty = true;
                    } else {
                        readonly_request_changed = true;
                    }
                    let _ = response.send(result);
                }
                ProjectCommand::Wake => {}
                ProjectCommand::Stop => {
                    if let Some(media) = runtime.media.take() {
                        media.stop();
                    }
                    runtime
                        .synchronize_lifecycle()
                        .expect("apply final project lifecycle");
                    if let Some(scene) = runtime.timeline.as_mut() {
                        scene.suspend();
                    }
                    runtime
                        .backend
                        .cursor(player::current_time(&runtime.player));
                    runtime
                        .backend
                        .close()
                        .expect("save and close Android project");
                    return;
                }
            }
            command = receive.try_recv().ok();
        }
        let frame_ready = display_frame.swap(false, Ordering::AcqRel);
        frame_requested &= !frame_ready;
        match runtime.synchronize_lifecycle() {
            Ok(value) => changed |= value,
            Err(error) => {
                log(format!("project lifecycle: {error}"));
                changed = true;
            }
        }
        match runtime.changed() {
            Ok(value) => {
                changed |= value;
                timeline_dirty |= value;
            }
            Err(error) => {
                log(format!("project reload: {error}"));
                changed = true;
            }
        }
        // Export progress updates native controls, not the document or timeline
        // frame. A paused timeline stays idle while an export is running.
        changed |= runtime.poll_timeline_service();
        changed |= runtime.poll_export();
        changed |= runtime.poll_preview_image();
        let (
            events,
            next_viewport,
            next_graph_viewports,
            next_preview_viewport,
            scope_viewport,
            scope_surface_changed,
            at,
            overflow,
            timeline_surface_changed,
            preview_surface_changed,
            graph_surfaces_changed,
            external_drag,
        ) = {
            let mut pending = input.lock().expect("Android input queue poisoned");
            let events = std::mem::take(&mut pending.events);
            (
                events,
                pending.viewport,
                pending.graph_viewports.clone(),
                pending.preview_viewport,
                pending.scope_viewport,
                std::mem::take(&mut pending.scope_surface_changed),
                pending.at.take(),
                std::mem::take(&mut pending.overflow),
                std::mem::take(&mut pending.timeline_surface_changed),
                std::mem::take(&mut pending.preview_surface_changed),
                std::mem::take(&mut pending.graph_surfaces_changed),
                pending.external_drag.take(),
            )
        };
        if let Some((offer, point)) = external_drag
            && let Some(scene) = runtime.timeline.as_mut()
        {
            scene.preview_external_drop(offer, point);
        }
        if timeline_surface_changed {
            timeline_dirty = true;
            changed = true;
        }
        if graph_surfaces_changed {
            runtime.graph_dirty = true;
            changed = true;
        }
        if preview_surface_changed {
            last_preview = None;
            changed = true;
        }
        if scope_surface_changed {
            last_scope = None;
        }
        let reset = generation != runtime.generation;
        generation = runtime.generation;
        if reset {
            runtime.preview_frame = None;
            last_scope = None;
            publish_frame(
                &targets,
                0,
                Frame {
                    size: (0, 0),
                    palette: runtime.native_palette,
                    content: FrameContent::Canvas(None),
                    density: 1.0,
                    input_at: None,
                    record_ns: 0,
                },
            );
            timeline_dirty = true;
        }
        if reset && let Some(scene) = runtime.timeline.as_mut() {
            scene.set_wake(notify.clone());
        }
        if next_viewport != viewport {
            timeline_dirty = true;
            let capture = runtime.recording_in_progress();
            if !next_viewport.visible
                && let Some(scene) = runtime.timeline.as_mut()
            {
                if capture {
                    scene.suspend_while_recording();
                } else {
                    scene.suspend();
                }
            }
            viewport = next_viewport;
        }
        if next_graph_viewports != graph_viewports {
            graph_viewports = next_graph_viewports;
            runtime.graph_dirty = true;
        }
        if next_preview_viewport != preview_viewport {
            if let Err(error) = runtime.cancel_preview_edit() {
                runtime.error = Some(error);
            }
            preview_viewport = next_preview_viewport;
            last_preview = None;
            changed = true;
        }
        if overflow {
            runtime.error = Some(runtime.cancel_graph_edit().err().unwrap_or_else(|| "Too many input events queued while the project was busy; the gesture was cancelled. Please retry.".into()));
            changed = true;
        }
        let before = player::snapshot(&runtime.player);
        let had_text_selection = runtime.preview_has_selected_text();
        let mut requests = None;
        let mut preview_input = false;
        if reset {
            if let Some(scene) = runtime.timeline.as_mut() {
                scene.event(shrimply_timeline_nori::scene::Event::Cancel);
            }
        } else if runtime.timeline.is_some() {
            let mut events = std::collections::VecDeque::from(events);
            while let Some(event) = events.pop_front() {
                use crate::input::Input;
                use shrimply_components_nori::input::TouchPhase;
                use shrimply_preferences_core::shortcuts::{self, Command, Focus, Platform};
                use shrimply_timeline_nori::scene::Event;
                let begins_edit = match &event {
                    Input::Scene(Event::Press { .. } | Event::ContextMenu { .. })
                    | Input::Key(_)
                    | Input::History { .. }
                    | Input::Playback(Command::PlayPause)
                    | Input::Preview { phase: 0, .. }
                    | Input::PreviewPen { phase: 0, .. }
                    | Input::PreviewContext { .. } => true,
                    Input::Scene(Event::Touch(changes)) | Input::PreviewTouch { changes, .. } => {
                        changes
                            .iter()
                            .any(|change| change.phase == TouchPhase::Begin)
                    }
                    _ => false,
                };
                if begins_edit
                    && matches!(
                        &event,
                        Input::Scene(
                            Event::Press { .. } | Event::ContextMenu { .. } | Event::Touch(_)
                        )
                    )
                {
                    changed |= runtime.clear_preview_text();
                }
                if begins_edit
                    && let Err(error) = runtime
                        .cancel_graph_edit()
                        .and_then(|()| runtime.leave_numeric())
                {
                    runtime.error = Some(error);
                    changed = true;
                    continue;
                }
                if begins_edit
                    && !matches!(
                        &event,
                        Input::Preview { .. }
                            | Input::PreviewPen { .. }
                            | Input::PreviewTouch { .. }
                            | Input::PreviewContext { .. }
                    )
                    && let Err(error) = runtime.cancel_preview_edit()
                {
                    runtime.error = Some(error);
                    changed = true;
                    continue;
                }
                let graph_event = matches!(&event, Input::Graph(..));
                let timeline_event = !matches!(
                    &event,
                    crate::input::Input::Graph(..)
                        | crate::input::Input::Preview { .. }
                        | crate::input::Input::PreviewPen { .. }
                        | crate::input::Input::PreviewKey { .. }
                        | crate::input::Input::PreviewTouch { .. }
                        | crate::input::Input::PreviewScroll { .. }
                        | crate::input::Input::PreviewContext { .. }
                );
                match event {
                    crate::input::Input::Graph(surface, event) => {
                        let size =
                            graph_viewports
                                .get(&surface)
                                .map_or(panko::Vec2::ZERO, |viewport| {
                                    panko::vec2(
                                        viewport.width as f32 / viewport.density,
                                        viewport.height as f32 / viewport.density,
                                    )
                                });
                        if let Err(error) = runtime.graph_input(surface, event, size) {
                            runtime.error = Some(error);
                        }
                    }
                    crate::input::Input::Scene(event) => runtime
                        .timeline
                        .as_mut()
                        .expect("open timeline")
                        .event(event),
                    crate::input::Input::Key(action) => {
                        if let Err(error) = runtime.timeline_key_action(action) {
                            runtime.error = Some(error);
                        }
                    }
                    Input::Shortcut(_) => unreachable!("shortcut resolved before dispatch"),
                    Input::Playback(command) => {
                        shrimply_editor_state::shortcuts::playback(&runtime.player, command)
                    }
                    crate::input::Input::History { redo } => {
                        runtime
                            .timeline
                            .as_mut()
                            .expect("open timeline")
                            .event(shrimply_timeline_nori::scene::Event::Cancel);
                        if let Err(error) =
                            runtime.request(&json!({"op":if redo { "redo" } else { "undo" }}))
                        {
                            runtime.error = Some(error);
                        }
                    }
                    crate::input::Input::PreviewTouch { changes, size } => {
                        preview_input = true;
                        let previously_active = runtime.preview_interaction.touch_active();
                        match runtime.preview_touch(&changes, size) {
                            Ok(timeline_changed) => {
                                timeline_dirty |= timeline_changed;
                                changed |= timeline_changed
                                    || begins_edit
                                    || previously_active
                                        != runtime.preview_interaction.touch_active();
                            }
                            Err(error) => {
                                runtime.error = Some(error);
                                changed = true;
                            }
                        }
                    }
                    crate::input::Input::PreviewContext { point, touch } => {
                        runtime.show_preview_context(point, touch);
                        changed = true;
                    }
                    Input::PreviewKey { event, chord } => {
                        use shrimply_preview_interaction_nori::surface::KeyState;
                        let command =
                            chord
                                .filter(|_| event.state == KeyState::Pressed)
                                .and_then(|chord| {
                                    shortcuts::resolve_in_focus(
                                        &runtime.backend.preferences,
                                        Focus::Preview,
                                        Platform::Android,
                                        chord,
                                    )
                                });
                        match command {
                            Some(Command::CopyPreviewText) if runtime.copy_preview_shortcut() => {}
                            Some(command) if command != Command::CopyPreviewText => {
                                events.push_front(crate::input::key_input(command));
                            }
                            _ => {
                                if let Err(error) = runtime.preview_keyboard(event) {
                                    runtime.error = Some(error);
                                }
                            }
                        }
                        changed = true;
                    }
                    crate::input::Input::PreviewPen {
                        phase,
                        flags,
                        size,
                        samples,
                    } => {
                        preview_input = true;
                        match runtime.preview_pen(phase, flags, size, &samples) {
                            Ok(committed) => changed |= committed || begins_edit,
                            Err(error) => {
                                runtime.error = Some(error);
                                changed = true;
                            }
                        }
                    }
                    crate::input::Input::PreviewScroll {
                        position,
                        delta,
                        flags,
                    } => {
                        preview_input = true;
                        match runtime.preview_scroll(position, delta, flags) {
                            Ok(committed) => changed |= committed,
                            Err(error) => {
                                runtime.error = Some(error);
                                changed = true;
                            }
                        }
                    }
                    crate::input::Input::Preview {
                        phase,
                        position,
                        size,
                        flags,
                    } => {
                        preview_input = true;
                        match runtime.preview_native_pointer(phase, position, size, flags) {
                            Ok(committed) => changed |= committed || begins_edit,
                            Err(error) => {
                                runtime.error = Some(error);
                                changed = true;
                            }
                        }
                    }
                }
                timeline_dirty |= timeline_event;
                changed |= timeline_event || graph_event;
            }
        }
        changed |= runtime.poll_preview_input();
        meter_animating = audio_meter.update(runtime.take_audio_peaks(), Instant::now());
        if let Some(scene) = runtime.timeline.as_mut() {
            if runtime.foreground {
                changed |= scene.poll_external_content();
            }
            drop(scene.drain_external_import_events());
            timeline_dirty |=
                frame_ready && meter_animating && scene.audio_monitor_progress() > 0.0;
            if runtime.foreground && viewport.visible && viewport.width > 0 && viewport.height > 0 {
                let size = shrimply_components_nori::canvas::vec2(
                    viewport.width as f32 / viewport.density,
                    viewport.height as f32 / viewport.density,
                );
                let meter_width = shrimply_components_nori::audio_meter::DEFAULT_WIDTH as f32;
                let shown_meter_width = meter_width * scene.audio_monitor_progress() as f32;
                let timeline_size = shrimply_components_nori::canvas::vec2(
                    (size.x - shown_meter_width).max(1.0),
                    size.y,
                );
                if timeline_dirty
                    || (frame_ready && benchmark_running)
                    || ((frame_ready || !scene.animating()) && scene.needs_redraw(timeline_size))
                {
                    if benchmark_running {
                        let direction = if benchmark_frames / 120 % 2 == 0 {
                            -1.0
                        } else {
                            1.0
                        };
                        scene.scroll(
                            shrimply_components_nori::canvas::vec2(400.0, 80.0),
                            shrimply_components_nori::canvas::vec2(direction * 3.0, 0.0),
                            false,
                            shrimply_timeline_nori::view::TimelineScrollInput::Surface,
                        );
                        benchmark_frames += 1;
                    }
                    let record_start = Instant::now();
                    let canvas = shrimply_preview_interaction_nori::surface::overlay_canvas(
                        [viewport.width, viewport.height],
                        viewport.density,
                    );
                    let square = ika::draw::Corners::Round(0.0);
                    canvas.save();
                    canvas.clip_rect(
                        ika::draw::rect([0.0, 0.0, timeline_size.x, timeline_size.y]),
                        square,
                    );
                    let layout_before = (scene.tools_progress(), scene.audio_monitor_progress());
                    scene.draw(&canvas, timeline_size);
                    changed |=
                        layout_before != (scene.tools_progress(), scene.audio_monitor_progress());
                    canvas.restore();
                    if shown_meter_width > 0.0 {
                        canvas.save();
                        canvas.translate(panko::Vec2::new(timeline_size.x, 0.0));
                        canvas.clip_rect(
                            ika::draw::rect([0.0, 0.0, shown_meter_width, size.y]),
                            square,
                        );
                        audio_meter.draw(&canvas, meter_width, size.y);
                        canvas.restore();
                    }
                    publish_frame(
                        &targets,
                        0,
                        Frame {
                            size: (viewport.width, viewport.height),
                            palette: runtime.native_palette,
                            content: FrameContent::Canvas(Some(canvas)),
                            density: viewport.density,
                            input_at: at.or(input_at.take()),
                            record_ns: record_start.elapsed().as_nanos(),
                        },
                    );
                    timeline_dirty = false;
                }
            }
            requests = Some(scene.take_requests());
            while let Some(error) = scene.take_error() {
                runtime.error = Some(error);
                changed = true;
            }
        }
        if let Some(requests) = requests {
            if let Some((point, touch)) = requests.context_menu {
                runtime.show_context_menu(point, touch);
                changed = true;
            }
            if requests.pause_playback {
                player::set_playing(&runtime.player, false);
            }
            if let Some(request) = requests.track_add {
                let key = request.key;
                let track_id = runtime
                    .backend
                    .project()
                    .and_then(|project| {
                        shrimply_timeline_edit::selection_state::track_address(&project, key)
                    })
                    .map(|address| address.track_id().to_string());
                let import_targets: Vec<_> = runtime.backend.project().map(|project| request.import_targets.iter().map(|key| {
                    let id = shrimply_timeline_edit::selection_state::track_address(&project, *key).map(|address| address.track_id().to_string());
                    json!({"kind":key.kind.label().to_ascii_lowercase(),"track":key.track_index,"track_id":id})
                }).collect()).unwrap_or_default();
                if let Err(error) = runtime.request(&json!({"op":"show_track_add","kind":key.kind.label().to_ascii_lowercase(),"track":key.track_index,"track_id":track_id,"position":request.position,"import_targets":import_targets,"bottom_sheet":shrimply_components_core::layout::menu_uses_bottom_sheet(if request.touch { "touch" } else { "pointer" }),"x":request.point.x,"y":request.point.y})) { runtime.error = Some(error); }
                changed = true;
            }
            for request in [requests.audio_record, requests.video_record]
                .into_iter()
                .flatten()
            {
                if let Err(error) = runtime.request_recording(request) {
                    runtime.error = Some(error);
                }
                changed = true;
            }
        }
        changed |= runtime.poll_live_recording();
        let after = player::snapshot(&runtime.player);
        if after.revision != before.revision && !runtime.preview_interaction.active() {
            if !benchmark {
                runtime
                    .timeline_changed()
                    .expect("publish canonical timeline edit");
            }
            changed = true;
        } else if after != before {
            runtime.sync_cursor();
            changed = true;
        }
        if (runtime.foreground || runtime.recording_clock_active())
            && player::snapshot(&runtime.player).playing
        {
            changed |= runtime.tick();
        }
        if runtime.recording_clock_active()
            && let Some(scene) = runtime.timeline.as_mut()
        {
            changed |= scene.maintain_recording();
        }
        match runtime.poll_video_recording() {
            Ok(update) => changed |= update,
            Err(error) => {
                runtime.error = Some(error);
                changed = true;
            }
        }
        if runtime.foreground {
            for (surface, graph_viewport) in &graph_viewports {
                if !graph_viewport.visible
                    || graph_viewport.width == 0
                    || graph_viewport.height == 0
                {
                    continue;
                }
                let size = shrimply_components_nori::canvas::vec2(
                    graph_viewport.width as f32 / graph_viewport.density,
                    graph_viewport.height as f32 / graph_viewport.density,
                );
                changed |= runtime.poll_graph(*surface, size);
                if runtime
                    .framegraphs
                    .sessions
                    .get(surface)
                    .is_some_and(|graph| {
                        runtime.graph_dirty || (frame_ready && graph.core.is_animating())
                    })
                {
                    let record_start = Instant::now();
                    let canvas = shrimply_preview_interaction_nori::surface::overlay_canvas(
                        [graph_viewport.width, graph_viewport.height],
                        graph_viewport.density,
                    );
                    runtime.graph_draw(*surface, &canvas, size);
                    publish_frame(
                        &targets,
                        *surface,
                        Frame {
                            size: (graph_viewport.width, graph_viewport.height),
                            palette: runtime.native_palette,
                            content: FrameContent::Canvas(Some(canvas)),
                            density: graph_viewport.density,
                            input_at: at,
                            record_ns: record_start.elapsed().as_nanos(),
                        },
                    );
                }
            }
            runtime.graph_dirty = false;
        }
        let mut preview_dirty =
            reset || changed || mutating_request || preview_surface_changed || preview_input;
        let scopes_visible =
            runtime.foreground && preview_viewport.visible && scope_viewport.visible;
        if let Some(media) = &runtime.media {
            media.sync_scope_selection(scopes_visible.then_some(&runtime.backend.selection));
            let extent = (!scopes_visible && preview_viewport.visible).then(|| {
                let size = runtime
                    .preview_interaction
                    .overlay()
                    .map(|overlay| overlay.viewport.content_rect.size() * preview_viewport.density);
                if let Some(size) = size {
                    [size.x.ceil() as u32, size.y.ceil() as u32]
                } else {
                    [preview_viewport.width, preview_viewport.height]
                }
            });
            media.set_preview_extent(extent);
        }
        changed |= readonly_request_changed;
        if let Some(update) = runtime.poll_preview_media() {
            changed |= update.toolbar_changed;
            if let Some(event) = update.visual {
                use shrimply_preview_render_core::worker::VideoEvent;
                runtime.preview_frame = Some(match event {
                    VideoEvent::Frame { frame, .. } => PresentedFrame::Image(frame),
                    VideoEvent::Clear { size, .. } => PresentedFrame::Clear(size),
                    _ => unreachable!("preview visual event"),
                });
                preview_dirty = true;
            }
            if let Some(error) = update.errors.into_iter().next_back() {
                runtime.error = Some(error);
                changed = true;
            }
        }
        preview_dirty |= runtime.preview_interaction.frame_pending();
        changed |= had_text_selection != runtime.preview_has_selected_text();
        if runtime.foreground && preview_dirty && preview_viewport.visible {
            let size = panko::vec2(
                preview_viewport.width as f32 / preview_viewport.density,
                preview_viewport.height as f32 / preview_viewport.density,
            );
            if let Err(error) = runtime.prepare_preview_overlay(size, preview_viewport.density) {
                runtime.error = Some(error);
                changed = true;
            }
            let preview = crate::preview::Frame::new(&runtime);
            if last_preview.as_ref() != Some(&preview) {
                last_preview = Some(preview.clone());
                publish_frame(
                    &targets,
                    PREVIEW_ROLE,
                    Frame {
                        size: (preview_viewport.width, preview_viewport.height),
                        palette: runtime.native_palette,
                        content: FrameContent::Preview(preview),
                        density: preview_viewport.density,
                        input_at: None,
                        record_ns: 0,
                    },
                );
            }
        }
        if scopes_visible {
            let frame = crate::preview::ScopeFrame::new(&runtime, runtime.scope_mode);
            let size = (scope_viewport.width, scope_viewport.height);
            if !last_scope
                .as_ref()
                .is_some_and(|(last_size, last)| *last_size == size && *last == frame)
            {
                last_scope = Some((size, frame.clone()));
                publish_frame(
                    &targets,
                    crate::preview::SCOPE_SURFACE,
                    Frame {
                        size,
                        palette: runtime.native_palette,
                        content: FrameContent::Scopes(frame),
                        density: scope_viewport.density,
                        input_at: None,
                        record_ns: 0,
                    },
                );
            }
        } else {
            last_scope = None;
        }
        if at.is_some() && timeline_dirty {
            input_at = input_at.or(at);
        }
    }
}

fn sync_viewport(
    input: &Mutex<crate::input::Queue>,
    role: usize,
    width: u32,
    height: u32,
    density: f32,
    visible: bool,
    remove_graph: bool,
) {
    let mut pending = input.lock().expect("Android input queue poisoned");
    let next = crate::input::Viewport {
        width,
        height,
        density,
        visible: visible && width > 0 && height > 0,
    };
    if role == crate::preview::SCOPE_SURFACE {
        pending.scope_surface_changed |= pending.scope_viewport != next || remove_graph;
        pending.scope_viewport = next;
        return;
    }
    let changed = if remove_graph && role >= 2 {
        pending.graph_viewports.remove(&role).is_some()
    } else {
        let slot = match role {
            0 => &mut pending.viewport,
            1 => &mut pending.preview_viewport,
            _ => pending.graph_viewports.entry(role).or_default(),
        };
        let changed = *slot != next;
        *slot = next;
        changed
    };
    if changed || remove_graph {
        match role {
            0 => pending.timeline_surface_changed = true,
            1 => pending.preview_surface_changed = true,
            _ => pending.graph_surfaces_changed = true,
        }
    }
    if !next.visible && (changed || remove_graph) {
        pending.push(match role {
            0 => crate::input::Input::Scene(shrimply_timeline_nori::scene::Event::Cancel),
            1 => crate::input::Input::Preview {
                flags: 0,
                phase: 3,
                position: panko::Vec2::ZERO,
                size: panko::Vec2::ZERO,
            },
            _ => crate::input::Input::Graph(
                role,
                crate::input::GraphInput::Pointer {
                    kind: 29,
                    point: panko::Vec2::ZERO,
                    detail: 0.0,
                    flags: 0,
                    extra: 0.0,
                },
            ),
        });
    }
}

fn shared_wgpu() -> Result<&'static shrimply_gpu_vulkan::SharedContext, String> {
    let device = ika_video_render::device::Device::get()?;
    let context = shrimply_gpu_vulkan::shared_context(device.device_uuid())?;
    ika::gpu::scene::set_shared_device(context.device.clone(), context.queue.clone());
    Ok(context)
}

fn create_presenter(
    context: &shrimply_gpu_vulkan::SharedContext,
    window: &NativeWindow,
    mode: wgpu::PresentMode,
) -> Result<SurfacePresenter, String> {
    use wgpu::rwh;
    let handle = rwh::AndroidNdkWindowHandle::new(window.ptr().cast());
    let surface = unsafe {
        context
            .instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(rwh::RawDisplayHandle::Android(
                    rwh::AndroidDisplayHandle::new(),
                )),
                raw_window_handle: rwh::RawWindowHandle::AndroidNdk(handle),
            })
    }
    .map_err(|error| format!("create Android WebGPU surface: {error}"))?;
    SurfacePresenter::new(
        surface,
        &context.adapter,
        &[
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Bgra8Unorm,
        ],
        mode,
    )
}

struct RenderWorker {
    receive: mpsc::Receiver<RenderCommand>,
    benchmark: bool,
    latest: Arc<Mutex<RenderSlot>>,
    frame_ready: Arc<Condvar>,
    benchmark_submitted: Arc<AtomicUsize>,
    role: usize,
    active: bool,
}

struct RenderState {
    role: usize,
    current: Option<Frame>,
    current_palette: Option<crate::runtime::palette::NativePalette>,
    source_frames: shrimply_profiling::SourceFrameTracker,
    // Keep presenter before window so VkSurfaceKHR always drops before ANativeWindow.
    presenter: Option<SurfacePresenter>,
    gpu: Option<GpuRenderer>,
    preview: crate::preview::Preview,
    window: Option<NativeWindow>,
    width: u32,
    height: u32,
    density: f32,
    active: bool,
    visible: bool,
    dirty: bool,
}

impl RenderState {
    fn resize(&mut self, width: u32, height: u32) {
        (self.width, self.height) = (width, height);
        if width == 0 || height == 0 {
            self.presenter = None;
            self.dirty = false;
        } else if let Some(presenter) = self.presenter.as_mut() {
            presenter.invalidate();
        }
    }

    fn new(role: usize, active: bool) -> Self {
        Self {
            role,
            current: None,
            current_palette: None,
            source_frames: shrimply_profiling::SourceFrameTracker::default(),
            presenter: None,
            gpu: None,
            preview: crate::preview::Preview::default(),
            window: None,
            width: 0,
            height: 0,
            density: 1.0,
            active,
            visible: role < 2,
            dirty: false,
        }
    }

    fn ensure_renderer(&mut self) {
        if self.presenter.is_none()
            && self.active
            && self.visible
            && self.width > 0
            && self.height > 0
            && let Some(window) = self.window.as_ref()
        {
            let context = shared_wgpu().expect("initialize Android WebGPU context");
            let mode = if self.role == PREVIEW_ROLE {
                wgpu::PresentMode::Mailbox
            } else {
                wgpu::PresentMode::Fifo
            };
            let presenter =
                create_presenter(context, window, mode).expect("create Android surface");
            let format = presenter.format();
            if self.gpu.as_ref().is_none_or(|gpu| gpu.format() != format) {
                self.gpu = Some(GpuRenderer::new(
                    context.device.clone(),
                    context.queue.clone(),
                    format,
                ));
            }
            self.presenter = Some(presenter);
        }
    }

    fn draw_current(&mut self) -> bool {
        let (Some(presenter), Some(gpu)) = (self.presenter.as_mut(), self.gpu.as_mut()) else {
            return true;
        };
        let Some(frame) = self.current.as_ref() else {
            return true;
        };
        if let Some(palette) = frame.palette
            && self.current_palette != Some(palette)
        {
            palette.apply();
            self.current_palette = Some(palette);
        }
        let pixels = [self.width, self.height];
        let valid = match &frame.content {
            FrameContent::Preview(preview) => self
                .preview
                .draw(
                    presenter,
                    gpu,
                    pixels,
                    preview,
                    self.density,
                    frame.size == (self.width, self.height) && frame.density == self.density,
                )
                .expect("present Android preview"),
            FrameContent::Scopes(frame) => self
                .preview
                .draw_scope(presenter, gpu, pixels, frame)
                .expect("present Android color scopes"),
            FrameContent::Canvas(drawing) => {
                let clear = shrimply_cross_ui_theme::current().view_bg;
                if let Some(drawing) = drawing.as_ref().filter(|drawing| drawing.size() == pixels) {
                    presenter
                        .present(gpu, drawing, clear)
                        .expect("present Android editor UI")
                } else {
                    let empty = ika::gpu::canvas::Canvas::new(pixels);
                    presenter
                        .present(gpu, &empty, clear)
                        .expect("clear Android editor UI")
                }
            }
        };
        if valid {
            self.source_frames.submitted(match &frame.content {
                FrameContent::Preview(preview) => preview.video_address(),
                _ => None,
            });
        }
        valid
    }

    fn present_sync(&mut self, latest: &Mutex<RenderSlot>, frame_ready: &Condvar) {
        if let Some(next) = latest
            .lock()
            .expect("Android frame slot poisoned")
            .visible
            .take()
        {
            self.visible = next;
        }
        self.ensure_renderer();
        if !self.active
            || !self.visible
            || self.width == 0
            || self.height == 0
            || self.presenter.is_none()
        {
            self.dirty = false;
            return;
        }
        let deadline = Instant::now() + SYNC_RESIZE_TIMEOUT;
        let mut slot = latest.lock().expect("Android frame slot poisoned");
        loop {
            if let Some(frame) = slot.frame.take() {
                self.current = Some(frame);
            }
            if self
                .current
                .as_ref()
                .is_some_and(|frame| frame.size == (self.width, self.height))
            {
                break;
            }
            let Some(remaining) = deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
            else {
                break;
            };
            slot = frame_ready
                .wait_timeout(slot, remaining)
                .expect("Android frame slot poisoned")
                .0;
        }
        drop(slot);
        if self.current.as_ref().is_some_and(|frame| {
            frame.size == (self.width, self.height) || self.role == PREVIEW_ROLE
        }) {
            let presented = self.draw_current() || self.draw_current();
            self.dirty = !presented;
        } else {
            self.dirty = false;
        }
    }
}

/// Native window lifecycle never waits for project imports or document commits.
fn run_render(worker: RenderWorker) {
    let RenderWorker {
        receive,
        benchmark,
        latest,
        frame_ready,
        benchmark_submitted,
        role,
        active,
    } = worker;
    let mut state = RenderState::new(role, active);
    let mut frames = Vec::new();
    let mut latency = Vec::new();
    let mut recordings = Vec::new();
    let mut intervals = Vec::new();
    let mut previous_frame: Option<Instant> = None;
    let initial_rss = if benchmark { rss_kib() } else { 0 };
    let (mut min_rss, mut max_rss) = (initial_rss, initial_rss);
    'render: loop {
        let mut command = if state.dirty {
            receive.try_recv().ok()
        } else {
            Some(receive.recv().expect("Android render sender disappeared"))
        };
        while let Some(next) = command {
            match next {
                RenderCommand::Surface(next, w, h, d, visible, ack) => {
                    if next.is_none() {
                        let mut slot = latest.lock().expect("Android frame slot poisoned");
                        slot.frame = None;
                        slot.visible = None;
                        slot.resize = None;
                    }
                    // Release the old VkSurface before its retained native window.
                    drop(state.presenter.take());
                    state.window = next;
                    (state.width, state.height, state.density) = (w, h, d);
                    if state.window.is_none() {
                        state.current = None;
                        state.visible = role < 2;
                        state.dirty = false;
                    } else {
                        state.visible = visible;
                        if role == crate::preview::SCOPE_SURFACE {
                            state.ensure_renderer();
                            state.dirty = state.presenter.is_some();
                        } else {
                            state.present_sync(&latest, &frame_ready);
                        }
                    }
                    ack.send(()).expect("surface acknowledgment");
                }
                RenderCommand::Resize(w, h, ack) => {
                    state.resize(w, h);
                    state.present_sync(&latest, &frame_ready);
                    ack.send(()).expect("resize acknowledgment");
                }
                RenderCommand::Active(next, ack) => {
                    state.active = next;
                    if !state.active {
                        drop(state.presenter.take());
                    } else {
                        state.ensure_renderer();
                    }
                    state.dirty = state.presenter.is_some();
                    ack.send(()).expect("render lifecycle acknowledgment");
                }
                RenderCommand::Wake => {}
                RenderCommand::Stop => break 'render,
            }
            command = receive.try_recv().ok();
        }
        let (frame, visibility, resize) = {
            let mut slot = latest.lock().expect("Android frame slot poisoned");
            (slot.frame.take(), slot.visible.take(), slot.resize.take())
        };
        if let Some((width, height)) = resize {
            state.resize(width, height);
            state.ensure_renderer();
            state.dirty |= state.presenter.is_some();
        }
        if let Some(next) = visibility {
            state.visible = next;
            state.ensure_renderer();
            state.dirty |= state.visible;
        }
        if let Some(next) = frame {
            state.current = Some(next);
            state.dirty = true;
        }
        if !state.active || !state.visible || state.window.is_none() {
            state.dirty = false;
        }
        if !state.dirty || state.presenter.is_none() {
            state.dirty = false;
            continue;
        }
        let Some(frame) = state.current.as_ref() else {
            state.dirty = false;
            continue;
        };
        if !matches!(role, PREVIEW_ROLE | crate::preview::SCOPE_SURFACE)
            && frame.size != (0, 0)
            && frame.size != (state.width, state.height)
        {
            state.dirty = false;
            continue;
        }
        let frame_record_ns = frame.record_ns;
        let frame_input_at = frame.input_at;
        let start = Instant::now();
        let valid = state.draw_current();
        state.dirty = !valid;
        if benchmark && valid && frames.len() < BENCHMARK_FRAMES {
            frames.push(start.elapsed().as_nanos());
            recordings.push(frame_record_ns);
            benchmark_submitted.store(frames.len(), Ordering::Release);
            if let Some(previous) = previous_frame.replace(start) {
                intervals.push(start.duration_since(previous).as_nanos());
            }
            if let Some(at) = frame_input_at {
                latency.push(at.elapsed().as_nanos());
            }
            let rss = rss_kib();
            min_rss = min_rss.min(rss);
            max_rss = max_rss.max(rss);
            if frames.len() == BENCHMARK_FRAMES {
                let missed: u128 = intervals
                    .iter()
                    .map(|duration| {
                        ((duration + FRAME_BUDGET_NS / 2) / FRAME_BUDGET_NS).saturating_sub(1)
                    })
                    .sum();
                recordings.sort_unstable();
                frames.sort_unstable();
                latency.sort_unstable();
                intervals.sort_unstable();
                log(format!(
                    "benchmark frames={} submit_p50_us={} submit_p95_us={} missed_60hz_intervals={} input_samples={} input_p50_us={} input_p95_us={} rss_initial_kib={} rss_final_kib={} rss_min_kib={} rss_max_kib={} (submission/acquire/present wall time; input through submission)",
                    frames.len(),
                    math::percentile(&frames, 50) / 1000,
                    math::percentile(&frames, 95) / 1000,
                    missed,
                    latency.len(),
                    math::percentile(&latency, 50) / 1000,
                    math::percentile(&latency, 95) / 1000,
                    initial_rss,
                    rss,
                    min_rss,
                    max_rss
                ));
                log(format!(
                    "frame_interval_p50_us={} frame_interval_p95_us={} native_debug={} input_metric=JNI_queue_to_submission",
                    math::percentile(&intervals, 50) / 1000,
                    math::percentile(&intervals, 95) / 1000,
                    cfg!(debug_assertions)
                ));
                log(format!(
                    "scene_record_p50_us={} scene_record_p95_us={}",
                    math::percentile(&recordings, 50) / 1000,
                    math::percentile(&recordings, 95) / 1000
                ));
                log("rendering idle; waiting for input or lifecycle changes".into());
            }
        }
    }
    drop(state.presenter);
    drop(state.gpu);
    drop(state.window);
}

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .expect("read Android memory status")
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmRSS:").map(|value| {
                value
                    .split_whitespace()
                    .next()
                    .expect("RSS value")
                    .parse()
                    .expect("numeric RSS")
            })
        })
        .expect("RSS status")
}
unsafe fn session<'a>(handle: jlong) -> &'a Session {
    assert_ne!(handle, 0, "closed Android native session");
    unsafe { &*(handle as *const Session) }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_initialize<'caller>(
    mut unowned: EnvUnowned<'caller>,
    this: JObject<'caller>,
    application: JObject<'caller>,
    config: JString<'caller>,
    cache: JString<'caller>,
    fonts: JString<'caller>,
    video_encoder_names: JString<'caller>,
) {
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            let certificate_context = env.new_local_ref(&application)?;
            rustls_platform_verifier::android::init_with_env(env, certificate_context)?;
            let application = env.new_global_ref(application)?;
            let application = APPLICATION.get_or_init(|| application);
            let vm = env.get_java_vm()?.get_raw().cast();
            crate::localization::initialize_vm(env.get_java_vm()?);
            export::initialize(env.get_java_vm()?, env.new_global_ref(this)?);
            shrimply_export_core::android::set_encoder_names(
                serde_json::from_str(&video_encoder_names.try_to_string(env)?)
                    .expect("Android video encoder names"),
            );
            // Native adapters retain and pass the process resources once. The
            // existing shared audio engine and MediaCodec decoder own their use.
            unsafe {
                shrimply_audio_engine::initialize_android_context(
                    vm,
                    application.as_obj().as_raw().cast(),
                );
                shrimply_video_decoder::initialize_java_vm(vm)
                    .expect("initialize Android media Java VM");
            }
            let config = config.try_to_string(env)?;
            let cache = cache.try_to_string(env)?;
            shrimply_path_core::initialize_android_directories(config.into(), cache.into())
                .expect("initialize Android application directories");
            let cache_dir = shrimply_path_core::cache_directory().expect("Android cache directory");
            shrimply_asset::remote::set_disk_cache_directory(cache_dir.join("google-fonts-ebi"));
            ika_video_render::device::Device::set_pipeline_cache_path(
                cache_dir.join("vulkan-pipelines.bin"),
            )
            .expect("initialize shared Vulkan pipeline cache");
            let font_directories: Vec<std::path::PathBuf> =
                serde_json::from_str(&fonts.try_to_string(env)?)
                    .expect("Android system font directories");
            let resources = (font_directories, cache_dir.join("fontconfig"));
            if FONT_RESOURCES.set(resources.clone()).is_err()
                && FONT_RESOURCES.get() != Some(&resources)
            {
                panic!("Android font resources changed after initialization");
            }
            initialize_fonts();
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_throughput<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    path: JString<'caller>,
    kind: JString<'caller>,
    frames: jint,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            let path = path.try_to_string(env)?;
            let kind = kind.try_to_string(env)?;
            let result: Result<String, String> = (|| {
                initialize_fonts();
                let count = u64::try_from(frames).map_err(|_| "Invalid frame count")?;
                let project = shrimply_project_document::project::load_project_snapshot(
                    std::path::Path::new(&path),
                )?;
                let project = shrimply_preview_render_core::benchmark::scene(project, &kind)?;
                let size = project.canvas_size;
                let report = shrimply_preview_render_core::benchmark::run(
                    project,
                    count,
                    |project, observer| {
                        shrimply_preview_render_vulkan::worker::spawn_worker(
                            project,
                            Default::default(),
                            Some(observer),
                            None,
                        )
                    },
                )?;
                std::fs::write(
                    shrimply_path_core::cache_directory()?.join("pipeline-last-frame.png"),
                    match report.frame {
                        Some(frame) => frame.png()?,
                        None => RgbaFrame::transparent(size).png()?,
                    },
                )
                .map_err(|error| error.to_string())?;
                Ok(report.text)
            })();
            let response = match result {
                Ok(report) => json!({"ok":true,"report":report}),
                Err(error) => json!({"ok":false,"error":error}),
            };
            env.new_string(response.to_string())
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_create<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    stress: jboolean,
    benchmark: jboolean,
    files: JObject<'caller>,
    listener: JObject<'caller>,
) -> jlong {
    static PANIC_LOG: std::sync::Once = std::sync::Once::new();
    PANIC_LOG.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            log(format!("native editor panic: {info}"));
            let path = shrimply_path_core::config_directory()
                .join(format!("native-crash-{}.txt", std::process::id()));
            let report = format!(
                "Shrimply {}\nNative editor panic: {info}\n{}",
                shrimply_editing_api::protocol::BuildVersion::display_current(),
                std::backtrace::Backtrace::force_capture(),
            );
            let _ = std::fs::write(path, report);
            std::process::abort();
        }))
    });
    unowned
        .with_env(|env| -> jni::errors::Result<jlong> {
            let vm = env.get_java_vm()?;
            let listener = env.new_global_ref(listener)?;
            let files = env.new_global_ref(files)?;
            let storage_vm = env.get_java_vm()?;
            let mirror_listener: crate::project::MirrorListener =
                Arc::new(move |root, relative| {
                    storage_vm
                        .attach_current_thread(|env| -> jni::errors::Result<()> {
                            let root = env.new_string(root)?;
                            let relative = env.new_string(relative)?;
                            env.call_method(
                                &files,
                                jni_str!("localChanged"),
                                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                                &[(&root).into(), (&relative).into()],
                            )?;
                            Ok(())
                        })
                        .expect("notify Android project storage");
                });
            let (project, project_receive) = mpsc::sync_channel(8);
            let targets = RenderTargets::default();
            let input = Arc::new(Mutex::new(crate::input::Queue::default()));
            let lifecycle = SharedLifecycle::default();
            let benchmark_submitted = Arc::new(AtomicUsize::new(0));
            let display_frame = Arc::new(AtomicBool::new(false));
            let project_thread = {
                let targets = targets.clone();
                let lifecycle = lifecycle.clone();
                let wake = project.clone();
                let input = input.clone();
                let benchmark_submitted = benchmark_submitted.clone();
                let display_frame = display_frame.clone();
                thread::Builder::new()
                    .name("shrimply-project".into())
                    .spawn(move || {
                        run_project(
                            ProjectWorker {
                                receive: project_receive,
                                wake,
                                targets,
                                input,
                                lifecycle,
                                benchmark_submitted,
                                display_frame,
                            },
                            benchmark.then_some(stress),
                            move |notification| {
                                vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                                    match notification {
                                        TimelineNotification::State(payload) => {
                                            let payload = env.new_string(payload)?;
                                            env.call_method(
                                                &listener,
                                                jni_str!("changed"),
                                                jni_sig!("(Ljava/lang/String;)V"),
                                                &[(&payload).into()],
                                            )?;
                                        }
                                        TimelineNotification::RequestFrame => {
                                            env.call_method(
                                                &listener,
                                                jni_str!("requestFrame"),
                                                jni_sig!("()V"),
                                                &[],
                                            )?;
                                        }
                                    }
                                    Ok(())
                                })
                                .expect("notify Android editor host");
                            },
                            mirror_listener,
                        )
                    })
                    .expect("start project thread")
            };
            Ok(Box::into_raw(Box::new(Session {
                input,
                lifecycle,
                project,
                targets,
                active: AtomicBool::new(true),
                benchmark,
                benchmark_submitted,
                display_frame,
                project_thread: Some(project_thread),
            })) as jlong)
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_listProjects<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    include_remote: jboolean,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            use shrimply_project_service::catalog;
            let result = if include_remote {
                catalog::list()
            } else {
                catalog::local_catalog()
            };
            let payload = match result {
                Ok(catalog) => json!({
                    "projects": catalog.projects,
                    "sources": shrimply_launcher_ffi::project_filters(&catalog.servers).collect::<Vec<_>>(),
                    "version": shrimply_editing_api::protocol::BuildVersion::display_current(),
                }),
                Err(error) => json!({ "error": error }),
            };
            env.new_string(payload.to_string())
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_about<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            use shrimply_components_core::about;
            use shrimply_i18n::text;
            let document = json!({
                "name": about::NAME,
                "description": text(about::DESCRIPTION),
                "version": shrimply_editing_api::protocol::BuildVersion::display_current(),
                "credits": about::CREDIT_SECTIONS.iter()
                    .map(|&(heading, entries)| json!({"heading":text(heading), "entries":entries.join("\n")}))
                    .collect::<Vec<_>>(),
                "links": about::LINKS.iter().copied().chain([about::LICENSE])
                    .map(|(label, url)| json!({"label":text(label), "url":url}))
                    .collect::<Vec<_>>(),
            });
            env.new_string(document.to_string())
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_request<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    handle: jlong,
    request: JString<'caller>,
    descriptor: jint,
) -> JString<'caller> {
    use std::os::fd::FromRawFd;
    // The Java adapter transfers a detached ParcelFileDescriptor duplicate.
    // Keep ownership even if JSON parsing or JNI string conversion fails.
    let source = (descriptor >= 0).then(|| unsafe { std::fs::File::from_raw_fd(descriptor) });
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            let request = request.try_to_string(env)?;
            let response = match serde_json::from_str::<Value>(&request) {
                Ok(request) => {
                    let (send, receive) = mpsc::sync_channel(0);
                    unsafe { session(handle) }
                        .project
                        .send(ProjectCommand::Request(request, source, send))
                        .expect("send project request");
                    match receive.recv().expect("project request response") {
                        Ok(result) => json!({"ok":true,"result":result}),
                        Err(error) => json!({"ok":false,"error":error}),
                    }
                }
                Err(error) => {
                    json!({"ok":false,"error":format!("invalid editor request: {error}")})
                }
            };
            env.new_string(response.to_string())
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_surface(
    env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
    role: jint,
    surface: jobject,
    width: jint,
    height: jint,
    density: jfloat,
    visible: jboolean,
) {
    assert!(density.is_finite() && density > 0.0 && width >= 0 && height >= 0);
    unsafe {
        let window = if surface.is_null() {
            None
        } else {
            Some(
                NativeWindow::from_surface(env.cast(), surface.cast())
                    .expect("retain Android native window"),
            )
        };
        let session = session(handle);
        let role = usize::try_from(role).expect("nonnegative surface role");
        let detached = window.is_none();
        let active = session.active.load(Ordering::Acquire);
        let initial_visible = !detached && (role < 2 || visible);
        let target_send = {
            let mut targets = session.targets.lock().expect("Android surfaces poisoned");
            if !detached
                && let std::collections::btree_map::Entry::Vacant(entry) = targets.entry(role)
            {
                let (send, receive) = mpsc::sync_channel(8);
                let latest = Arc::new(Mutex::new(RenderSlot::default()));
                let frame_ready = Arc::new(Condvar::new());
                let slot = latest.clone();
                let ready = frame_ready.clone();
                let benchmark = session.benchmark && role == 0;
                let benchmark_submitted = session.benchmark_submitted.clone();
                let thread = thread::Builder::new()
                    .name(format!("shrimply-surface-{role}"))
                    .spawn(move || {
                        run_render(RenderWorker {
                            receive,
                            benchmark,
                            latest: slot,
                            frame_ready: ready,
                            benchmark_submitted,
                            role,
                            active,
                        })
                    })
                    .expect("start Vulkan surface thread");
                entry.insert(RenderTarget {
                    latest,
                    frame_ready,
                    send,
                    thread,
                    detached: None,
                    width: width as u32,
                    height: height as u32,
                    density,
                    visible: initial_visible,
                });
            }
            targets.get_mut(&role).map(|target| {
                if !detached && target.detached.is_some() {
                    shrimply_profiling::increment("Android / Graph workers reused");
                }
                target.detached = detached.then(Instant::now);
                target.width = if detached { 0 } else { width as u32 };
                target.height = if detached { 0 } else { height as u32 };
                target.density = density;
                target.visible = initial_visible;
                target.send.clone()
            })
        };
        if let Some(target_send) = target_send {
            if !detached {
                sync_viewport(
                    &session.input,
                    role,
                    width as u32,
                    height as u32,
                    density,
                    active && initial_visible,
                    false,
                );
                let _ = session.project.try_send(ProjectCommand::Wake);
            }
            let (send, receive) = mpsc::sync_channel(0);
            target_send
                .send(RenderCommand::Surface(
                    window,
                    width as u32,
                    height as u32,
                    density,
                    initial_visible,
                    send,
                ))
                .expect("send native surface");
            receive.recv().expect("wait for native surface release");
            if detached {
                let removed = if role < 2 || role == crate::preview::SCOPE_SURFACE {
                    session
                        .targets
                        .lock()
                        .expect("Android surfaces poisoned")
                        .remove(&role)
                } else {
                    None
                };
                if let Some(target) = removed {
                    target
                        .send
                        .send(RenderCommand::Stop)
                        .expect("stop detached surface");
                    target.thread.join().expect("Vulkan surface thread failed");
                }
                sync_viewport(&session.input, role, 0, 0, density, false, true);
                let _ = session.project.try_send(ProjectCommand::Wake);
            }
        }
        loop {
            let evicted = {
                let mut targets = session.targets.lock().expect("Android surfaces poisoned");
                if targets
                    .values()
                    .filter(|target| target.detached.is_some())
                    .count()
                    <= MAX_IDLE_GRAPH_SURFACES
                {
                    None
                } else {
                    let oldest = targets
                        .iter()
                        .filter_map(|(role, target)| target.detached.map(|at| (*role, at)))
                        .min_by_key(|(_, at)| *at)
                        .expect("idle graph surface")
                        .0;
                    targets.remove(&oldest)
                }
            };
            let Some(target) = evicted else {
                break;
            };
            shrimply_profiling::increment("Android / Graph workers evicted");
            target
                .send
                .send(RenderCommand::Stop)
                .expect("evict idle graph surface");
            target.thread.join().expect("Vulkan surface thread failed");
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_visible(
    _env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
    role: jint,
    visible: jboolean,
) {
    let session = unsafe { session(handle) };
    let role = usize::try_from(role).expect("nonnegative surface role");
    let updated = {
        let mut targets = session.targets.lock().expect("Android surfaces poisoned");
        targets
            .get_mut(&role)
            .filter(|target| target.detached.is_none())
            .map(|target| {
                target.visible = visible;
                target
                    .latest
                    .lock()
                    .expect("Android frame slot poisoned")
                    .visible = Some(visible);
                (
                    target.send.clone(),
                    target.width,
                    target.height,
                    target.density,
                )
            })
    };
    if let Some((send, width, height, density)) = updated {
        let active = session.active.load(Ordering::Acquire);
        sync_viewport(
            &session.input,
            role,
            width,
            height,
            density,
            active && visible,
            false,
        );
        let _ = session.project.try_send(ProjectCommand::Wake);
        let _ = send.try_send(RenderCommand::Wake);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_resize(
    _env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
    role: jint,
    width: jint,
    height: jint,
    coalesce: jboolean,
) {
    assert!(width >= 0 && height >= 0);
    let current = unsafe { session(handle) };
    let role = usize::try_from(role).expect("nonnegative surface role");
    let updated = {
        let mut targets = current.targets.lock().expect("Android surfaces poisoned");
        targets
            .get_mut(&role)
            .filter(|target| target.detached.is_none())
            .map(|target| {
                target.width = width as u32;
                target.height = height as u32;
                (
                    target.send.clone(),
                    target.latest.clone(),
                    target.density,
                    target.visible,
                )
            })
    };
    if let Some((target_send, latest, density, visible)) = updated {
        let active = current.active.load(Ordering::Acquire);
        sync_viewport(
            &current.input,
            role,
            width as u32,
            height as u32,
            density,
            active && visible,
            false,
        );
        let _ = current.project.try_send(ProjectCommand::Wake);
        // Animation frames may arrive before a swapchain can resize. Publish
        // the latest size without making Compose wait for GPU presentation.
        latest.lock().expect("Android frame slot poisoned").resize =
            coalesce.then_some((width as u32, height as u32));
        if coalesce {
            let _ = target_send.try_send(RenderCommand::Wake);
            return;
        }
        let (ack_send, ack_recv) = mpsc::sync_channel(0);
        if target_send
            .send(RenderCommand::Resize(width as u32, height as u32, ack_send))
            .is_ok()
        {
            let _ = ack_recv.recv();
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_active(
    _env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
    active: jboolean,
) {
    let observed = Instant::now();
    let session = unsafe { session(handle) };
    session
        .lifecycle
        .lock()
        .expect("Android lifecycle latch poisoned")
        .observe(active, observed);
    session.active.store(active, Ordering::Release);
    let targets: Vec<_> = session
        .targets
        .lock()
        .expect("Android surfaces poisoned")
        .iter()
        .map(|(&role, target)| {
            (
                role,
                target.send.clone(),
                target.detached.is_none(),
                target.width,
                target.height,
                target.density,
                target.visible,
            )
        })
        .collect();
    for (role, sender, attached, width, height, density, visible) in targets {
        if attached {
            sync_viewport(
                &session.input,
                role,
                width,
                height,
                density,
                active && visible,
                false,
            );
        }
        let (send, receive) = mpsc::sync_channel(0);
        if sender.send(RenderCommand::Active(active, send)).is_ok() {
            let _ = receive.recv();
        }
    }
    let _ = session.project.try_send(ProjectCommand::Wake);
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_frame(
    _env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
) {
    let session = unsafe { session(handle) };
    session.display_frame.store(true, Ordering::Release);
    let _ = session.project.try_send(ProjectCommand::Wake);
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_dragOver<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    handle: jlong,
    payload: JString<'caller>,
    x: jfloat,
    y: jfloat,
    files: jboolean,
) {
    use shrimply_timeline_nori::external_content::ExternalDrop;
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            let point = panko::vec2(x, y);
            if point.is_finite() {
                let payload = payload.try_to_string(env)?;
                let content = if !payload.is_empty() {
                    Some(ExternalDrop::ProjectFile(payload))
                } else {
                    files.then_some(ExternalDrop::NativeFiles)
                };
                let session = unsafe { session(handle) };
                session
                    .input
                    .lock()
                    .expect("Android input queue poisoned")
                    .external_drag = Some((content, point));
                let _ = session.project.try_send(ProjectCommand::Wake);
            }
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeTimeline_recordShortcut<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    key: jint,
    character: jint,
    flags: jint,
) -> JString<'caller> {
    unowned.with_env(|env| -> jni::errors::Result<JString<'caller>> {
        use shrimply_preferences_core::shortcuts::Platform;
        let document = crate::input::android_chord(key, character as u32, flags as u32)
            .map_or_else(|| json!({}), |chord| json!({"chord":chord.to_string(),"label":chord.label(Platform::Android)}));
        env.new_string(document.to_string())
    }).resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_input(
    env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
    role: jint,
    array: jfloatArray,
) -> jboolean {
    unsafe {
        let length = ((**env).v1_1.GetArrayLength)(env, array) as usize;
        assert!(
            length > 0 && length <= MAX_INPUT_VALUES && length.is_multiple_of(INPUT_STRIDE),
            "invalid timeline input batch size"
        );
        let mut values = vec![0.0; length];
        ((**env).v1_1.GetFloatArrayRegion)(env, array, 0, length as jint, values.as_mut_ptr());
        assert!(!((**env).v1_2.ExceptionCheck)(env), "read input array");
        assert!(
            values.iter().all(|value| value.is_finite()),
            "nonfinite timeline input"
        );
        let Some(input) = crate::input::decode(
            &values,
            usize::try_from(role).expect("nonnegative input surface"),
        ) else {
            return false;
        };
        let session = session(handle);
        {
            let mut pending = session.input.lock().expect("Android input queue poisoned");
            // Lifecycle cancellations share the queue but are not user-input samples.
            let input = if let crate::input::Input::Shortcut(chord) = input {
                use shrimply_preferences_core::shortcuts::{Focus, Platform};
                let Some(command) =
                    pending
                        .shortcuts
                        .find_in_focus(Focus::Timeline, Platform::Android, chord)
                else {
                    return false;
                };
                crate::input::key_input(command)
            } else {
                input
            };
            pending.at.get_or_insert_with(Instant::now);
            pending.push(input);
        }
        let _ = session.project.try_send(ProjectCommand::Wake);
        true
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeTimeline_destroy(
    _env: *mut JNIEnv,
    _this: jobject,
    handle: jlong,
) {
    unsafe {
        let mut session = Box::from_raw(handle as *mut Session);
        let targets =
            std::mem::take(&mut *session.targets.lock().expect("Android surfaces poisoned"));
        for target in targets.values() {
            target
                .send
                .send(RenderCommand::Stop)
                .expect("stop rendering");
        }
        for target in targets.into_values() {
            target.thread.join().expect("Vulkan thread failed");
        }
        session
            .project
            .send(ProjectCommand::Stop)
            .expect("stop project");
        session
            .project_thread
            .take()
            .expect("project thread")
            .join()
            .expect("project thread failed");
    }
}
