use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead, BufReader, PipeWriter, Write};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use panko_core::{Fraction, Time};
use serde::Deserialize;
use shrimply_trust_core::Child;

pub const SUPPORTED: bool = !cfg!(target_os = "android");

static CHROME_BINARY: LazyLock<RwLock<Option<PathBuf>>> = LazyLock::new(RwLock::default);
pub fn require_support() -> Result<(), String> {
    if SUPPORTED {
        Ok(())
    } else {
        Err(shrimply_i18n::text("Web capture is not supported on Android").into_owned())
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

fn in_flatpak() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("FLATPAK_ID").is_some()
}

fn strip_run_host(path: &Path) -> PathBuf {
    path.strip_prefix("/run/host")
        .map(|rel| Path::new("/").join(rel))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn is_flatpak_export_binary(path: &Path) -> bool {
    path.parent()
        .and_then(Path::to_str)
        .is_some_and(|p| p.ends_with("/flatpak/exports/bin"))
}

fn flatpak_host_output(program: &str, args: &[OsString]) -> Result<std::process::Output, String> {
    Command::new("flatpak-spawn")
        .arg("--host")
        .arg("--")
        .arg(program)
        .args(args)
        .output()
        .map_err(|error| format!("run host {program}: {error}"))
}

fn resolve_portal_origin(path: &Path) -> Option<PathBuf> {
    // The picker can return the symlink name while the portal mounts its target
    // under a different name. Look up the grant by document ID, not filename.
    let documents = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("doc");
    let id = path.parent()?.strip_prefix(documents).ok()?.to_str()?;
    let output = flatpak_host_output(
        "flatpak",
        &[
            "documents".into(),
            "--columns=id,origin".into(),
            std::env::var_os("FLATPAK_ID")?,
        ],
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| {
            let (document, origin) = line.split_once('\t')?;
            (document == id && Path::new(origin).is_absolute()).then(|| PathBuf::from(origin))
        })
}

fn host_binary_exists(path: &Path) -> bool {
    if in_flatpak() && !path.starts_with("/app") {
        let host_path = strip_run_host(path);
        return flatpak_host_output(
            "sh",
            &[
                "-c".into(),
                "[ -f \"$1\" ] && [ -x \"$1\" ]".into(),
                "_".into(),
                host_path.into_os_string(),
            ],
        )
        .is_ok_and(|out| out.status.success());
    }
    path.is_file()
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str()
        && let Some(stripped) = text.strip_prefix(r"\\?\")
    {
        return PathBuf::from(stripped);
    }
    path
}

fn shared_temp_dir(prefix: &str) -> Result<tempfile::TempDir, String> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix);
    #[cfg(target_os = "linux")]
    if in_flatpak() {
        // The Flatpak manifest binds `--filesystem=/tmp`, so host Chrome can read it.
        return builder
            .tempdir_in("/tmp")
            .map_err(|error| format!("create browser temp directory: {error}"));
    }
    builder
        .tempdir()
        .map_err(|error| format!("create browser temp directory: {error}"))
}

pub fn default_binary() -> Option<PathBuf> {
    const BROWSERS: &[&str] = &[
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "brave-browser",
        "microsoft-edge",
    ];
    const FLATPAK_BROWSER_APPS: &[&str] = &[
        "com.google.Chrome",
        "org.chromium.Chromium",
        "com.brave.Browser",
        "com.microsoft.Edge",
    ];
    if in_flatpak() {
        let script = format!(
            concat!(
                "for name in {}; do ",
                "p=$(command -v \"$name\" 2>/dev/null) && [ -f \"$p\" ] && [ -x \"$p\" ] && printf '%s\\n' \"$p\" && exit 0; ",
                "done; ",
                "for dir in /var/lib/flatpak/exports/bin \"$HOME/.local/share/flatpak/exports/bin\"; do ",
                "for app in {}; do ",
                "[ -f \"$dir/$app\" ] && [ -x \"$dir/$app\" ] && printf '%s\\n' \"$dir/$app\" && exit 0; ",
                "done; done; exit 1",
            ),
            BROWSERS.join(" "),
            FLATPAK_BROWSER_APPS.join(" ")
        );
        let output = flatpak_host_output("sh", &["-c".into(), script.into()]).ok()?;
        if output.status.success() {
            let line = String::from_utf8_lossy(&output.stdout)
                .trim_end_matches(['\r', '\n'])
                .to_owned();
            if !line.is_empty() {
                return Some(PathBuf::from(line));
            }
        }
        return None;
    }
    let mut candidates = Vec::<PathBuf>::new();
    if cfg!(target_os = "macos") {
        candidates.extend([
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
            PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
        ]);
    } else if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join(r"Google\Chrome\Application\chrome.exe"));
        }
        candidates.extend([
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        ]);
    } else {
        candidates.extend(BROWSERS.iter().map(|name| Path::new("/usr/bin").join(name)));
        let mut export_dirs = vec![PathBuf::from("/var/lib/flatpak/exports/bin")];
        if let Some(home) = std::env::var_os("HOME") {
            export_dirs.push(PathBuf::from(home).join(".local/share/flatpak/exports/bin"));
        }
        for dir in export_dirs {
            for app in FLATPAK_BROWSER_APPS {
                candidates.push(dir.join(app));
            }
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

pub fn canonical_binary(path: &Path) -> Result<PathBuf, String> {
    if in_flatpak() && !path.starts_with("/app") {
        let host_path = resolve_portal_origin(path).unwrap_or_else(|| strip_run_host(path));
        if !host_binary_exists(&host_path) {
            return Err(format!(
                "Browser binary does not exist or is not executable: {}",
                host_path.display()
            ));
        }
        if is_flatpak_export_binary(&host_path) {
            return Ok(host_path);
        }
        if let Ok(output) = flatpak_host_output(
            "realpath",
            &["-e".into(), "--".into(), host_path.as_os_str().to_owned()],
        ) && output.status.success()
        {
            let resolved = String::from_utf8_lossy(&output.stdout)
                .trim_end_matches(['\r', '\n'])
                .to_owned();
            if !resolved.is_empty() {
                return Ok(PathBuf::from(resolved));
            }
        }
        return Ok(host_path);
    }
    if !path.is_file() {
        return Err(format!("Browser binary does not exist: {}", path.display()));
    }
    File::open(path).map_err(|error| format!("open browser binary: {error}"))?;
    if is_flatpak_export_binary(path) {
        return Ok(path.to_path_buf());
    }
    path.canonicalize()
        .map(strip_verbatim_prefix)
        .map_err(|error| format!("resolve browser binary: {error}"))
}

#[derive(Clone, Debug, Deserialize)]
pub struct Metadata {
    pub scenes: Vec<SceneMetadata>,
}

impl Metadata {
    pub fn scene(&self, name: &str) -> Option<(usize, &SceneMetadata)> {
        self.scenes
            .iter()
            .enumerate()
            .find(|(_, scene)| name.is_empty() || scene.name == name)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SceneMetadata {
    pub name: String,
    frame_count: NonZeroU64,
    fps_numerator: NonZeroU64,
    fps_denominator: NonZeroU64,
}

impl SceneMetadata {
    pub fn frame_at(&self, time: Time) -> Result<u64, String> {
        panko_core::nonnegative_frame_index(
            time,
            Fraction::new(self.fps_numerator.get(), self.fps_denominator.get()),
        )
        .map(|frame| frame.min(self.frame_count.get() - 1))
        .ok_or_else(|| "Invalid web animation frame".into())
    }

    pub fn duration(&self) -> Fraction {
        let frames = self.frame_count.get();
        Fraction::new(
            frames.saturating_mul(self.fps_denominator.get()),
            self.fps_numerator.get(),
        )
    }
}

#[derive(Default)]
struct Page {
    revision: u64,
    metadata: Option<Result<Arc<Metadata>, String>>,
}

static PAGES: LazyLock<Mutex<HashMap<Box<str>, Page>>> = LazyLock::new(Mutex::default);
static CHANGED: AtomicBool = AtomicBool::new(false);

pub fn metadata(url: &str) -> Option<Result<Arc<Metadata>, String>> {
    PAGES.lock().expect("web pages").get(url)?.metadata.clone()
}

pub fn poll_metadata() -> bool {
    CHANGED.swap(false, Ordering::AcqRel)
}

pub fn revision(url: &str) -> u64 {
    PAGES
        .lock()
        .expect("web pages")
        .get(url)
        .map_or(0, |page| page.revision)
}

pub fn reload(url: &str) {
    let mut pages = PAGES.lock().expect("web pages");
    let page = pages.entry(url.into()).or_default();
    page.revision += 1;
    page.metadata = None;
    CHANGED.store(true, Ordering::Release);
}

// Chromium's private DevTools pipe carries NUL-delimited JSON. No debugging
// port, external controller, or access to the user's browser profile.
const TIMEOUT: Duration = Duration::from_secs(30);
const INJECT: &str = include_str!("inject.ts");

pub struct Session {
    _child: Child,
    _profile: tempfile::TempDir,
}

pub struct Frames {
    input: PipeWriter,
    messages: mpsc::Receiver<Value>,
    session: Option<String>,
    id: u64,
    loaded: bool,
    live_started: bool,
}

impl Frames {
    fn send(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.id += 1;
        let mut request = json!({"id":self.id, "method":method, "params":params});
        if let Some(session) = &self.session {
            request["sessionId"] = json!(session);
        }
        write!(self.input, "{request}\0").map_err(|e| format!("Send {method}: {e}"))
    }

    fn receive(&mut self, deadline: Option<Instant>) -> Result<Value, String> {
        let message = if let Some(deadline) = deadline {
            self.messages
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|e| match e {
                    mpsc::RecvTimeoutError::Timeout => "Timed out waiting for the browser",
                    mpsc::RecvTimeoutError::Disconnected => "Browser disconnected",
                })?
        } else {
            self.messages.recv().map_err(|_| "Browser disconnected")?
        };
        self.check_message(message)
    }

    fn check_message(&mut self, message: Value) -> Result<Value, String> {
        match message["method"].as_str() {
            Some("Page.loadEventFired") => self.loaded = true,
            Some(
                "Inspector.targetCrashed" | "Inspector.detached" | "Target.detachedFromTarget",
            ) => return Err("Browser tab closed or crashed".into()),
            _ => {}
        }
        if let Some(error) = message["error"]["message"].as_str() {
            return Err(error.into());
        }
        Ok(message)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.send(method, params)?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let mut reply = self.receive(Some(deadline))?;
            if reply["id"] == self.id {
                return Ok(reply["result"].take());
            }
        }
    }

    fn navigate(&mut self, url: &str) -> Result<(), String> {
        self.loaded = false;
        let navigation = self.call("Page.navigate", json!({"url":url}))?;
        if let Some(error) = navigation["errorText"].as_str() {
            return Err(error.into());
        }
        Ok(())
    }

    fn evaluate(&mut self, expression: &str) -> Result<Value, String> {
        let mut reply = self.call(
            "Runtime.evaluate",
            json!({
                "expression":expression, "awaitPromise":true, "returnByValue":true
            }),
        )?;
        if let Some(details) = reply.get("exceptionDetails") {
            return Err(details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("Page script failed")
                .into());
        }
        Ok(reply["result"]["value"].take())
    }

    pub fn live_png(&mut self) -> Result<Vec<u8>, String> {
        // Static pages can stay idle indefinitely after their first frame.
        let deadline = (!self.live_started).then(|| Instant::now() + TIMEOUT);
        loop {
            let message = self.receive(deadline)?;
            if message["method"] == "Page.screencastFrame" {
                let params = &message["params"];
                self.send(
                    "Page.screencastFrameAck",
                    json!({"sessionId":params["sessionId"]}),
                )?;
                self.live_started = true;
                return png(params);
            }
        }
    }

    pub fn seek_png(
        &mut self,
        scene: &str,
        frame: u64,
        [width, height]: [u32; 2],
        downsample: u32,
    ) -> Result<Vec<u8>, String> {
        let target = json!({"scene":scene, "frame":frame});
        self.evaluate(&format!("{INJECT}({target})"))?;
        png(&self.call(
            "Page.captureScreenshot",
            // Scale the capture, keeping the same tab and layout across preview quality changes.
            json!({"format":"png","optimizeForSpeed":true,
                "clip":{"x":0,"y":0,"width":width,"height":height,"scale":1.0/f64::from(downsample)}}),
        )?)
    }
}

fn png(result: &Value) -> Result<Vec<u8>, String> {
    STANDARD
        .decode(result["data"].as_str().ok_or("Missing browser frame")?)
        .map_err(|e| format!("Invalid browser frame: {e}"))
}

impl Session {
    fn launch(binary: &Path, headless: bool) -> Result<(Self, Frames), String> {
        require_support()?;
        let profile = shared_temp_dir("shrimply-browser-")?;
        let (stdin, input) = std::io::pipe().map_err(|e| e.to_string())?;
        let (output, stdout) = std::io::pipe().map_err(|e| e.to_string())?;
        #[cfg(unix)]
        let mut command = {
            // Map the standard streams to Chromium's fds 3 and 4 on the host
            // side of flatpak-spawn. The path and flags are positional arguments.
            let host = in_flatpak() && !binary.starts_with("/app");
            let mut cmd = if host {
                let mut cmd = Command::new("flatpak-spawn");
                cmd.args(["--host", "--watch-bus", "--", "sh"]);
                cmd
            } else {
                Command::new("sh")
            };
            cmd.args(["-c", r#"exec "$@" 3<&0 4>&1 </dev/null >/dev/null"#, "sh"])
                .arg(if host {
                    strip_run_host(binary)
                } else {
                    binary.to_owned()
                })
                .stdin(stdin)
                .stdout(stdout);
            cmd
        };
        #[cfg(windows)]
        let mut command = {
            use std::os::windows::io::AsRawHandle;
            use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
            let read = stdin.as_raw_handle();
            let write = stdout.as_raw_handle();
            for handle in [read, write] {
                // SAFETY: both child endpoints stay owned until after spawn.
                unsafe {
                    SetHandleInformation(HANDLE(handle), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)
                }
                .map_err(|e| e.to_string())?;
            }
            let mut cmd = Command::new(binary);
            cmd.arg(format!(
                "--remote-debugging-io-pipes={},{}",
                read as usize, write as usize
            ));
            cmd
        };
        if headless {
            command.args([
                "--headless=new",
                "--mute-audio",
                "--autoplay-policy=no-user-gesture-required",
                "--hide-scrollbars",
            ]);
        }
        command
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-sync",
                "--remote-debugging-pipe",
                "about:blank",
            ])
            .stderr(Stdio::null());
        let child = Child::spawn(&mut command, None)?;
        drop(command);
        #[cfg(windows)]
        drop((stdin, stdout));
        let session = Self {
            _child: child,
            _profile: profile,
        };
        let (sender, messages) = mpsc::sync_channel(2);
        std::thread::Builder::new()
            .name("chromium-pipe".into())
            .spawn(move || {
                let mut reader = BufReader::new(output);
                let mut buffer = Vec::new();
                while let Ok(n) = reader.read_until(0, &mut buffer) {
                    if n == 0 {
                        break;
                    }
                    buffer.pop();
                    let Ok(message) = serde_json::from_slice(&buffer) else {
                        break;
                    };
                    if sender.send(message).is_err() {
                        break;
                    }
                    buffer.clear();
                }
            })
            .map_err(|e| e.to_string())?;
        let mut page = Frames {
            input,
            messages,
            session: None,
            id: 0,
            loaded: false,
            live_started: false,
        };
        let targets = page.call("Target.getTargets", json!({}))?;
        let target = targets["targetInfos"]
            .as_array()
            .and_then(|items| items.iter().find(|t| t["type"] == "page"))
            .ok_or("No browser tab")?;
        let attached = page.call(
            "Target.attachToTarget",
            json!({"targetId":target["targetId"],"flatten":true}),
        )?;
        page.session = Some(
            attached["sessionId"]
                .as_str()
                .ok_or("Could not attach browser tab")?
                .into(),
        );
        Ok((session, page))
    }

    fn open(binary: &Path, url: &str, [width, height]: [u32; 2]) -> Result<(Self, Frames), String> {
        let (session, mut page) = Self::launch(binary, true)?;
        page.call("Page.enable", json!({}))?;
        page.call("Page.setDownloadBehavior", json!({"behavior":"deny"}))?;
        page.call(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":width,"height":height,
            "deviceScaleFactor":1, "mobile":false}),
        )?;
        page.call(
            "Emulation.setDefaultBackgroundColorOverride",
            json!({"color":{"r":0,"g":0,"b":0,"a":0}}),
        )?;
        page.navigate(url)?;
        let deadline = Instant::now() + TIMEOUT;
        while !page.loaded {
            page.receive(Some(deadline))?;
        }
        Ok((session, page))
    }

    pub fn live(binary: &Path, url: &str, size: [u32; 2]) -> Result<(Self, Frames), String> {
        let (session, mut page) = Self::open(binary, url, size)?;
        page.send("Page.startScreencast", json!({"format":"png"}))?;
        Ok((session, page))
    }

    pub fn animation(
        binary: &Path,
        url: &str,
        size: [u32; 2],
    ) -> Result<(Self, Frames, Arc<Metadata>), String> {
        let generation = revision(url);
        let result = (|| {
            let (session, mut page) = Self::open(binary, url, size)?;
            let metadata: Metadata = serde_json::from_value(page.evaluate(&format!("{INJECT}()"))?)
                .map_err(|error| format!("Invalid web animation metadata: {error}"))?;
            if metadata.scenes.is_empty()
                || metadata.scenes.iter().any(|scene| scene.name.is_empty())
            {
                return Err("Invalid web animation scenes".to_string());
            }
            Ok((session, page, Arc::new(metadata)))
        })();
        let mut pages = PAGES.lock().expect("web pages");
        let page = pages.entry(url.into()).or_default();
        if page.revision == generation {
            page.metadata = Some(
                result
                    .as_ref()
                    .map(|(_, _, m)| m.clone())
                    .map_err(Clone::clone),
            );
            CHANGED.store(true, Ordering::Release);
        }
        result
    }
}

