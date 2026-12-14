use hashbrown::HashMap;
use panko_core::Fraction;
use shrimply_asset::Asset;
use shrimply_local_ipc::{Listener as WorkerListener, Stream as WorkerStream};
pub use shrimply_manim_ir::{CompiledAnimation, PacketBody, Progress, ProgressStage};
use shrimply_project_document::project::{ManimParameter, ManimParameterValue};
use shrimply_trust_core::Child;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

mod cache;
#[cfg(target_os = "macos")]
mod macos_source_access;
#[cfg(windows)]
mod windows_uv;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(120);
const COMPILE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
const PROGRESS_LOG_INTERVAL: Duration = Duration::from_secs(1);
const PROGRESS_LOG_FRAME_INTERVAL: u64 = 30;
const MAX_IR_PACKET_BYTES: usize = 256 * 1024 * 1024;
static NEXT_SOCKET: AtomicU64 = AtomicU64::new(1);
static COMPILE_GATE: Mutex<()> = Mutex::new(());

struct SocketPath(PathBuf);
impl Drop for SocketPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn check_compile_timeout(started: Instant) -> Result<(), String> {
    if started.elapsed() >= COMPILE_TIMEOUT {
        return Err(format!(
            "Manim compilation exceeded {} minutes",
            COMPILE_TIMEOUT.as_secs() / 60
        ));
    }
    Ok(())
}

fn check_compile_state(cancelled: &AtomicBool, started: Instant) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Manim compilation was cancelled".into());
    }
    check_compile_timeout(started)
}

fn poll_until_cancelled<T>(
    cancelled: &AtomicBool,
    mut step: impl FnMut() -> Result<Option<T>, String>,
) -> Result<T, String> {
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Manim compilation was cancelled".into());
        }
        if let Some(value) = step()? {
            return Ok(value);
        }
        thread::sleep(POLL_INTERVAL);
    }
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

fn accept_worker(
    listener: &WorkerListener,
    child: &mut WorkerHandle,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<WorkerStream, String> {
    let socket = poll_until_cancelled(cancelled, || {
        check_compile_timeout(started)?;
        match listener.accept() {
            Ok((socket, _)) => Ok(Some(socket)),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if let Some(status) = child.exit_code()? {
                    return Err(format!(
                        "Manim worker exited before connecting with status {status}"
                    ));
                }
                Ok(None)
            }
            Err(error) => Err(format!("accept Manim worker connection: {error}")),
        }
    })?;
    let timeout = Some(Duration::from_millis(100));
    socket
        .set_read_timeout(timeout)
        .and_then(|()| socket.set_write_timeout(timeout))
        .map_err(|error| format!("configure Manim worker socket: {error}"))?;
    Ok(socket)
}

