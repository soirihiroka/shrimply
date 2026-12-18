mod http;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

use http::{LoopbackServer, MAX_FRAME_BYTES};
use panko_core::Fraction;
use serde::{Deserialize, Serialize};
use shrimply_trust_core::Child;

const PROBE_TIMEOUT: Duration = Duration::from_secs(25);
const VITE_START_TIMEOUT: Duration = Duration::from_secs(45);
const BROWSER_READY_TIMEOUT: Duration = Duration::from_secs(60);
const RENDER_TIMEOUT: Duration = Duration::from_secs(120);
const WORKER_SCRIPT: &str = include_str!("worker.mjs");
const HARNESS_SCRIPT: &str = include_str!("harness.mjs");

pub const SUPPORTED: bool = !cfg!(target_os = "android");

static CHROME_BINARY: LazyLock<RwLock<Option<PathBuf>>> = LazyLock::new(RwLock::default);
static METADATA_CACHE: LazyLock<Mutex<HashMap<DiscoveryKey, Metadata>>> =
    LazyLock::new(Mutex::default);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct FileStamp {
    path: PathBuf,
    modified: Option<SystemTime>,
    size: u64,
}

impl FileStamp {
    fn of(path: &Path) -> Self {
        let meta = path.metadata().ok();
        Self {
            path: path.to_path_buf(),
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            size: meta.as_ref().map_or(0, fs::Metadata::len),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct DiscoveryKey {
    binary: FileStamp,
    project: FileStamp,
}

pub fn require_support() -> Result<(), String> {
    if SUPPORTED {
        Ok(())
    } else {
        Err(shrimply_i18n::text("Motion Canvas is not supported on Android").into_owned())
    }
}

pub fn set_binary(binary: Option<PathBuf>) {
    *CHROME_BINARY.write().expect("Chrome binary lock poisoned") = binary;
}

pub fn binary() -> Option<PathBuf> {
    CHROME_BINARY
        .read()
        .expect("Chrome binary lock poisoned")
        .clone()
}

pub fn default_binary() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ]
    } else if cfg!(windows) {
        &[
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        ]
    } else {
        &[
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/brave-browser",
        ]
    };
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

pub fn canonical_binary(path: &Path) -> Result<PathBuf, String> {
    File::open(path).map_err(|error| format!("open browser binary: {error}"))?;
    path.canonicalize()
        .map_err(|error| format!("resolve browser binary: {error}"))
}

fn is_motion_canvas_package_json(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    text.contains("@motion-canvas/core") || text.contains("@motion-canvas/vite-plugin")
}

fn find_project_root(path: &Path) -> Option<PathBuf> {
    let start = if path.is_dir() { path } else { path.parent()? };
    let mut current = Some(start);
    for _ in 0..5 {
        let dir = current?;
        let pkg = dir.join("package.json");
        if pkg.is_file() && is_motion_canvas_package_json(&pkg) {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

fn is_text_script(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut sample = [0_u8; 512];
    let Ok(read) = file.read(&mut sample) else {
        return false;
    };
    if read == 0 {
        return false;
    }
    let slice = &sample[..read];
    // Reject MPEG-TS transport streams (0x47 sync byte) and binary files.
    if slice[0] == 0x47 || slice.contains(&0) {
        return false;
    }
    std::str::from_utf8(slice).is_ok()
}

pub fn is_project_file(path: &Path) -> bool {
    if !SUPPORTED || !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if lower == "package.json" {
        return is_motion_canvas_package_json(path);
    }
    if matches!(
        lower.as_str(),
        "vite.config.ts" | "vite.config.js" | "vite.config.mts" | "vite.config.mjs"
    ) {
        return find_project_root(path).is_some();
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !matches!(
        ext.to_ascii_lowercase().as_str(),
        "ts" | "js" | "mts" | "mjs"
    ) {
        return false;
    }
    if !is_text_script(path) || find_project_root(path).is_none() {
        return false;
    }
    if lower.starts_with("project.") {
        return true;
    }
    fs::read_to_string(path)
        .map(|text| text.contains("makeProject"))
        .unwrap_or(false)
}

struct ResolvedProject {
    root: PathBuf,
    entry_rel: String,
}

fn parse_vite_project_entry(root: &Path) -> Option<PathBuf> {
    for config_name in [
        "vite.config.ts",
        "vite.config.js",
        "vite.config.mts",
        "vite.config.mjs",
    ] {
        let config_path = root.join(config_name);
        let Ok(text) = fs::read_to_string(&config_path) else {
            continue;
        };
        let Some(pos) = text.find("project") else {
            continue;
        };
        let rest = &text[pos + "project".len()..];
        let Some(colon) = rest.find(':') else {
            continue;
        };
        let after = rest[colon + 1..].trim_start();
        let after = after.strip_prefix('[').unwrap_or(after).trim_start();
        let quote = after.bytes().next()?;
        if quote != b'\'' && quote != b'"' {
            continue;
        }
        let body = &after[1..];
        let end = body.find(quote as char)?;
        let candidate = root.join(&body[..end]);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn resolve_project(path: &Path) -> Result<ResolvedProject, String> {
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("resolve Motion Canvas file {}: {error}", path.display()))?;
    let root = find_project_root(&canonical).ok_or_else(|| {
        format!(
            "{} is not inside a Motion Canvas project (missing package.json with @motion-canvas/core)",
            path.display()
        )
    })?;
    let file_name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let entry_path = if file_name == "package.json" || file_name.starts_with("vite.config.") {
        parse_vite_project_entry(&root)
            .or_else(|| {
                [
                    "src/project.ts",
                    "src/project.js",
                    "src/project.mts",
                    "src/project.mjs",
                ]
                .into_iter()
                .map(|rel| root.join(rel))
                .find(|p| p.is_file())
            })
            .ok_or_else(|| {
                format!(
                    "Could not locate src/project.ts in Motion Canvas project {}",
                    root.display()
                )
            })?
    } else {
        canonical
    };
    let rel = entry_path.strip_prefix(&root).map_err(|_| {
        format!(
            "Motion Canvas entry {} is outside project root {}",
            entry_path.display(),
            root.display()
        )
    })?;
    let entry_rel = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    Ok(ResolvedProject { root, entry_rel })
}

#[derive(Clone, Debug, Deserialize)]
pub struct Metadata {
    pub scenes: Vec<SceneMetadata>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SceneMetadata {
    pub name: String,
    pub frame_count: u64,
    pub fps_numerator: u64,
    pub fps_denominator: u64,
}

impl SceneMetadata {
    pub fn duration(&self) -> Fraction {
        let frames = self.frame_count.max(1);
        Fraction::new(
            frames.saturating_mul(self.fps_denominator.max(1)),
            self.fps_numerator.max(1),
        )
    }
}

pub struct RenderedFrame {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub struct RenderRequest<'a> {
    pub scene: &'a str,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub downsample: u32,
    pub time: Fraction,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum WireRequest<'a> {
    Render {
        scene: &'a str,
        canvas_width: u32,
        canvas_height: u32,
        downsample: u32,
        time_numerator: u64,
        time_denominator: u64,
    },
    Shutdown,
}

#[derive(Deserialize)]
struct ReadyUrl {
    url: String,
}

#[derive(Deserialize)]
struct ErrorPayload {
    message: String,
}

fn host_command(program: &Path, args: &[OsString]) -> Command {
    #[cfg(target_os = "linux")]
    if std::env::var_os("FLATPAK_ID").is_some() && !program.starts_with("/app") {
        let mut command = Command::new("flatpak-spawn");
        command.arg("--host").arg("--").arg(program).args(args);
        return command;
    }
    let mut command = Command::new(program);
    command.args(args);
    command
}

fn find_node_binary() -> Result<PathBuf, String> {
    if let Some(env_node) = std::env::var_os("NODE") {
        let path = PathBuf::from(env_node);
        if path.is_file() {
            return Ok(path);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        let names: &[&str] = if cfg!(windows) {
            &["node.exe", "bun.exe"]
        } else {
            &["node", "bun"]
        };
        for dir in std::env::split_paths(&paths) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    for candidate in ["/opt/homebrew/bin/node", "/usr/local/bin/node"] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err("Could not find Node.js (`node`) on PATH to run Motion Canvas Vite server".into())
}

fn browser_command(binary: &Path, profile_dir: &Path, url: &str) -> Command {
    let is_firefox = binary
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().contains("firefox"));
    let mut args = Vec::<OsString>::new();
    if is_firefox {
        args.push("--headless".into());
        args.push("-profile".into());
        args.push(profile_dir.as_os_str().to_owned());
        args.push("--no-remote".into());
        args.push(url.into());
    } else {
        args.push("--headless=new".into());
        args.push(format!("--user-data-dir={}", profile_dir.display()).into());
        args.push("--no-first-run".into());
        args.push("--no-default-browser-check".into());
        args.push("--disable-extensions".into());
        args.push("--disable-background-networking".into());
        args.push("--disable-sync".into());
        args.push("--mute-audio".into());
        args.push("--autoplay-policy=no-user-gesture-required".into());
        args.push("--hide-scrollbars".into());
        args.push(url.into());
    }
    host_command(binary, &args)
}

pub fn probe(binary: &Path) -> Result<(), String> {
    require_support()?;
    if !binary.is_file() {
        return Err(format!(
            "Browser binary does not exist: {}",
            binary.display()
        ));
    }
    let mut server = LoopbackServer::bind()?;
    let profile_dir = tempfile::Builder::new()
        .prefix("shrimply-mc-probe-")
        .tempdir()
        .map_err(|error| format!("create browser probe profile: {error}"))?;
    let stderr_file = tempfile::Builder::new()
        .prefix("shrimply-mc-probe-stderr-")
        .tempfile()
        .map_err(|error| format!("create browser probe stderr capture: {error}"))?;
    let probe_url = format!("{}/probe?token={}", server.base_url(), server.token());
    let mut command = browser_command(binary, profile_dir.path(), &probe_url);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(
        stderr_file
            .reopen()
            .map_err(|error| format!("capture browser probe stderr: {error}"))?,
    );
    let mut browser =
        Child::spawn(&mut command, None).map_err(|error| format!("start browser: {error}"))?;
    let token = server.token().to_owned();
    let result = (|| -> Result<(), String> {
        let mut ok = false;
        while !ok {
            let (req, resp) = server.next_request(PROBE_TIMEOUT, || {
                if let Some(status) = browser
                    .try_wait()
                    .map_err(|error| format!("poll browser probe: {error}"))?
                {
                    return Err(with_worker_output(
                        format!("Browser exited before responding to probe: {status}"),
                        &stderr_file,
                    ));
                }
                Ok(())
            })?;
            match (req.method.as_str(), req.path.as_str()) {
                ("GET", "/probe") => {
                    let html = format!(
                        "<!doctype html><html><body><script>\
                         fetch('/probe-ok?token={token}', {{ method: 'POST' }});\
                         </script></body></html>"
                    );
                    let stream = resp.send_html("200 OK", &html)?;
                    server.recycle(stream);
                }
                ("POST", "/probe-ok") => {
                    let _ = resp.send_empty("204 No Content");
                    ok = true;
                }
                _ => {
                    let stream = resp.send_empty("404 Not Found")?;
                    server.recycle(stream);
                }
            }
        }
        Ok(())
    })();
    browser.terminate();
    result.map_err(|error| with_worker_output(error, &stderr_file))
}

pub fn file_duration(path: &Path) -> Result<Fraction, String> {
    let binary = binary().ok_or("Choose a compatible Chrome or Chromium binary in Preferences")?;
    let metadata = discover(&binary, path)?;
    let scene = metadata
        .scenes
        .first()
        .ok_or_else(|| format!("Motion Canvas project {} has no scenes", path.display()))?;
    Ok(scene.duration())
}

fn metadata_cache() -> std::sync::MutexGuard<'static, HashMap<DiscoveryKey, Metadata>> {
    METADATA_CACHE
        .lock()
        .expect("Motion Canvas metadata cache poisoned")
}

pub fn discover(binary: &Path, project: &Path) -> Result<Metadata, String> {
    let project = shrimply_trust_core::require(project)?;
    let project = project.as_path();
    let key = DiscoveryKey {
        binary: FileStamp::of(binary),
        project: FileStamp::of(project),
    };
    if let Some(metadata) = metadata_cache().get(&key).cloned() {
        return Ok(metadata);
    }
    let mut session = Session::open(binary, project)?;
    let metadata = session.metadata.clone();
    session.shutdown();
    let mut cache = metadata_cache();
    cache.retain(|cached, _| cached.binary.path != binary || cached.project.path != project);
    cache.insert(key, metadata.clone());
    Ok(metadata)
}

pub fn invalidate_metadata(project: &Path) {
    metadata_cache().retain(|key, _| key.project.path != project);
}

pub struct Session {
    vite: Child,
    browser: Child,
    server: LoopbackServer,
    _temp_dir: tempfile::TempDir,
    vite_stderr: tempfile::NamedTempFile,
    browser_stderr: tempfile::NamedTempFile,
    metadata: Metadata,
}

impl Session {
    pub fn open(binary: &Path, project_file: &Path) -> Result<Self, String> {
        require_support()?;
        let project_file = shrimply_trust_core::require(project_file)?;
        if !binary.is_file() {
            return Err(format!(
                "Browser binary does not exist: {}",
                binary.display()
            ));
        }
        let resolved = resolve_project(&project_file)?;
        let node = find_node_binary()?;
        let mut server = LoopbackServer::bind()?;

        let temp_dir = tempfile::Builder::new()
            .prefix("shrimply-motion-canvas-")
            .tempdir()
            .map_err(|error| format!("create Motion Canvas temp directory: {error}"))?;
        let worker_path = temp_dir.path().join("worker.mjs");
        let harness_path = temp_dir.path().join("harness.mjs");
        let ready_file = temp_dir.path().join("vite-ready.json");
        let profile_dir = temp_dir.path().join("browser-profile");
        fs::create_dir_all(&profile_dir)
            .map_err(|error| format!("create browser profile directory: {error}"))?;
        fs::write(&worker_path, WORKER_SCRIPT)
            .map_err(|error| format!("write Motion Canvas worker script: {error}"))?;
        fs::write(&harness_path, HARNESS_SCRIPT)
            .map_err(|error| format!("write Motion Canvas harness script: {error}"))?;

        let vite_stderr = tempfile::Builder::new()
            .prefix("shrimply-mc-vite-stderr-")
            .tempfile()
            .map_err(|error| format!("create Vite stderr capture: {error}"))?;
        let browser_stderr = tempfile::Builder::new()
            .prefix("shrimply-mc-browser-stderr-")
            .tempfile()
            .map_err(|error| format!("create browser stderr capture: {error}"))?;

        let vite_args: Vec<OsString> = vec![
            worker_path.as_os_str().to_owned(),
            "--root".into(),
            resolved.root.as_os_str().to_owned(),
            "--entry".into(),
            resolved.entry_rel.into(),
            "--api".into(),
            server.base_url().into(),
            "--token".into(),
            server.token().into(),
            "--ready-file".into(),
            ready_file.as_os_str().to_owned(),
            "--harness-file".into(),
            harness_path.as_os_str().to_owned(),
        ];
        let mut vite_cmd = host_command(&node, &vite_args);
        vite_cmd
            .current_dir(&resolved.root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(
                vite_stderr
                    .reopen()
                    .map_err(|error| format!("capture Vite stderr: {error}"))?,
            );
        let mut vite = Child::spawn(&mut vite_cmd, Some(&project_file))
            .map_err(|error| format!("start Motion Canvas Vite server: {error}"))?;

        let started = Instant::now();
        let vite_url = loop {
            if let Ok(bytes) = fs::read(&ready_file) {
                let ready: ReadyUrl = serde_json::from_slice(&bytes)
                    .map_err(|error| format!("decode Vite ready info: {error}"))?;
                break ready.url;
            }
            vite.check_trust()?;
            if let Some(status) = vite
                .try_wait()
                .map_err(|error| format!("poll Motion Canvas Vite server: {error}"))?
            {
                return Err(with_worker_output(
                    format!("Motion Canvas Vite server exited before becoming ready: {status}"),
                    &vite_stderr,
                ));
            }
            if started.elapsed() >= VITE_START_TIMEOUT {
                vite.terminate();
                return Err(with_worker_output(
                    "Motion Canvas Vite server did not start within 45 seconds",
                    &vite_stderr,
                ));
            }
            std::thread::sleep(Duration::from_millis(15));
        };

        let mut chrome_cmd = browser_command(binary, &profile_dir, &vite_url);
        chrome_cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(
                browser_stderr
                    .reopen()
                    .map_err(|error| format!("capture browser stderr: {error}"))?,
            );
        let mut browser = Child::spawn(&mut chrome_cmd, Some(&project_file))
            .map_err(|error| format!("start Motion Canvas browser: {error}"))?;

        let metadata = loop {
            let (req, resp) = server.next_request(BROWSER_READY_TIMEOUT, || {
                vite.check_trust()?;
                browser.check_trust()?;
                if let Some(status) = vite
                    .try_wait()
                    .map_err(|error| format!("poll Motion Canvas Vite server: {error}"))?
                {
                    return Err(with_worker_output(
                        format!("Motion Canvas Vite server exited: {status}"),
                        &vite_stderr,
                    ));
                }
                if let Some(status) = browser
                    .try_wait()
                    .map_err(|error| format!("poll Motion Canvas browser: {error}"))?
                {
                    return Err(with_worker_output(
                        format!("Motion Canvas browser exited before loading project: {status}"),
                        &browser_stderr,
                    ));
                }
                Ok(())
            })?;
            match (req.method.as_str(), req.path.as_str()) {
                ("POST", "/ready") => {
                    let metadata: Metadata = serde_json::from_slice(&req.body)
                        .map_err(|error| format!("decode Motion Canvas metadata: {error}"))?;
                    let stream = resp.send_empty("204 No Content")?;
                    server.recycle(stream);
                    break metadata;
                }
                ("POST", "/error") => {
                    let _ = resp.send_empty("204 No Content");
                    let payload = serde_json::from_slice::<ErrorPayload>(&req.body)
                        .map(|p| p.message)
                        .unwrap_or_else(|_| "Motion Canvas reported an error".into());
                    vite.terminate();
                    browser.terminate();
                    return Err(payload);
                }
                _ => {
                    let stream = resp.send_empty("404 Not Found")?;
                    server.recycle(stream);
                }
            }
        };

        Ok(Self {
            vite,
            browser,
            server,
            _temp_dir: temp_dir,
            vite_stderr,
            browser_stderr,
            metadata,
        })
    }

    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub fn render(&mut self, request: RenderRequest<'_>) -> Result<RenderedFrame, String> {
        self.vite.check_trust()?;
        self.browser.check_trust()?;
        let wire = WireRequest::Render {
            scene: request.scene,
            canvas_width: request.canvas_width,
            canvas_height: request.canvas_height,
            downsample: request.downsample.max(1),
            time_numerator: *request.time.numer().unwrap_or(&0),
            time_denominator: *request.time.denom().unwrap_or(&1),
        };
        let payload = serde_json::to_vec(&wire)
            .map_err(|error| format!("encode Motion Canvas render request: {error}"))?;

        let mut dispatched = false;
        loop {
            let (req, resp) = self.server.next_request(RENDER_TIMEOUT, || {
                self.vite.check_trust()?;
                self.browser.check_trust()?;
                if let Some(status) = self
                    .vite
                    .try_wait()
                    .map_err(|error| format!("poll Motion Canvas Vite server: {error}"))?
                {
                    return Err(with_worker_output(
                        format!("Motion Canvas Vite server exited: {status}"),
                        &self.vite_stderr,
                    ));
                }
                if let Some(status) = self
                    .browser
                    .try_wait()
                    .map_err(|error| format!("poll Motion Canvas browser: {error}"))?
                {
                    return Err(with_worker_output(
                        format!("Motion Canvas browser exited while rendering: {status}"),
                        &self.browser_stderr,
                    ));
                }
                Ok(())
            })?;
            match (req.method.as_str(), req.path.as_str()) {
                ("GET", "/next") if !dispatched => {
                    let stream = resp.send_json("200 OK", &payload)?;
                    self.server.recycle(stream);
                    dispatched = true;
                }
                ("POST", "/frame") if dispatched => {
                    let width = req
                        .query_param("width")
                        .and_then(|v| v.parse::<u32>().ok())
                        .ok_or("Motion Canvas frame is missing width")?;
                    let height = req
                        .query_param("height")
                        .and_then(|v| v.parse::<u32>().ok())
                        .ok_or("Motion Canvas frame is missing height")?;
                    let expected = (u64::from(width) * u64::from(height)).checked_mul(4);
                    let byte_len = req.body.len() as u64;
                    if expected != Some(byte_len) || byte_len > MAX_FRAME_BYTES as u64 {
                        let _ = resp.send_empty("400 Bad Request");
                        return Err(format!(
                            "Motion Canvas sent {byte_len} bytes for a {width}x{height} RGBA frame"
                        ));
                    }
                    let stream = resp.send_empty("204 No Content")?;
                    self.server.recycle(stream);
                    return Ok(RenderedFrame {
                        pixels: req.body,
                        width,
                        height,
                    });
                }
                ("POST", "/error") => {
                    let _ = resp.send_empty("204 No Content");
                    let message = serde_json::from_slice::<ErrorPayload>(&req.body)
                        .map(|p| p.message)
                        .unwrap_or_else(|_| "Motion Canvas reported a render error".into());
                    return Err(message);
                }
                _ => {
                    let stream = resp.send_empty("404 Not Found")?;
                    self.server.recycle(stream);
                }
            }
        }
    }

    pub fn shutdown(&mut self) {
        if let Ok((req, resp)) = self
            .server
            .next_request(Duration::from_millis(200), || Ok(()))
            && req.method == "GET"
            && req.path == "/next"
            && let Ok(bytes) = serde_json::to_vec(&WireRequest::Shutdown)
        {
            let _ = resp.send_json("200 OK", &bytes);
        }
        self.browser.terminate();
        self.vite.terminate();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.browser.try_wait().ok().flatten().is_none() {
            self.browser.terminate();
        }
        if self.vite.try_wait().ok().flatten().is_none() {
            self.vite.terminate();
        }
    }
}

fn with_worker_output(message: impl std::fmt::Display, stderr: &tempfile::NamedTempFile) -> String {
    const MAX_CAPTURE_BYTES: usize = 16 * 1024;
    let output = fs::read(stderr.path()).ok().map(|bytes| {
        let start = bytes.len().saturating_sub(MAX_CAPTURE_BYTES);
        String::from_utf8_lossy(&bytes[start..]).trim().to_string()
    });
    match output {
        Some(output) if !output.is_empty() => format!("{message}\n\n{output}"),
        _ => message.to_string(),
    }
}
