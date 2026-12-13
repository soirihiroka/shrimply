use hashbrown::HashMap;
use panko_core::Fraction;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_local_ipc::{Listener as WorkerListener, Stream as WorkerStream};
pub use shrimply_manim_ir::{CompiledAnimation, PacketBody, Progress, ProgressStage};
use shrimply_project_document::project::{ManimParameter, ManimParameterValue};
use shrimply_trust_core::Child;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

mod cache;
#[cfg(target_os = "macos")]
mod macos_source_access;
#[cfg(windows)]
mod windows_uv;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(120);
const COMPILE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const PROGRESS_LOG_INTERVAL: Duration = Duration::from_secs(1);
const PROGRESS_LOG_FRAME_INTERVAL: u64 = 30;
const MAX_IR_PACKET_BYTES: usize = 256 * 1024 * 1024;
static NEXT_SOCKET: AtomicU64 = AtomicU64::new(1);
static SCENE_CACHE: OnceLock<Mutex<HashMap<AssetSnapshot, Vec<String>>>> = OnceLock::new();
static COMPILE_GATE: Mutex<()> = Mutex::new(());

struct SocketPath(PathBuf);
impl Drop for SocketPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn check_compile_state(cancelled: &AtomicBool, started: Instant) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Manim compilation was cancelled".into());
    }
    if started.elapsed() >= COMPILE_TIMEOUT {
        return Err(format!(
            "Manim compilation exceeded {} minutes",
            COMPILE_TIMEOUT.as_secs() / 60
        ));
    }
    Ok(())
}

fn io_all_cancelled(
    total: usize,
    cancelled: &AtomicBool,
    started: Instant,
    eof_error: &str,
    io_context: &str,
    mut step: impl FnMut(usize) -> std::io::Result<usize>,
) -> Result<(), String> {
    let mut offset = 0;
    while offset < total {
        check_compile_state(cancelled, started)?;
        match step(offset) {
            Ok(0) => return Err(eof_error.into()),
            Ok(n) => offset += n,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(format!("{io_context}: {e}")),
        }
    }
    Ok(())
}

fn read_exact_cancelled(
    socket: &mut WorkerStream,
    bytes: &mut [u8],
    cancelled: &AtomicBool,
    started: Instant,
    description: &str,
) -> Result<(), String> {
    io_all_cancelled(
        bytes.len(),
        cancelled,
        started,
        "Manim IR worker disconnected before finishing",
        description,
        |offset| socket.read(&mut bytes[offset..]),
    )
}

