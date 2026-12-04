use hashbrown::HashMap;
use shrimply_local_ipc::{Listener as WorkerListener, Stream as WorkerStream};
use shrimply_trust_core::Child;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod macos_source_access;

use panko_core::Fraction;
use panko_geometry::{DVec2, math};
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_manim_ir::{BooleanPath, PathBoolean, PathBooleanRequest};
pub use shrimply_manim_ir::{CompiledAnimation, PacketBody, Progress, ProgressStage};
use shrimply_project_document::project::{ManimParameter, ManimParameterValue};

mod cache;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(120);
const COMPILE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const PROGRESS_LOG_INTERVAL: Duration = Duration::from_secs(1);
const PROGRESS_LOG_FRAME_INTERVAL: u64 = 30;
const MAX_IR_PACKET_BYTES: usize = 256 * 1024 * 1024;
static NEXT_SOCKET: AtomicU64 = AtomicU64::new(1);
type SceneCache = HashMap<AssetSnapshot, Result<Vec<String>, String>>;
static SCENE_CACHE: OnceLock<Mutex<SceneCache>> = OnceLock::new();
static COMPILE_GATE: Mutex<()> = Mutex::new(());

struct WorkerHandle {
    child: Child,
    active: bool,
    description: WorkerDescription,
}

struct WorkerDescription {
    source: PathBuf,
    scene: String,
}

struct SocketPath(PathBuf);

impl Drop for SocketPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn check_compile_state(cancelled: &AtomicBool, started: Instant) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Manim compilation was cancelled".to_string());
    }
    if started.elapsed() >= COMPILE_TIMEOUT {
        return Err(format!(
            "Manim compilation exceeded {} minutes",
            COMPILE_TIMEOUT.as_secs() / 60
        ));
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
    let mut offset = 0;
    while offset < bytes.len() {
        check_compile_state(cancelled, started)?;
        match socket.read(&mut bytes[offset..]) {
            Ok(0) => {
                return Err("Manim IR worker disconnected before finishing".to_string());
            }
            Ok(read) => offset += read,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(format!("{description}: {error}")),
        }
    }
    Ok(())
}

