use crate::protocol::{BridgeCommand, BuildVersion};
use sha2::{Digest, Sha256};
use shrimply_project_document::project::{ProjectLockOwner, is_project_path};
use shrimply_rpc::editing::{self as rpc, editing_service_client::EditingServiceClient};
#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;
#[cfg(not(target_os = "android"))]
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use std::time::Instant;
use std::{
    fs,
    future::Future,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use tokio_util::sync::CancellationToken;
use tonic::{Code, Request, Response, Status, transport::Channel};

const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
#[cfg(not(target_os = "android"))]
const START_TIMEOUT: Duration = Duration::from_secs(30);
#[cfg(not(target_os = "android"))]
const START_POLL_INTERVAL: Duration = Duration::from_millis(100);
const FLATPAK_INSTANCE_HASH_LENGTH: usize = 16;
const ENDPOINT_PREFIX: &str = "edit2";

#[derive(Debug)]
pub enum BridgeError {
    Transport(String),
    Rejected(String),
    IncompatibleService(ProjectLockOwner),
}

#[cfg(target_os = "linux")]
fn spawn_flatpak(command: &Command) -> Result<u32, BridgeError> {
    use gio::glib::{
        VariantDict,
        variant::{Handle, ToVariant},
    };
    use std::collections::BTreeMap;

    let null = || {
        std::fs::File::options()
            .read(true)
            .write(true)
            .open("/dev/null")
            .map_err(|error| BridgeError::Transport(format!("could not open /dev/null: {error}")))
    };
    let fds = gio::UnixFDList::from_array([null()?, null()?, null()?]);
    let argv: Vec<_> = std::iter::once(command.get_program())
        .chain(command.get_args())
        .collect();
    let descriptors = BTreeMap::from([(0_u32, Handle(0)), (1, Handle(1)), (2, Handle(2))]);
    // The default flags keep the calling deployment and leave the daemon running after CLI exit.
    let parameters = (
        Path::new("/"),
        argv,
        descriptors,
        BTreeMap::<String, String>::new(),
        0_u32,
        VariantDict::default(),
    )
        .to_variant();
    let (reply, _) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .and_then(|bus| {
            bus.call_with_unix_fd_list_sync(
                Some("org.freedesktop.portal.Flatpak"),
                "/org/freedesktop/portal/Flatpak",
                "org.freedesktop.portal.Flatpak",
                "Spawn",
                Some(&parameters),
                None,
                gio::DBusCallFlags::NONE,
                WRITE_TIMEOUT.as_millis() as i32,
                Some(&fds),
                gio::Cancellable::NONE,
            )
        })
        .map_err(|error| {
            BridgeError::Transport(format!("could not start Flatpak session: {error}"))
        })?;
    reply
        .get::<(u32,)>()
        .map(|(pid,)| pid)
        .ok_or_else(|| BridgeError::Transport("Flatpak returned an invalid session PID".into()))
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(error) | Self::Rejected(error) => formatter.write_str(error),
            Self::IncompatibleService(_) => {
                formatter.write_str("The project is open in an older local editing service.")
            }
        }
    }
}

impl std::error::Error for BridgeError {}

pub fn runtime_directory() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var_os("XDG_RUNTIME_DIR") {
        return Ok(PathBuf::from(path).join("shrimply"));
    }
    Ok(shrimply_path_core::cache_directory()?.join("run"))
}

pub fn socket_path(owner: &ProjectLockOwner) -> Result<PathBuf, String> {
    endpoint_path(owner, ENDPOINT_PREFIX)
}

pub struct ActiveSession {
    pub project_path: PathBuf,
    pub project_name: Option<String>,
    pub mode: String,
}

/// Probe this user's local editing endpoints without opening or restarting projects.
pub fn active_sessions() -> Result<Vec<ActiveSession>, String> {
    let directory = runtime_directory()?;
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read {}: {error}", directory.display())),
    };
    let runtime = shrimply_rpc::client_runtime().map_err(|error| error.to_string())?;
    let prefix = format!("{ENDPOINT_PREFIX}-");
    let mut probes = tokio::task::JoinSet::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix(&prefix)?.strip_suffix(".sock"))
            .and_then(|name| name.rsplit('-').next()?.parse::<u32>().ok())
        else {
            continue;
        };
        #[cfg(unix)]
        if !entry.file_type().is_ok_and(|kind| kind.is_socket()) {
            continue;
        }
        let path = entry.path();
        probes.spawn_on(
            async move {
                tokio::time::timeout(WRITE_TIMEOUT, async {
                    let channel = shrimply_local_ipc::rpc::connect(&path, pid).await.ok()?;
                    session_identity(channel).await
                })
                .await
                .ok()?
            },
            runtime.handle(),
        );
    }
    let mut sessions = runtime
        .block_on(probes.join_all())
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    sessions.sort_by(|left, right| left.project_path.cmp(&right.project_path));
    Ok(sessions)
}

