#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;
use std::{
    fmt::Display,
    fs,
    future::Future,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use shrimply_project_document::project::{
    ProjectLockOwner, is_project_path, normalized_project_path, project_lock_record, text_digest,
};
use shrimply_rpc::editing::{self as rpc, editing_service_client::EditingServiceClient};
use tokio_util::sync::CancellationToken;
use tonic::{Code, Request, Response, Status, transport::Channel};

use crate::protocol::{BridgeCommand, BuildVersion};
use crate::text;

const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const FLATPAK_INSTANCE_HASH_LENGTH: usize = 16;
const ENDPOINT_PREFIX: &str = "edit2";

#[derive(Debug)]
pub enum BridgeError {
    Transport(String),
    Rejected(String),
    IncompatibleService(ProjectLockOwner),
}

fn transport(error: impl Display) -> BridgeError {
    BridgeError::Transport(error.to_string())
}

fn session_transport(socket: &Path, error: impl Display) -> BridgeError {
    BridgeError::Transport(format!(
        "project session at {}: {error}; inspect state before retrying",
        socket.display()
    ))
}

fn utf8_path(path: &Path) -> Result<&str, BridgeError> {
    path.to_str()
        .ok_or_else(|| BridgeError::Transport("project path must be UTF-8".into()))
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(e) | Self::Rejected(e) => f.write_str(e),
            Self::IncompatibleService(_) => {
                f.write_str("The project is open in an older local editing service.")
            }
        }
    }
}

impl std::error::Error for BridgeError {}

fn runtime_directory() -> Result<PathBuf, String> {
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
    let runtime = shrimply_rpc::client_runtime().map_err(text)?;
    let prefix = format!("{ENDPOINT_PREFIX}-");
    let mut probes = tokio::task::JoinSet::new();
    for entry in entries {
        let entry = entry.map_err(text)?;
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.strip_prefix(&prefix)?.strip_suffix(".sock"))
            .and_then(|n| n.rsplit('-').next()?.parse::<u32>().ok())
        else {
            continue;
        };
        #[cfg(unix)]
        if !entry.file_type().is_ok_and(|k| k.is_socket()) {
            continue;
        }
        let path = entry.path();
        probes.spawn_on(
            async move {
                tokio::time::timeout(WRITE_TIMEOUT, async {
                    session_identity(shrimply_local_ipc::rpc::connect(&path, pid).await.ok()?).await
                })
                .await
                .ok()?
            },
            runtime.handle(),
        );
    }
    let mut sessions: Vec<_> = runtime
        .block_on(probes.join_all())
        .into_iter()
        .flatten()
        .collect();
    sessions.sort_by(|a, b| a.project_path.cmp(&b.project_path));
    Ok(sessions)
}