fn write_all_cancelled(
    socket: &mut WorkerStream,
    bytes: &[u8],
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<(), String> {
    let mut offset = 0;
    while offset < bytes.len() {
        check_compile_state(cancelled, started)?;
        match socket.write(&bytes[offset..]) {
            Ok(0) => return Err("Manim IR worker disconnected while receiving parameters".into()),
            Ok(written) => offset += written,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(format!("send Manim parameter overrides: {error}")),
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
    let socket = loop {
        check_compile_state(cancelled, started)?;
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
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
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|error| format!("configure Manim worker socket: {error}"))?;
    socket
        .set_write_timeout(Some(Duration::from_millis(100)))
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
        return Err("Manim IR packet exceeds the maximum size".to_string());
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

fn send<T: serde::Serialize>(
    socket: &mut WorkerStream,
    value: &T,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<(), String> {
    let encoded = rmp_serde::to_vec_named(value)
        .map_err(|error| format!("encode Manim worker response: {error}"))?;
    if encoded.len() > MAX_IR_PACKET_BYTES {
        return Err("Manim worker response exceeds the maximum size".to_string());
    }
    write_all_cancelled(
        socket,
        &(encoded.len() as u32).to_be_bytes(),
        cancelled,
        started,
    )?;
    write_all_cancelled(socket, &encoded, cancelled, started)
}

fn path_boolean(request: PathBooleanRequest) -> Result<BooleanPath, String> {
    let operation = match request.operation {
        PathBoolean::Union => math::PathBoolean::Union,
        PathBoolean::Difference => math::PathBoolean::Difference,
        PathBoolean::Intersection => math::PathBoolean::Intersection,
        PathBoolean::Xor => math::PathBoolean::Xor,
    };
    let paths = request
        .paths
        .into_iter()
        .map(|path| {
            path.into_iter()
                .map(|(start, curves)| {
                    (
                        DVec2::from_array(start),
                        curves
                            .into_iter()
                            .map(|curve| curve.map(DVec2::from_array))
                            .collect(),
                    )
                })
                .collect()
        })
        .collect();
    let result = math::path_boolean(paths, request.left_operands, operation)
        .map_err(|error| format!("Manim {error}"))?;
    Ok(result
        .into_iter()
        .map(|(start, curves)| {
            (
                start.to_array(),
                curves
                    .into_iter()
                    .map(|curve| curve.map(DVec2::to_array))
                    .collect(),
            )
        })
        .collect())
}

#[cached::proc_macro::cached]
fn uv_executable() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    {
        let executable =
            std::env::current_exe().map_err(|error| format!("locate bundled uv: {error}"))?;
        if let Some(macos) = executable.parent()
            && macos.file_name().is_some_and(|name| name == "MacOS")
            && let Some(contents) = macos.parent()
            && contents.file_name().is_some_and(|name| name == "Contents")
        {
            return Ok(macos.join("uv"));
        }
    }
    #[cfg(windows)]
    {
        let executable =
            std::env::current_exe().map_err(|error| format!("locate bundled uv: {error}"))?;
        if let Some(directory) = executable.parent() {
            let bundled = directory.join("uv.exe");
            if bundled.is_file() {
                return Ok(bundled);
            }
        }
    }

    Ok(std::env::var_os("UV").unwrap_or_else(|| "uv".into()).into())
}

fn python_command(module: &str) -> Result<(Command, bool), String> {
    #[cfg(target_os = "linux")]
    let installed = std::env::current_exe()
        .map_err(|error| format!("locate installed Manim worker: {error}"))?
        .ancestors()
        .map(|prefix| prefix.join("share/shrimply/crates/media/visual/manim/manim-bridge/python"))
        .find(|project| project.is_dir());
    #[cfg(target_os = "linux")]
    if let Some(project) = installed.as_ref()
        && project.join(".venv/bin/python").is_file()
    {
        // Flatpak prepares dependencies against its SDK during packaging. Run
        // that environment directly: the runtime has no compiler or headers.
        let mut command = Command::new(project.join(".venv/bin/python"));
        command
            .arg(project.join(format!("shrimply_manim/{module}.py")))
            .env("PYTHONDONTWRITEBYTECODE", "1");
        return Ok((command, true));
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("FLATPAK_ID").is_some() {
        return Err("Bundled Manim Python environment is missing".into());
    }
    let executable = uv_executable()?;
    let macos = executable
        .parent()
        .filter(|path| path.file_name().is_some_and(|name| name == "MacOS"));
    let project = macos
        .and_then(Path::parent)
        .map(|contents| contents.join("Resources/manim-worker"))
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("python"));
    #[cfg(windows)]
    let project = executable
        .parent()
        .map(|directory| directory.join("resources/manim-worker"))
        .filter(|project| project.is_dir())
        .unwrap_or(project);
    #[cfg(target_os = "linux")]
    let installed_environment = installed.is_some();
    #[cfg(target_os = "linux")]
    let project = installed.unwrap_or(project);
    let mut command = Command::new(&executable);
    command
        .args(["run", "--python", "3.14", "--project"])
        .arg(&project);
    let environment = std::env::var_os("UV_PROJECT_ENVIRONMENT")
        .map(PathBuf::from)
        .unwrap_or_else(|| project.join(".venv"));
    #[cfg(target_os = "linux")]
    let environment = if installed_environment {
        let environment = match std::env::var_os("UV_PROJECT_ENVIRONMENT") {
            Some(path) => PathBuf::from(path),
            None => shrimply_path_core::cache_directory()?.join("manim"),
        };
        command
            .args(["--frozen", "--no-dev", "--no-editable"])
            .env("UV_PROJECT_ENVIRONMENT", &environment)
            .env("PYTHONDONTWRITEBYTECODE", "1");
        environment
    } else {
        environment
    };
    #[cfg(target_os = "macos")]
    let environment = if macos.is_some() {
        use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask};

        let cache = NSFileManager::defaultManager()
            .URLsForDirectory_inDomains(
                NSSearchPathDirectory::CachesDirectory,
                NSSearchPathDomainMask::UserDomainMask,
            )
            .firstObject()
            .and_then(|url| url.to_file_path())
            .ok_or("could not locate the Manim environment cache")?;
        let environment = cache.join("dev.shrimply.Shrimply/manim");
        command
            .args(["--frozen", "--no-dev", "--no-editable"])
            .env("UV_PROJECT_ENVIRONMENT", &environment)
            .env("PYTHONDONTWRITEBYTECODE", "1");
        environment
    } else {
        environment
    };
    let environment_ready = environment.join("pyvenv.cfg").is_file();
    command
        .arg("python")
        .arg(project.join(format!("shrimply_manim/{module}.py")));
    Ok((command, environment_ready))
}

impl WorkerHandle {
    fn spawn(
        settings: &Settings,
        worker_socket: &Path,
        source: &Path,
    ) -> Result<(Self, bool), String> {
        let source = shrimply_trust_core::require(source)?;
        let source = source.as_path();
        let (mut command, environment_ready) = python_command("ir_worker")?;
        command
            .arg("--socket")
            .arg(worker_socket)
            .arg("--source")
            .arg(source)
            .arg("--scene")
            .arg(&settings.scene)
            .arg("--width")
            .arg(settings.width.to_string())
            .arg("--height")
            .arg(settings.height.to_string())
            .arg("--fps")
            .arg(settings.fps.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let child = Child::spawn(&mut command, Some(source))
            .map_err(|error| format!("start one-shot Manim compiler: {error}"))?;
        let id = child.id();
        tracing::info!(
            worker_id = id,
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
                description: WorkerDescription {
                    source: source.to_path_buf(),
                    scene: settings.scene.clone(),
                },
            },
            environment_ready,
        ))
    }

    fn exit_code(&mut self) -> Result<Option<i32>, String> {
        match self
            .child
            .try_wait()
            .map_err(|error| format!("poll Manim compiler: {error}"))?
        {
            Some(status) => Ok(Some(status.code().unwrap_or(1))),
            None => Ok(None),
        }
    }

    fn stop(&mut self) {
        if self.active {
            let id = self.child.id();
            self.child.terminate();
            let result = self.child.wait();
            self.active = false;
            match result {
                Ok(_) => tracing::debug!(
                    worker_id = id,
                    source = %self.description.source.display(),
                    scene = %self.description.scene,
                    "stopped Manim compiler",
                ),
                Err(error) => tracing::warn!(
                    worker_id = id,
                    source = %self.description.source.display(),
                    scene = %self.description.scene,
                    %error,
                    "could not reap Manim compiler",
                ),
            }
        }
    }

    fn finish(&mut self, cancelled: &AtomicBool) -> Result<(), String> {
        let started = Instant::now();
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err("Manim compilation was cancelled".to_string());
            }
            if let Some(exit_code) = self.exit_code()? {
                self.active = false;
                return if exit_code == 0 {
                    tracing::debug!(
                        worker_id = self.child.id(),
                        source = %self.description.source.display(),
                        scene = %self.description.scene,
                        "Manim compiler exited",
                    );
                    Ok(())
                } else {
                    Err(format!("Manim compiler exited with status {exit_code}"))
                };
            }
            if started.elapsed() >= CONNECT_TIMEOUT {
                return Err("Manim compiler did not exit after finishing".to_string());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.stop();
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
        let mut cache = cache.lock().expect("Manim scene cache poisoned");
        cache.retain(|snapshot, _| snapshot.asset() != source || snapshot == &key);
        if let Some(result) = cache.get(&key) {
            return result.clone();
        }
    }

    #[cfg(target_os = "macos")]
    let _source_access = macos_source_access::RelatedSourceAccess::new(source.path())?;
    key.read()?;
    let (mut command, _) = python_command("scene_discovery")?;
    let output = command
        .arg(source.path())
        .output()
        .map_err(|error| format!("inspect Manim scenes with uv: {error}"));
    let result = output.and_then(|output| {
        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if error.is_empty() {
                format!("Manim scene discovery exited with {}", output.status)
            } else {
                error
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
    cache
        .lock()
        .expect("Manim scene cache poisoned")
        .insert(key, result.clone());
    result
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
        return Err("Manim render dimensions must be positive".to_string());
    }
    let source = settings.source.snapshot()?;
    #[cfg(target_os = "macos")]
    let _source_access = macos_source_access::RelatedSourceAccess::new(source.path())?;
    let cache_key = cache::key(settings, &source)?;
    if let Some(animation) = cache::get(&cache_key)? {
        return Ok(animation);
    }
    let waiting_for_compiler = Instant::now();
    let _compile_guard = loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Manim compilation was cancelled".to_string());
        }
        match COMPILE_GATE.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return Err("Manim compiler lock is poisoned".to_string());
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
    tracing::info!(
        source = %source.path().display(),
        scene = %settings.scene,
        parameters = settings.parameters.len(),
        compiler_queue_ms = waiting_for_compiler.elapsed().as_millis(),
        "Manim compilation started",
    );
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
    send(&mut socket, &settings.parameters, cancelled, started)?;
    let mut builder = shrimply_manim_ir::CompiledAnimationBuilder::new();
    let mut progress_stage = None;
    let mut last_progress_log = Instant::now();
    let mut last_logged_frame = 0;
    let mut streamed_frames = 0;
    let mut last_progress_at = started;
    loop {
        check_compile_state(cancelled, started)?;
        let packet = read_packet(&mut socket, cancelled, started)?;
        if let PacketBody::PathBoolean(request) = packet.body {
            let result = path_boolean(request);
            send(&mut socket, &result, cancelled, started)?;
            continue;
        }
        let finished = matches!(&packet.body, PacketBody::Finished);
        if let PacketBody::Progress(progress) = &packet.body {
            if progress_stage != Some(progress.stage) {
                progress_stage = Some(progress.stage);
                tracing::info!(
                    source = %source.path().display(),
                    scene = %settings.scene,
                    stage = ?progress.stage,
                    frames = progress.completed,
                    elapsed_ms = started.elapsed().as_millis(),
                    "Manim compiler entered stage",
                );
                last_progress_log = Instant::now();
                last_logged_frame = progress.completed;
            } else if progress.stage == ProgressStage::StreamingFrames
                && (progress.completed.saturating_sub(last_logged_frame)
                    >= PROGRESS_LOG_FRAME_INTERVAL
                    || last_progress_log.elapsed() >= PROGRESS_LOG_INTERVAL)
            {
                tracing::info!(
                    source = %source.path().display(),
                    scene = %settings.scene,
                    frames = progress.completed,
                    elapsed_ms = started.elapsed().as_millis(),
                    "Manim frames streaming",
                );
                last_progress_log = Instant::now();
                last_logged_frame = progress.completed;
            }
            streamed_frames = progress.completed;
            last_progress_at = Instant::now();
            on_progress(*progress);
        } else {
            builder.ingest(packet).map_err(|error| error.to_string())?;
        }
        if finished {
            break;
        }
    }
    let final_packet_at = Instant::now();
    child.finish(cancelled)?;
    child.child.check_trust()?;
    let worker_exit_at = Instant::now();
    let animation = builder
        .finish()
        .map(Arc::new)
        .map_err(|error| error.to_string())?;
    let ir_finalized_at = Instant::now();
    source.verify_current()?;
    let verified_at = Instant::now();
    let animation = cache::store(cache_key, animation);
    let cached_at = Instant::now();
    tracing::info!(
        source = %source.path().display(),
        scene = %settings.scene,
        frames = streamed_frames,
        render_is_current = animation.scene().render_is_current,
        final_packet_ms = final_packet_at.duration_since(last_progress_at).as_millis(),
        worker_exit_ms = worker_exit_at.duration_since(final_packet_at).as_millis(),
        ir_finalize_ms = ir_finalized_at.duration_since(worker_exit_at).as_millis(),
        source_verify_ms = verified_at.duration_since(ir_finalized_at).as_millis(),
        cache_store_ms = cached_at.duration_since(verified_at).as_millis(),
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