async fn session_identity(channel: Channel) -> Option<ActiveSession> {
    let mut client = EditingServiceClient::new(channel);
    let request = timed_request(
        rpc::Project {
            path: String::new(),
        },
        WRITE_TIMEOUT,
    );
    match client.handshake(request).await {
        Ok(reply) => {
            let reply = reply.into_inner();
            Some(ActiveSession {
                project_path: reply.project_path?.into(),
                project_name: reply.project_name,
                mode: reply.mode,
            })
        }
        Err(error) if error.code() == Code::FailedPrecondition => {
            // Earlier gRPC owners report the owned project in path mismatch replies.
            let path = error
                .message()
                .strip_prefix("editing service is open for ")?;
            let request = timed_request(rpc::Project { path: path.into() }, WRITE_TIMEOUT);
            let reply = client.handshake(request).await.ok()?.into_inner();
            Some(ActiveSession {
                project_path: path.into(),
                project_name: None,
                mode: reply.mode,
            })
        }
        Err(_) => None,
    }
}

fn endpoint_path(owner: &ProjectLockOwner, prefix: &str) -> Result<PathBuf, String> {
    let filename = match owner {
        ProjectLockOwner::System { pid } => format!("{prefix}-{pid}.sock"),
        ProjectLockOwner::Flatpak { pid, instance_id } => {
            // Keep namespace identity stable across builds without exceeding Unix socket path limits.
            let instance_hash = Sha256::digest(instance_id.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            format!(
                "{prefix}-{}-{pid}.sock",
                &instance_hash[..FLATPAK_INSTANCE_HASH_LENGTH]
            )
        }
    };
    Ok(runtime_directory()?.join(filename))
}

pub struct Bridge {
    project_path: String,
    socket_path: PathBuf,
    channel: Channel,
    pub owner: shrimply_project_document::project::ProjectLockOwner,
}

impl Bridge {
    pub fn connect(path: &Path) -> Result<Self, BridgeError> {
        let path = shrimply_project_document::project::normalized_project_path(path);
        if !is_project_path(&path) {
            return Err(BridgeError::Rejected(format!(
                "{} is not a supported project file",
                path.display()
            )));
        }
        let owner = shrimply_project_document::project::project_lock_record(&path)
            .map_err(BridgeError::Transport)?
            .ok_or_else(|| {
                BridgeError::Transport(format!("{} has no project session", path.display()))
            })?;
        let socket_path = socket_path(&owner).map_err(BridgeError::Transport)?;
        let channel = connect_channel(&socket_path, owner.pid()).map_err(|error| {
            if endpoint_path(&owner, "editing")
                .is_ok_and(|old| shrimply_local_ipc::Stream::connect(&old).is_ok())
            {
                BridgeError::IncompatibleService(owner.clone())
            } else {
                BridgeError::Transport(format!(
                    "project session at {}: {error}; inspect state before retrying",
                    socket_path.display()
                ))
            }
        })?;
        Ok(Self {
            project_path: path
                .to_str()
                .ok_or_else(|| BridgeError::Transport("project path must be UTF-8".into()))?
                .into(),
            socket_path,
            channel,
            owner,
        })
    }

    /// Connect to the active owner, or start the local editing service.
    #[cfg(target_os = "android")]
    pub fn connect_or_launch(path: &Path) -> Result<Self, BridgeError> {
        Self::connect(path)
    }

    #[cfg(not(target_os = "android"))]
    pub fn connect_or_launch(path: &Path) -> Result<Self, BridgeError> {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            let error = match Self::connect(path) {
                Ok(bridge) => return Ok(bridge),
                Err(error @ (BridgeError::IncompatibleService(_) | BridgeError::Rejected(_))) => {
                    return Err(error);
                }
                Err(error) => error,
            };
            // A working socket is sufficient for editing. Inspect the owner before
            // replacing an unreachable session, which can require a host Flatpak call.
            if shrimply_project_document::project::project_lock_owner(path)
                .map_err(BridgeError::Transport)?
                .is_none()
            {
                return Self::launch(path);
            }
            if Instant::now() >= deadline {
                return Err(error);
            }
            std::thread::sleep(START_POLL_INTERVAL);
        }
    }

    pub fn executable() -> Result<PathBuf, BridgeError> {
        let path =
            std::env::current_exe().map_err(|error| BridgeError::Transport(error.to_string()))?;
        // Linux marks the proc symlink target as deleted after an upgrade or
        // rebuild. Relaunch the running image, including for project owners.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            if let Some(original) = path.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
                // The Flatpak portal runs in another process and starts the
                // same deployment, so give it the installed path.
                if Path::new("/.flatpak-info").is_file() {
                    return Ok(PathBuf::from(std::ffi::OsStr::from_bytes(original)));
                }
                return Ok(PathBuf::from("/proc/self/exe"));
            }
        }
        Ok(path)
    }

    /// Start the same binary as a detached project owner; concurrent callers reuse the winner.
    #[cfg(not(target_os = "android"))]
    fn launch(path: &Path) -> Result<Self, BridgeError> {
        let project_path =
            std::path::absolute(path).map_err(|error| BridgeError::Transport(error.to_string()))?;
        let mut command = Command::new(Self::executable()?);
        command
            .args(["project", "serve", "--project"])
            .arg(project_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        if Path::new("/.flatpak-info").is_file() {
            // Bubblewrap keeps the caller's stdio open until every sandbox child exits.
            return Self::wait_for_owner(path, spawn_flatpak(&command)?, None);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
            command.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | CREATE_NO_WINDOW.0);
        }
        let child = command.spawn().map_err(|error| {
            BridgeError::Transport(format!(
                "could not start headless session at {}: {error}",
                Path::new(command.get_program()).display()
            ))
        })?;
        Self::wait_for_owner(path, child.id(), Some(child))
    }

    #[cfg(not(target_os = "android"))]
    fn wait_for_owner(
        path: &Path,
        pid: u32,
        mut child: Option<Child>,
    ) -> Result<Self, BridgeError> {
        let deadline = Instant::now() + START_TIMEOUT;
        let result = loop {
            if let Ok(bridge) = Self::connect(path) {
                break Ok(bridge);
            }
            if let Some(child) = &mut child
                && let Some(status) = child
                    .try_wait()
                    .map_err(|error| BridgeError::Transport(error.to_string()))?
            {
                let other_owner = shrimply_project_document::project::project_lock_owner(path)
                    .ok()
                    .flatten()
                    .is_some();
                if !other_owner || Instant::now() >= deadline {
                    let detail = format!(
                        "headless session exited with {status}; run shrimply project serve --project {} to inspect startup",
                        path.display()
                    );
                    break Err(BridgeError::Transport(detail));
                }
            }
            if Instant::now() >= deadline {
                break Err(BridgeError::Transport(format!(
                    "headless session PID {pid} did not become ready within {} seconds; inspect its project state before retrying",
                    START_TIMEOUT.as_secs()
                )));
            }
            std::thread::sleep(START_POLL_INTERVAL);
        };
        if let Some(mut child) = child {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        result
    }

    /// Run an editing command against the current project owner.
    pub fn request(self, command: BridgeCommand) -> Result<serde_json::Value, BridgeError> {
        self.request_with_timeout(command, RESPONSE_TIMEOUT)
    }

    pub fn version(self) -> Result<BuildVersion, BridgeError> {
        let request = self.project_request(WRITE_TIMEOUT);
        let mut client = self.client();
        let version = self.call(WRITE_TIMEOUT, client.version(request))?;
        Ok(BuildVersion {
            version: version.version,
            git_hash: version.git_hash,
            protocol: version.protocol,
            source_time: version.source_time,
        })
    }

    pub fn handshake(self, timeout: Option<Duration>) -> Result<String, BridgeError> {
        let timeout = timeout.unwrap_or(RESPONSE_TIMEOUT);
        let request = self.project_request(timeout);
        let mut client = self.client();
        self.call(timeout, client.handshake(request))
            .map(|reply| reply.mode)
    }

    fn project_request(&self, timeout: Duration) -> Request<rpc::Project> {
        timed_request(
            rpc::Project {
                path: self.project_path.clone(),
            },
            timeout,
        )
    }

    #[cfg(not(target_os = "android"))]
    pub fn close(self, if_revision: Option<String>) -> Result<serde_json::Value, BridgeError> {
        let path = PathBuf::from(&self.project_path);
        let owner = self.owner.clone();
        let socket = self.socket_path.clone();
        let result = self.request(Self::close_command(if_revision))?;
        Self::finish_close(&path, &owner, Some(&socket), result)
    }

    /// Ask the observed project owner to save and shut down, including before gRPC.
    #[cfg(not(target_os = "android"))]
    pub fn close_owned(path: &Path, expected: &ProjectLockOwner) -> Result<(), BridgeError> {
        use std::io::{BufRead, BufReader, Read, Write};

        use shrimply_project_document::project::{normalized_project_path, project_lock_record};

        let path = normalized_project_path(path);
        let owner_changed = || {
            BridgeError::Rejected(
                "The local service changed. Reopen the project to check its version.".into(),
            )
        };
        match Self::connect(&path) {
            Ok(bridge) if &bridge.owner == expected => return bridge.close(None).map(|_| ()),
            Err(BridgeError::IncompatibleService(owner)) if &owner == expected => (),
            Ok(_) | Err(BridgeError::IncompatibleService(_)) => {
                return Err(owner_changed());
            }
            Err(error) => return Err(error),
        }

        let socket = endpoint_path(expected, "editing").map_err(BridgeError::Transport)?;
        let transport = |error| BridgeError::Transport(format!("project session: {error}"));
        let mut stream = shrimply_local_ipc::Stream::connect(&socket).map_err(transport)?;
        stream
            .set_write_timeout(Some(WRITE_TIMEOUT))
            .map_err(transport)?;
        stream
            .set_read_timeout(Some(START_TIMEOUT))
            .map_err(transport)?;
        if project_lock_record(&path)
            .map_err(BridgeError::Transport)?
            .as_ref()
            != Some(expected)
        {
            return Err(owner_changed());
        }
        let project_path = path
            .to_str()
            .ok_or_else(|| BridgeError::Transport("project path must be UTF-8".into()))?;
        let request = serde_json::json!({
            "project_path": project_path,
            "command": Self::close_command(None),
        });
        serde_json::to_writer(&mut stream, &request)
            .map_err(|error| BridgeError::Transport(error.to_string()))?;
        stream.write_all(b"\n").map_err(transport)?;
        let mut line = String::new();
        BufReader::new(stream)
            .take(64 * 1024)
            .read_line(&mut line)
            .map_err(transport)?;
        let mut response: serde_json::Value = serde_json::from_str(&line)
            .map_err(|error| BridgeError::Transport(error.to_string()))?;
        if let Some(error) = response["error"].as_str() {
            return Err(BridgeError::Rejected(error.into()));
        }
        if response["project_path"] != project_path {
            return Err(BridgeError::Rejected(
                "The local service owns a different project.".into(),
            ));
        }
        Self::finish_close(&path, expected, None, response["result"].take()).map(|_| ())
    }

    #[cfg(not(target_os = "android"))]
    fn close_command(if_revision: Option<String>) -> BridgeCommand {
        BridgeCommand::Execute(crate::protocol::ApiCall {
            name: "project_close".into(),
            arguments: serde_json::json!({}),
            dry_run: false,
            if_revision,
        })
    }

    #[cfg(not(target_os = "android"))]
    fn finish_close(
        path: &Path,
        owner: &ProjectLockOwner,
        socket: Option<&Path>,
        mut result: serde_json::Value,
    ) -> Result<serde_json::Value, BridgeError> {
        if result["closing"] != true {
            return Err(BridgeError::Rejected(
                "The local service did not confirm it saved and shut down.".into(),
            ));
        }
        if let Some(socket) = socket {
            disconnect(socket);
        }
        let deadline = Instant::now() + START_TIMEOUT;
        while shrimply_project_document::project::project_lock_owner(path)
            .map_err(BridgeError::Transport)?
            .as_ref()
            == Some(owner)
        {
            if Instant::now() >= deadline {
                return Err(BridgeError::Transport(
                    "project session accepted close but has not released the project within 30 seconds".into(),
                ));
            }
            std::thread::sleep(START_POLL_INTERVAL);
        }
        result
            .as_object_mut()
            .expect("close response is an object")
            .remove("closing");
        result["closed"] = serde_json::json!(true);
        Ok(result)
    }

    /// Interactive clients can bound how long an active owner may take to reply.
    pub fn request_with_timeout(
        self,
        command: BridgeCommand,
        timeout: Duration,
    ) -> Result<serde_json::Value, BridgeError> {
        let presence = matches!(command, BridgeCommand::SessionUpdates(_));
        let msgpack = shrimply_rpc::encode(&command)
            .map_err(|error| self.error(Status::internal(error.to_string()), timeout))?;
        let request = timed_request(
            rpc::Command {
                path: self.project_path.clone(),
                msgpack,
            },
            timeout,
        );
        let mut client = self.client();
        let reply = if presence {
            self.call(timeout, client.update_presence(request))?
        } else {
            self.call(timeout, client.execute(request))?
        };
        shrimply_rpc::decode(&reply.msgpack).map_err(|error| {
            self.error(
                Status::internal(format!("invalid project session response: {error}")),
                timeout,
            )
        })
    }

    pub fn waveform(
        &self,
        item: String,
        key: String,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, BridgeError> {
        let runtime = shrimply_rpc::client_runtime()
            .map_err(|error| BridgeError::Transport(error.to_string()))?;
        runtime.block_on(async {
            let load = async {
                let response = tokio::time::timeout(
                    RESPONSE_TIMEOUT,
                    self.client().waveform(rpc::WaveformRequest {
                        path: self.project_path.clone(),
                        item,
                        key,
                    }),
                )
                .await
                .map_err(|_| timed_out(RESPONSE_TIMEOUT))?
                .map_err(|error| self.error(error, RESPONSE_TIMEOUT))?;
                Ok(response.into_inner().bins)
            };
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(BridgeError::Transport("Waveform request canceled".into())),
                result = load => result,
            }
        })
    }

    fn call<T>(
        &self,
        timeout: Duration,
        future: impl Future<Output = Result<Response<T>, Status>>,
    ) -> Result<T, BridgeError> {
        let runtime = shrimply_rpc::client_runtime()
            .map_err(|error| BridgeError::Transport(error.to_string()))?;
        runtime
            .block_on(async { tokio::time::timeout(timeout, future).await })
            .map_err(|_| timed_out(timeout))?
            .map(Response::into_inner)
            .map_err(|error| self.error(error, timeout))
    }

    fn client(&self) -> EditingServiceClient<Channel> {
        EditingServiceClient::new(self.channel.clone())
            .max_decoding_message_size(rpc::MAX_REPLY_BYTES)
            .max_encoding_message_size(rpc::MAX_COMMAND_BYTES)
    }

    fn error(&self, status: Status, timeout: Duration) -> BridgeError {
        match status.code() {
            Code::DeadlineExceeded => timed_out(timeout),
            Code::InvalidArgument
            | Code::FailedPrecondition
            | Code::PermissionDenied
            | Code::Aborted => BridgeError::Rejected(status.message().into()),
            _ => {
                disconnect(&self.socket_path);
                BridgeError::Transport(format!(
                    "project session at {}: {status}; inspect state before retrying",
                    self.socket_path.display(),
                ))
            }
        }
    }
}