async fn session_identity(channel: Channel) -> Option<ActiveSession> {
    let mut client = EditingServiceClient::new(channel);
    let req = |path: String| timed_request(rpc::Project { path }, WRITE_TIMEOUT);
    match client.handshake(req(String::new())).await {
        Ok(reply) => {
            let reply = reply.into_inner();
            Some(ActiveSession {
                project_path: reply.project_path?.into(),
                project_name: reply.project_name,
                mode: reply.mode,
            })
        }
        Err(error) if error.code() == Code::FailedPrecondition => {
            let path = error
                .message()
                .strip_prefix("editing service is open for ")?;
            let reply = client.handshake(req(path.into())).await.ok()?.into_inner();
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
        ProjectLockOwner::Flatpak { pid, instance_id } => format!(
            "{prefix}-{}-{pid}.sock",
            &text_digest(instance_id)[..FLATPAK_INSTANCE_HASH_LENGTH]
        ),
    };
    Ok(runtime_directory()?.join(filename))
}

pub struct Bridge {
    project_path: String,
    socket_path: PathBuf,
    channel: Channel,
    pub owner: ProjectLockOwner,
}

impl Bridge {
    pub fn connect(path: &Path) -> Result<Self, BridgeError> {
        let path = normalized_project_path(path);
        if !is_project_path(&path) {
            return Err(BridgeError::Rejected(format!(
                "{} is not a supported project file",
                path.display()
            )));
        }
        let owner = project_lock_record(&path)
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
                session_transport(&socket_path, error)
            }
        })?;
        Ok(Self {
            project_path: utf8_path(&path)?.into(),
            socket_path,
            channel,
            owner,
        })
    }

    #[cfg(target_os = "android")]
    pub fn connect_or_launch(path: &Path) -> Result<Self, BridgeError> {
        Self::connect(path)
    }

    pub fn executable() -> Result<PathBuf, BridgeError> {
        let path = std::env::current_exe().map_err(transport)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            if let Some(original) = path.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
                return Ok(if Path::new("/.flatpak-info").is_file() {
                    PathBuf::from(std::ffi::OsStr::from_bytes(original))
                } else {
                    PathBuf::from("/proc/self/exe")
                });
            }
        }
        Ok(path)
    }

    pub fn request(self, command: BridgeCommand) -> Result<serde_json::Value, BridgeError> {
        self.request_with_timeout(command, RESPONSE_TIMEOUT)
    }

    pub fn version(self) -> Result<BuildVersion, BridgeError> {
        let req = self.project_request(WRITE_TIMEOUT);
        let v = self.call(WRITE_TIMEOUT, None, self.client().version(req))?;
        Ok(BuildVersion {
            version: v.version,
            git_hash: v.git_hash,
            protocol: v.protocol,
            source_time: v.source_time,
        })
    }

    pub fn handshake(self, timeout: Option<Duration>) -> Result<String, BridgeError> {
        let timeout = timeout.unwrap_or(RESPONSE_TIMEOUT);
        let req = self.project_request(timeout);
        self.call(timeout, None, self.client().handshake(req))
            .map(|r| r.mode)
    }

    fn project_request(&self, timeout: Duration) -> Request<rpc::Project> {
        timed_request(
            rpc::Project {
                path: self.project_path.clone(),
            },
            timeout,
        )
    }

    pub fn request_with_timeout(
        self,
        command: BridgeCommand,
        timeout: Duration,
    ) -> Result<serde_json::Value, BridgeError> {
        let presence = matches!(command, BridgeCommand::SessionUpdates(_));
        let msgpack = shrimply_rpc::encode(&command).map_err(|e| self.transport_disconnect(e))?;
        let req = timed_request(
            rpc::Command {
                path: self.project_path.clone(),
                msgpack,
            },
            timeout,
        );
        let mut client = self.client();
        let reply = if presence {
            self.call(timeout, None, client.update_presence(req))?
        } else {
            self.call(timeout, None, client.execute(req))?
        };
        shrimply_rpc::decode(&reply.msgpack).map_err(|e| {
            self.transport_disconnect(format!("invalid project session response: {e}"))
        })
    }

    pub fn waveform(
        &self,
        item: String,
        key: String,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, BridgeError> {
        let mut client = self.client();
        let future = client.waveform(rpc::WaveformRequest {
            path: self.project_path.clone(),
            item,
            key,
        });
        self.call(RESPONSE_TIMEOUT, Some(cancel), future)
            .map(|r| r.bins)
    }

    fn call<T>(
        &self,
        timeout: Duration,
        cancel: Option<&CancellationToken>,
        future: impl Future<Output = Result<Response<T>, Status>>,
    ) -> Result<T, BridgeError> {
        let runtime = shrimply_rpc::client_runtime().map_err(transport)?;
        runtime.block_on(async {
            let timed = async {
                tokio::time::timeout(timeout, future)
                    .await
                    .map_err(|_| timed_out(timeout))?
                    .map(Response::into_inner)
                    .map_err(|e| self.error(e, timeout))
            };
            match cancel {
                Some(cancel) => tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(BridgeError::Transport("Waveform request canceled".into())),
                    result = timed => result,
                },
                None => timed.await,
            }
        })
    }

    fn client(&self) -> EditingServiceClient<Channel> {
        EditingServiceClient::new(self.channel.clone())
            .max_decoding_message_size(rpc::MAX_REPLY_BYTES)
            .max_encoding_message_size(rpc::MAX_COMMAND_BYTES)
    }

    fn transport_disconnect(&self, error: impl Display) -> BridgeError {
        disconnect(&self.socket_path);
        session_transport(&self.socket_path, error)
    }

    fn error(&self, status: Status, timeout: Duration) -> BridgeError {
        match status.code() {
            Code::DeadlineExceeded => timed_out(timeout),
            Code::InvalidArgument
            | Code::FailedPrecondition
            | Code::PermissionDenied
            | Code::Aborted => BridgeError::Rejected(status.message().into()),
            _ => self.transport_disconnect(status),
        }
    }
}