/// A private browser session lets the user complete the site's download flow.
/// Chromium names downloads by GUID so page-supplied filenames never select a path.
pub fn download(
    url: &str,
    directory: &Path,
    cancelled: impl Fn() -> bool,
    accepts: impl Fn(&str) -> bool,
) -> Result<PathBuf, String> {
    let binary = binary()
        .ok_or("Choose a browser in Settings → Integrations → Browser to download media")?;
    let (_session, mut page) = Session::launch(&binary, false)?;
    let tab = page.session.take();
    page.call(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allowAndName", "downloadPath":directory, "eventsEnabled":true}),
    )?;
    page.session = tab;
    page.navigate(url)?;
    let mut download = None;
    loop {
        if cancelled() {
            return Err("Media import was cancelled".into());
        }
        let event = match page.messages.recv_timeout(Duration::from_millis(250)) {
            Ok(event) => page.check_message(event)?,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Browser closed before download finished".into());
            }
        };
        let params = &event["params"];
        match event["method"].as_str() {
            Some("Browser.downloadWillBegin") if download.is_none() => {
                if !params["url"].as_str().is_some_and(&accepts) {
                    return Err("Download did not come from the selected site".into());
                }
                let guid = params["guid"]
                    .as_str()
                    .filter(|s| {
                        !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                    })
                    .ok_or("Invalid browser download ID")?;
                let extension = params["suggestedFilename"]
                    .as_str()
                    .and_then(|s| Path::new(s).extension())
                    .ok_or("Missing download extension")?;
                download = Some((guid.to_owned(), extension.to_owned()));
            }
            Some("Browser.downloadProgress") => {
                let Some((guid, extension)) = &download else {
                    continue;
                };
                if params["guid"] != *guid {
                    continue;
                }
                match params["state"].as_str() {
                    Some("completed") => {
                        let path = directory.join(guid);
                        let named = path.with_extension(extension);
                        std::fs::rename(path, &named)
                            .map_err(|e| format!("Could not read downloaded file: {e}"))?;
                        return Ok(named);
                    }
                    Some("canceled") => return Err("Download cancelled".into()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

pub fn probe(binary: &Path) -> Result<(), String> {
    let (_session, mut page) = Session::launch(binary, true)?;
    if page.evaluate("1 + 1")? != 2 {
        return Err("Browser scripting failed".into());
    }
    Ok(())
}