fn timed_request<T>(message: T, timeout: Duration) -> Request<T> {
    let mut request = Request::new(message);
    request.set_timeout(timeout);
    request
}

fn timed_out(timeout: Duration) -> BridgeError {
    BridgeError::Transport(format!(
        "The project session did not respond within {} seconds. Try opening it again.",
        timeout.as_secs(),
    ))
}

static EDITING_CHANNEL: Mutex<Option<(PathBuf, Channel)>> = Mutex::new(None);

pub fn disconnect(path: &Path) {
    let mut cache = EDITING_CHANNEL.lock().expect("editing RPC channel");
    if cache.as_ref().is_some_and(|(endpoint, _)| endpoint == path) {
        cache.take();
    }
}

fn connect_channel(path: &Path, owner_pid: u32) -> Result<Channel, String> {
    // An active editor repeatedly connects to the same owner to synchronize presence.
    if let Some((_, channel)) = EDITING_CHANNEL
        .lock()
        .expect("editing RPC channel")
        .as_ref()
        .filter(|(endpoint, _)| endpoint == path)
    {
        return Ok(channel.clone());
    }
    let runtime = shrimply_rpc::client_runtime().map_err(|error| error.to_string())?;
    let channel = runtime
        .block_on(shrimply_local_ipc::rpc::connect(path, owner_pid))
        .map_err(|error| error.to_string())?;
    *EDITING_CHANNEL.lock().expect("editing RPC channel") =
        Some((path.to_owned(), channel.clone()));
    Ok(channel)
}