#[cfg(not(target_os = "android"))]
mod desktop {
    use super::*;
    use shrimply_project_document::project::project_lock_owner;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        process::{Child, Command, Stdio},
        time::Instant,
    };

    const START_TIMEOUT: Duration = Duration::from_secs(30);
    const START_POLL_INTERVAL: Duration = Duration::from_millis(100);

    fn poll_until<T>(
        mut check: impl FnMut(bool) -> Result<Option<T>, BridgeError>,
    ) -> Result<T, BridgeError> {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if let Some(value) = check(Instant::now() >= deadline)? {
                return Ok(value);
            }
            std::thread::sleep(START_POLL_INTERVAL);
        }
    }

    #[cfg(target_os = "linux")]
    fn spawn_flatpak(command: &Command) -> Result<u32, BridgeError> {
        use gio::glib::{
            VariantDict,
            variant::{Handle, ToVariant},
        };
        use std::collections::BTreeMap;

        let null = || {
            fs::File::options()
                .read(true)
                .write(true)
                .open("/dev/null")
                .map_err(|e| BridgeError::Transport(format!("could not open /dev/null: {e}")))
        };
        let fds = gio::UnixFDList::from_array([null()?, null()?, null()?]);
        let argv: Vec<_> = std::iter::once(command.get_program())
            .chain(command.get_args())
            .collect();
        let params = (
            Path::new("/"),
            argv,
            BTreeMap::from([(0_u32, Handle(0)), (1, Handle(1)), (2, Handle(2))]),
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
                    Some(&params),
                    None,
                    gio::DBusCallFlags::NONE,
                    WRITE_TIMEOUT.as_millis() as i32,
                    Some(&fds),
                    gio::Cancellable::NONE,
                )
            })
            .map_err(|e| BridgeError::Transport(format!("could not start Flatpak session: {e}")))?;
        reply
            .get::<(u32,)>()
            .map(|(pid,)| pid)
            .ok_or_else(|| BridgeError::Transport("Flatpak returned an invalid session PID".into()))
    }

    impl Bridge {
        pub fn connect_or_launch(path: &Path) -> Result<Self, BridgeError> {
            poll_until(|expired| {
                let error = match Self::connect(path) {
                    Ok(bridge) => return Ok(Some(bridge)),
                    Err(e @ (BridgeError::IncompatibleService(_) | BridgeError::Rejected(_))) => {
                        return Err(e);
                    }
                    Err(error) => error,
                };
                if project_lock_owner(path)
                    .map_err(BridgeError::Transport)?
                    .is_none()
                {
                    return Self::launch(path).map(Some);
                }
                if expired {
                    return Err(error);
                }
                Ok(None)
            })
        }

        fn launch(path: &Path) -> Result<Self, BridgeError> {
            let project_path = std::path::absolute(path).map_err(transport)?;
            let mut command = Command::new(Self::executable()?);
            command
                .args(["project", "serve", "--project"])
                .arg(project_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(target_os = "linux")]
            if Path::new("/.flatpak-info").is_file() {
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
                use windows::Win32::System::Threading::{
                    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
                };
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

        fn wait_for_owner(
            path: &Path,
            pid: u32,
            mut child: Option<Child>,
        ) -> Result<Self, BridgeError> {
            let result = poll_until(|expired| {
                if let Ok(bridge) = Self::connect(path) {
                    return Ok(Some(bridge));
                }
                if let Some(child) = &mut child
                    && let Some(status) = child.try_wait().map_err(transport)?
                    && (project_lock_owner(path).ok().flatten().is_none() || expired)
                {
                    return Err(BridgeError::Transport(format!(
                        "headless session exited with {status}; run shrimply project serve --project {} to inspect startup",
                        path.display()
                    )));
                }
                if expired {
                    return Err(BridgeError::Transport(format!(
                        "headless session PID {pid} did not become ready within {} seconds; inspect its project state before retrying",
                        START_TIMEOUT.as_secs()
                    )));
                }
                Ok(None)
            });
            if let Some(mut child) = child {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            result
        }

        pub fn close(self, if_revision: Option<String>) -> Result<serde_json::Value, BridgeError> {
            let (path, owner, socket) = (
                PathBuf::from(&self.project_path),
                self.owner.clone(),
                self.socket_path.clone(),
            );
            let result = self.request(Self::close_command(if_revision))?;
            Self::finish_close(&path, &owner, Some(&socket), result)
        }

        pub fn close_owned(path: &Path, expected: &ProjectLockOwner) -> Result<(), BridgeError> {
            let path = normalized_project_path(path);
            let owner_changed = || {
                BridgeError::Rejected(
                    "The local service changed. Reopen the project to check its version.".into(),
                )
            };
            match Self::connect(&path) {
                Ok(bridge) if &bridge.owner == expected => return bridge.close(None).map(|_| ()),
                Err(BridgeError::IncompatibleService(owner)) if &owner == expected => (),
                Ok(_) | Err(BridgeError::IncompatibleService(_)) => return Err(owner_changed()),
                Err(error) => return Err(error),
            }

            let socket = endpoint_path(expected, "editing").map_err(BridgeError::Transport)?;
            let io_err = |e| BridgeError::Transport(format!("project session: {e}"));
            let mut stream = shrimply_local_ipc::Stream::connect(&socket).map_err(io_err)?;
            stream
                .set_write_timeout(Some(WRITE_TIMEOUT))
                .and_then(|()| stream.set_read_timeout(Some(START_TIMEOUT)))
                .map_err(io_err)?;
            if project_lock_record(&path)
                .map_err(BridgeError::Transport)?
                .as_ref()
                != Some(expected)
            {
                return Err(owner_changed());
            }
            let project_path = utf8_path(&path)?;
            let req = serde_json::json!({"project_path": project_path, "command": Self::close_command(None)});
            serde_json::to_writer(&mut stream, &req).map_err(transport)?;
            stream.write_all(b"\n").map_err(io_err)?;
            let mut line = String::new();
            BufReader::new(stream)
                .take(64 * 1024)
                .read_line(&mut line)
                .map_err(io_err)?;
            let mut response: serde_json::Value = serde_json::from_str(&line).map_err(transport)?;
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

        fn close_command(if_revision: Option<String>) -> BridgeCommand {
            BridgeCommand::Execute(crate::protocol::ApiCall {
                name: "project_close".into(),
                arguments: serde_json::json!({}),
                dry_run: false,
                if_revision,
            })
        }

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
            poll_until(|expired| {
                if project_lock_owner(path)
                    .map_err(BridgeError::Transport)?
                    .as_ref()
                    != Some(owner)
                {
                    return Ok(Some(()));
                }
                if expired {
                    return Err(BridgeError::Transport(
                        "project session accepted close but has not released the project within 30 seconds".into(),
                    ));
                }
                Ok(None)
            })?;
            result
                .as_object_mut()
                .expect("close response is an object")
                .remove("closing");
            result["closed"] = serde_json::json!(true);
            Ok(result)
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

fn channel_cache() -> MutexGuard<'static, Option<(PathBuf, Channel)>> {
    static EDITING_CHANNEL: Mutex<Option<(PathBuf, Channel)>> = Mutex::new(None);
    EDITING_CHANNEL.lock().expect("editing RPC channel")
}

pub fn disconnect(path: &Path) {
    let mut cache = channel_cache();
    if cache.as_ref().is_some_and(|(endpoint, _)| endpoint == path) {
        cache.take();
    }
}

fn connect_channel(path: &Path, owner_pid: u32) -> Result<Channel, String> {
    if let Some((_, channel)) = channel_cache()
        .as_ref()
        .filter(|(endpoint, _)| endpoint == path)
    {
        return Ok(channel.clone());
    }
    let channel = shrimply_rpc::client_runtime()
        .map_err(text)?
        .block_on(shrimply_local_ipc::rpc::connect(path, owner_pid))
        .map_err(text)?;
    *channel_cache() = Some((path.to_owned(), channel.clone()));
    Ok(channel)
}