fn write_all_cancelled(
    socket: &mut WorkerStream,
    bytes: &[u8],
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<(), String> {
    io_all_cancelled(
        bytes.len(),
        cancelled,
        started,
        "Manim IR worker disconnected while receiving parameters",
        "send Manim parameter overrides",
        |offset| socket.write(&bytes[offset..]),
    )
}

fn accept_worker(
    listener: &WorkerListener,
    child: &mut WorkerHandle,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<WorkerStream, String> {
    let socket = loop {
        check_compile_state(cancelled, started)?;
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if let Some(status) = child.exit_code()? {
                    return Err(format!(
                        "Manim worker exited before connecting with status {status}"
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(format!("accept Manim worker connection: {error}")),
        }
    };
    let timeout = Some(Duration::from_millis(100));
    socket
        .set_read_timeout(timeout)
        .and_then(|()| socket.set_write_timeout(timeout))
        .map_err(|error| format!("configure Manim worker socket: {error}"))?;
    Ok(socket)
}

fn read_packet(
    socket: &mut WorkerStream,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<shrimply_manim_ir::Packet, String> {
    let mut length = [0_u8; 4];
    read_exact_cancelled(
        socket,
        &mut length,
        cancelled,
        started,
        "read Manim IR packet length",
    )?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_IR_PACKET_BYTES {
        return Err("Manim IR packet exceeds the maximum size".into());
    }
    let mut bytes = vec![0; length];
    read_exact_cancelled(
        socket,
        &mut bytes,
        cancelled,
        started,
        "read Manim IR packet",
    )?;
    shrimply_manim_ir::decode_packet(&bytes)
        .map_err(|error| format!("decode Manim compiler packet: {error}"))
}

fn send_parameters(
    socket: &mut WorkerStream,
    parameters: &HashMap<String, ManimParameterValue>,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<(), String> {
    let encoded = rmp_serde::to_vec_named(parameters)
        .map_err(|error| format!("encode Manim parameter overrides: {error}"))?;
    if encoded.len() > MAX_IR_PACKET_BYTES {
        return Err("Manim parameter overrides exceed the maximum size".into());
    }
    write_all_cancelled(
        socket,
        &(encoded.len() as u32).to_be_bytes(),
        cancelled,
        started,
    )?;
    write_all_cancelled(socket, &encoded, cancelled, started)
}

#[cached::proc_macro::cached]
fn uv_executable() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    {
        let executable = std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .map_err(|error| format!("locate bundled uv: {error}"))?;
        if let Some(macos) = executable.parent()
            && macos.file_name().is_some_and(|name| name == "MacOS")
            && macos
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "Contents")
        {
            return Ok(macos.join("uv"));
        }
    }
    if let Some(uv) = std::env::var_os("UV") {
        return Ok(uv.into());
    }
    #[cfg(windows)]
    {
        windows_uv::executable().map_err(|error| format!("prepare uv for Manim: {error}"))
    }
    #[cfg(not(windows))]
    Ok("uv".into())
}

fn python_command(module: &str) -> Result<(Command, bool), String> {
    let executable = uv_executable()?;
    #[cfg(any(target_os = "linux", windows))]
    let app = std::env::current_exe()
        .map_err(|error| format!("locate installed Manim worker: {error}"))?;
    #[cfg(windows)]
    let installed = Some(app.with_file_name("resources/manim-worker")).filter(|p| p.is_dir());
    #[cfg(target_os = "linux")]
    let installed = app
        .ancestors()
        .map(|p| p.join("share/shrimply/editor/crates/media/visual/manim/manim-bridge/python"))
        .find(|p| p.is_dir());
    #[cfg(target_os = "macos")]
    let installed = executable
        .parent()
        .filter(|p| p.file_name().is_some_and(|name| name == "MacOS"))
        .and_then(Path::parent)
        .map(|contents| contents.join("Resources/manim-worker"));
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let installed: Option<PathBuf> = None;

    #[cfg(target_os = "linux")]
    let flatpak = std::env::var_os("FLATPAK_ID").is_some();
    #[cfg(target_os = "linux")]
    let python = if flatpak {
        if installed.is_none() {
            return Err("Bundled Manim worker is missing".into());
        }
        "/usr/bin/python3.14"
    } else {
        "3.14"
    };
    #[cfg(not(target_os = "linux"))]
    let python = "3.14";

    let installed_environment = installed.is_some();
    let project = installed.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("python"));
    let mut command = Command::new(&executable);
    command
        .args(["run", "--python", python, "--project"])
        .arg(&project);
    #[cfg(target_os = "linux")]
    if flatpak {
        command.args([
            "--no-python-downloads",
            "--no-build-package",
            "manimpango",
            "--no-build-package",
            "skia-pathops",
        ]);
    }
    let mut environment = std::env::var_os("UV_PROJECT_ENVIRONMENT").map(PathBuf::from);
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    if installed_environment {
        #[cfg(any(target_os = "linux", windows))]
        let env_path = match environment {
            Some(path) => path,
            None => shrimply_path_core::cache_directory()?.join("manim"),
        };
        #[cfg(target_os = "macos")]
        let env_path = {
            use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask};
            NSFileManager::defaultManager()
                .URLsForDirectory_inDomains(
                    NSSearchPathDirectory::CachesDirectory,
                    NSSearchPathDomainMask::UserDomainMask,
                )
                .firstObject()
                .and_then(|url| url.to_file_path())
                .ok_or("could not locate the Manim environment cache")?
                .join("dev.shrimply.Shrimply/manim")
        };
        command
            .args(["--frozen", "--no-dev", "--no-editable"])
            .env("UV_PROJECT_ENVIRONMENT", &env_path)
            .env("PYTHONDONTWRITEBYTECODE", "1");
        environment = Some(env_path);
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let _ = installed_environment;

    let environment = environment.unwrap_or_else(|| project.join(".venv"));
    let environment_ready = environment.join("pyvenv.cfg").is_file();
    command
        .arg("python")
        .arg(project.join(format!("shrimply_manim/{module}.py")));
    Ok((command, environment_ready))
}

struct WorkerHandle {
    child: Child,
    active: bool,
    source: PathBuf,
    scene: String,
}

impl WorkerHandle {
    fn spawn(settings: &Settings, socket: &Path, source: &Path) -> Result<(Self, bool), String> {
        let source = shrimply_trust_core::require(source)?;
        let (mut command, environment_ready) = python_command("ir_worker")?;
        command
            .arg("--socket")
            .arg(socket)
            .arg("--source")
            .arg(&source)
            .args([
                "--scene",
                &settings.scene,
                "--width",
                &settings.width.to_string(),
                "--height",
                &settings.height.to_string(),
                "--fps",
                &settings.fps.to_string(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let child = Child::spawn(&mut command, Some(&source))
            .map_err(|error| format!("start one-shot Manim compiler: {error}"))?;
        tracing::info!(
            worker_id = child.id(),
            source = %source.display(),
            scene = %settings.scene,
            width = settings.width,
            height = settings.height,
            fps = %settings.fps,
            "spawned Manim compiler",
        );
        Ok((
            Self {
                child,
                active: true,
                source,
                scene: settings.scene.clone(),
            },
            environment_ready,
        ))
    }

    fn exit_code(&mut self) -> Result<Option<i32>, String> {
        Ok(self
            .child
            .try_wait()
            .map_err(|error| format!("poll Manim compiler: {error}"))?
            .map(|status| status.code().unwrap_or(1)))
    }

    fn finish(&mut self, cancelled: &AtomicBool) -> Result<(), String> {
        let started = Instant::now();
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err("Manim compilation was cancelled".into());
            }
            if let Some(code) = self.exit_code()? {
                self.active = false;
                return if code == 0 {
                    Ok(())
                } else {
                    Err(format!("Manim compiler exited with status {code}"))
                };
            }
            if started.elapsed() >= CONNECT_TIMEOUT {
                return Err("Manim compiler did not exit after finishing".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        if self.active {
            let id = self.child.id();
            self.child.terminate();
            self.active = false;
            if let Err(error) = self.child.wait() {
                tracing::warn!(
                    worker_id = id,
                    source = %self.source.display(),
                    scene = %self.scene,
                    %error,
                    "could not reap Manim compiler",
                );
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub source: Asset,
    pub scene: String,
    pub width: u32,
    pub height: u32,
    pub fps: Fraction,
    pub parameters: HashMap<String, ManimParameterValue>,
}

pub fn discover_scenes(source: &Asset) -> Result<Vec<String>, String> {
    let key = source.snapshot()?;
    let cache = SCENE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let mut guard = cache.lock().expect("Manim scene cache poisoned");
        guard.retain(|snapshot, _| snapshot.asset() != source || snapshot == &key);
        if let Some(scenes) = guard.get(&key) {
            return Ok(scenes.clone());
        }
    }
    #[cfg(target_os = "macos")]
    let _source_access = macos_source_access::RelatedSourceAccess::new(source.path())?;
    key.read()?;
    let (mut command, _) = python_command("scene_discovery")?;
    let result = command
        .arg(source.path())
        .output()
        .map_err(|error| format!("inspect Manim scenes with uv: {error}"))
        .and_then(|output| {
            if !output.status.success() {
                let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    format!("Manim scene discovery exited with {}", output.status)
                } else {
                    err
                });
            }
            let scenes: Vec<String> = rmp_serde::from_slice(&output.stdout)
                .map_err(|error| format!("decode Manim scene list: {error}"))?;
            if scenes.is_empty() {
                return Err(format!("{} defines no Manim Scene", source.display()));
            }
            Ok(scenes)
        });
    key.verify_current()?;
    let scenes = result?;
    cache
        .lock()
        .expect("Manim scene cache poisoned")
        .insert(key, scenes.clone());
    Ok(scenes)
}

pub fn invalidate_ir_cache(source: &Asset) -> Result<(), String> {
    if let Some(cache) = SCENE_CACHE.get() {
        cache
            .lock()
            .expect("Manim scene cache poisoned")
            .retain(|snapshot, _| snapshot.asset() != source);
    }
    cache::invalidate(source);
    Ok(())
}

pub fn compile(
    settings: &Settings,
    cancelled: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> Result<Arc<CompiledAnimation>, String> {
    shrimply_trust_core::require(settings.source.path())?;
    if settings.width == 0 || settings.height == 0 {
        return Err("Manim render dimensions must be positive".into());
    }
    let source = settings.source.snapshot()?;
    #[cfg(target_os = "macos")]
    let _source_access = macos_source_access::RelatedSourceAccess::new(source.path())?;
    let cache_key = cache::key(settings, &source)?;
    if let Some(animation) = cache::get(&cache_key)? {
        return Ok(animation);
    }
    let _compile_guard = loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Manim compilation was cancelled".into());
        }
        match COMPILE_GATE.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return Err("Manim compiler lock is poisoned".into());
            }
        }
    };
    if let Some(animation) = cache::get(&cache_key)? {
        return Ok(animation);
    }
    source.read()?;
    let socket_path = std::env::temp_dir().join(format!(
        "shrimply-manim-ir-{}-{}.sock",
        std::process::id(),
        NEXT_SOCKET.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_file(&socket_path);
    let listener = WorkerListener::bind(&socket_path)
        .map_err(|error| format!("create Manim IR worker socket: {error}"))?;
    let _socket_path = SocketPath(socket_path.clone());
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("configure Manim IR listener: {error}"))?;
    let started = Instant::now();
    let (mut child, environment_ready) =
        WorkerHandle::spawn(settings, &socket_path, source.path())?;
    if !environment_ready {
        on_progress(Progress {
            stage: ProgressStage::PreparingEnvironment,
            completed: 0,
            total: 0,
        });
    }
    let mut socket = accept_worker(&listener, &mut child, cancelled, started)?;
    drop(listener);
    send_parameters(&mut socket, &settings.parameters, cancelled, started)?;

    let mut builder = shrimply_manim_ir::CompiledAnimationBuilder::new();
    let mut progress_stage = None;
    let mut last_progress_log = Instant::now();
    let mut last_logged_frame = 0;
    loop {
        check_compile_state(cancelled, started)?;
        let packet = read_packet(&mut socket, cancelled, started)?;
        let finished = matches!(&packet.body, PacketBody::Finished);
        if let PacketBody::Progress(progress) = &packet.body {
            let stage_changed = progress_stage != Some(progress.stage);
            let frame_milestone = progress.stage == ProgressStage::StreamingFrames
                && (progress.completed.saturating_sub(last_logged_frame)
                    >= PROGRESS_LOG_FRAME_INTERVAL
                    || last_progress_log.elapsed() >= PROGRESS_LOG_INTERVAL);
            if stage_changed || frame_milestone {
                progress_stage = Some(progress.stage);
                last_progress_log = Instant::now();
                last_logged_frame = progress.completed;
                tracing::info!(
                    source = %source.path().display(),
                    scene = %settings.scene,
                    stage = ?progress.stage,
                    frames = progress.completed,
                    elapsed_ms = started.elapsed().as_millis(),
                    "Manim compilation progress",
                );
            }
            on_progress(*progress);
        } else {
            builder.ingest(packet).map_err(|error| error.to_string())?;
        }
        if finished {
            break;
        }
    }
    child.finish(cancelled)?;
    child.child.check_trust()?;
    let animation = builder.finish().map(Arc::new).map_err(|e| e.to_string())?;
    source.verify_current()?;
    let animation = cache::store(cache_key, animation);
    tracing::info!(
        source = %source.path().display(),
        scene = %settings.scene,
        render_is_current = animation.scene().render_is_current,
        elapsed_ms = started.elapsed().as_millis(),
        "Manim compilation finished",
    );
    Ok(animation)
}

pub fn compile_uncancelled(
    settings: &Settings,
    on_progress: impl FnMut(Progress),
) -> Result<Arc<CompiledAnimation>, String> {
    compile(settings, &AtomicBool::new(false), on_progress)
}

pub fn reflected_parameters(animation: &CompiledAnimation) -> Result<Vec<ManimParameter>, String> {
    rmp_serde::from_slice(&animation.scene().parameters)
        .map_err(|error| format!("decode reflected Manim parameters: {error}"))
}