fn read_packet(
    socket: &mut WorkerStream,
    buffer: &mut Vec<u8>,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<shrimply_manim_ir::Packet, String> {
    let mut read_exact = |bytes: &mut [u8], context: &str| {
        io_all_cancelled(
            bytes.len(),
            cancelled,
            started,
            "Manim IR worker disconnected before finishing",
            context,
            |offset| socket.read(&mut bytes[offset..]),
        )
    };
    let mut length = [0_u8; 4];
    read_exact(&mut length, "read Manim IR packet length")?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_IR_PACKET_BYTES {
        return Err("Manim IR packet exceeds the maximum size".into());
    }
    buffer.resize(length, 0);
    read_exact(buffer, "read Manim IR packet")?;
    shrimply_manim_ir::decode_packet(buffer)
}

fn send_parameters(
    socket: &mut WorkerStream,
    parameters: &HashMap<String, ManimParameterValue>,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<(), String> {
    let mut frame = vec![0_u8; 4];
    rmp_serde::encode::write_named(&mut frame, parameters)
        .map_err(|error| format!("encode Manim parameter overrides: {error}"))?;
    let payload_len = frame.len() - 4;
    if payload_len > MAX_IR_PACKET_BYTES {
        return Err("Manim parameter overrides exceed the maximum size".into());
    }
    frame[..4].copy_from_slice(&(payload_len as u32).to_be_bytes());
    io_all_cancelled(
        frame.len(),
        cancelled,
        started,
        "Manim IR worker disconnected while receiving parameters",
        "send Manim parameter overrides",
        |offset| socket.write(&frame[offset..]),
    )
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

fn installed_worker_dir(_executable: &Path) -> Result<Option<PathBuf>, String> {
    #[cfg(any(target_os = "linux", windows))]
    {
        let app = std::env::current_exe()
            .map_err(|error| format!("locate installed Manim worker: {error}"))?;
        #[cfg(windows)]
        return Ok(Some(app.with_file_name("resources/manim-worker")).filter(|p| p.is_dir()));
        #[cfg(target_os = "linux")]
        return Ok(app
            .ancestors()
            .map(|p| p.join("share/shrimply/editor/crates/media/visual/manim/manim-bridge/python"))
            .find(|p| p.is_dir()));
    }
    #[cfg(target_os = "macos")]
    {
        Ok(_executable
            .parent()
            .filter(|p| p.file_name().is_some_and(|name| name == "MacOS"))
            .and_then(Path::parent)
            .map(|contents| contents.join("Resources/manim-worker")))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    Ok(None)
}

fn installed_environment_path() -> Result<PathBuf, String> {
    #[cfg(any(target_os = "linux", windows))]
    {
        match std::env::var_os("UV_PROJECT_ENVIRONMENT") {
            Some(path) => Ok(path.into()),
            None => Ok(shrimply_path_core::cache_directory()?.join("manim")),
        }
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask};
        Ok(NSFileManager::defaultManager()
            .URLsForDirectory_inDomains(
                NSSearchPathDirectory::CachesDirectory,
                NSSearchPathDomainMask::UserDomainMask,
            )
            .firstObject()
            .and_then(|url| url.to_file_path())
            .ok_or("could not locate the Manim environment cache")?
            .join("dev.shrimply.Shrimply/manim"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    Err("installed Manim worker is unsupported on this platform".into())
}

fn python_command(module: &str) -> Result<(Command, bool), String> {
    let executable = uv_executable()?;
    let installed = installed_worker_dir(&executable)?;
    let flatpak = cfg!(target_os = "linux") && std::env::var_os("FLATPAK_ID").is_some();
    if flatpak && installed.is_none() {
        return Err("Bundled Manim worker is missing".into());
    }
    let is_installed = installed.is_some();
    let project = installed.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("python"));
    let mut command = Command::new(&executable);
    command.env(
        "SHRIMPLY_EXECUTABLE",
        std::env::current_exe().map_err(|e| e.to_string())?,
    );
    command
        .args([
            "run",
            "--python",
            if flatpak {
                "/usr/bin/python3.14"
            } else {
                "3.14"
            },
            "--project",
        ])
        .arg(&project);
    if flatpak {
        command.args([
            "--no-python-downloads",
            "--no-build-package",
            "skia-pathops",
        ]);
    }
    let environment = if is_installed {
        let env_path = installed_environment_path()?;
        command
            .args(["--frozen", "--no-dev", "--no-editable"])
            .env("UV_PROJECT_ENVIRONMENT", &env_path)
            .env("PYTHONDONTWRITEBYTECODE", "1");
        env_path
    } else {
        std::env::var_os("UV_PROJECT_ENVIRONMENT")
            .map(PathBuf::from)
            .unwrap_or_else(|| project.join(".venv"))
    };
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
    fn spawn(settings: &Settings, socket: &Path, source: PathBuf) -> Result<(Self, bool), String> {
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
        let code = poll_until_cancelled(cancelled, || {
            if let Some(code) = self.exit_code()? {
                return Ok(Some(code));
            }
            if started.elapsed() >= CONNECT_TIMEOUT {
                return Err("Manim compiler did not exit after finishing".into());
            }
            Ok(None)
        })?;
        self.active = false;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("Manim compiler exited with status {code}"))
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
    if let Some(scenes) = cache::SCENES.get(&key) {
        return Ok(scenes);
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
    Ok(cache::SCENES.store(key, result?))
}

pub fn invalidate_ir_cache(source: &Asset) -> Result<(), String> {
    cache::SCENES.invalidate(source);
    cache::ANIMATIONS.invalidate(source);
    Ok(())
}

pub fn compile(
    settings: &Settings,
    cancelled: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> Result<Arc<CompiledAnimation>, String> {
    let trusted_source = shrimply_trust_core::require(settings.source.path())?;
    if settings.width == 0 || settings.height == 0 {
        return Err("Manim render dimensions must be positive".into());
    }
    let source = settings.source.snapshot()?;
    #[cfg(target_os = "macos")]
    let _source_access = macos_source_access::RelatedSourceAccess::new(source.path())?;
    let cache_key = cache::ManimAnimationKey::new(settings, &source)?;
    if let Some(animation) = cache::ANIMATIONS.get_verified(&cache_key)? {
        return Ok(animation);
    }
    let _compile_guard = poll_until_cancelled(cancelled, || match COMPILE_GATE.try_lock() {
        Ok(guard) => Ok(Some(guard)),
        Err(std::sync::TryLockError::WouldBlock) => Ok(None),
        Err(std::sync::TryLockError::Poisoned(_)) => Err("Manim compiler lock is poisoned".into()),
    })?;
    if let Some(animation) = cache::ANIMATIONS.get_verified(&cache_key)? {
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
        WorkerHandle::spawn(settings, &socket_path, trusted_source)?;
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

    let mut builder = shrimply_manim_ir::CompiledAnimationBuilder::default();
    let mut packet_buffer = Vec::new();
    let mut progress_stage = None;
    let mut last_progress_log = Instant::now();
    let mut last_logged_frame = 0;
    loop {
        check_compile_state(cancelled, started)?;
        let packet = read_packet(&mut socket, &mut packet_buffer, cancelled, started)?;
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
            builder.ingest(packet)?;
        }
        if finished {
            break;
        }
    }
    child.finish(cancelled)?;
    child.child.check_trust()?;
    let animation = Arc::new(builder.finish()?);
    source.verify_current()?;
    let animation = cache::ANIMATIONS.store(cache_key, animation);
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
