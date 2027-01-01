//! Copilot's stdio transport and Ebi completion documents.
pub mod client;
use ebi_lsp::{TextDocument, file_uri, transport};
use serde_json::{Value, json};
use std::{
    io::BufReader,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
};

const QUEUE_CAPACITY: usize = 32;

pub fn settings() -> Value {
    json!({"telemetry":{"telemetryLevel":"off"}})
}

pub fn saved_login_request() -> (&'static str, Value) {
    ("checkStatus", json!({"options":{"localChecksOnly":true}}))
}

pub fn saved_login(result: &Value) -> bool {
    matches!(result["status"].as_str(), Some("OK" | "MaybeOK"))
}

pub fn device_login(result: &Value) -> Option<(&str, &Value)> {
    let command = &result["command"];
    let code = result["userCode"].as_str()?;
    (command["command"] == "github.copilot.finishDeviceFlow").then_some((code, command))
}

pub fn complete_login(result: &Value) -> bool {
    !result["user"].is_null()
        || matches!(
            result["status"].as_str(),
            Some("OK" | "SignedIn" | "AlreadySignedIn")
        )
}

pub struct Process {
    child: Child,
    workspace: tempfile::TempDir,
    outgoing: async_channel::Sender<Value>,
    incoming: async_channel::Receiver<Result<Value, String>>,
    inline_disabled: PathBuf,
}

impl Process {
    pub fn start(config: &Path, existing_profile_only: bool) -> Result<Self, String> {
        if existing_profile_only && !config.is_dir() {
            return Err("No saved Copilot profile.".into());
        }
        std::fs::create_dir_all(config).map_err(|error| error.to_string())?;
        let workspace = tempfile::Builder::new()
            .prefix("shrimply-copilot-")
            .tempdir()
            .map_err(|error| error.to_string())?;
        let mut command =
            Command::new(executable(config).ok_or("Copilot language server is not installed.")?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            use windows::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW.0);
        }
        let mut child = command
            .arg("--stdio")
            .current_dir(workspace.path())
            .env("XDG_CONFIG_HOME", config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("copilot-language-server: {error}"))?;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let mut stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        let (outgoing, writes) = async_channel::bounded(QUEUE_CAPACITY);
        let (reads, incoming) = async_channel::bounded(QUEUE_CAPACITY);

        thread::spawn(move || {
            while let Ok(message) = writes.recv_blocking() {
                if transport::write(&mut stdin, &message).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            loop {
                match transport::read(&mut stdout) {
                    Ok(Some(message)) => {
                        if reads.send_blocking(Ok(message)).is_err() {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        let _ = reads.send_blocking(Err(error));
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            workspace,
            outgoing,
            incoming,
            inline_disabled: config.with_file_name("copilot-inline-suggestions-disabled"),
        })
    }

    pub fn inline_enabled(&self) -> bool {
        !self.inline_disabled.is_file()
    }

    pub fn set_inline_enabled(&self, enabled: bool) -> std::io::Result<()> {
        if enabled {
            match std::fs::remove_file(&self.inline_disabled) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            std::fs::File::create(&self.inline_disabled).map(drop)
        }
    }

    pub fn initialize(&self, version: &str) -> Result<Value, String> {
        let workspace = file_uri(self.workspace.path())?;
        Ok(json!({
            "processId": std::process::id(),
            "workspaceFolders": [{"uri": workspace, "name": "Shrimply Ebi"}],
            "capabilities": {
                "workspace": {"workspaceFolders": true, "configuration": true},
                "window": {"showDocument": {"support": true}},
                "general": {"positionEncodings": ["utf-16"]}
            },
            "clientInfo": {"name": "Shrimply", "version": version},
            "initializationOptions": {
                "editorInfo": {"name": "Shrimply", "version": version},
                "editorPluginInfo": {"name": "Shrimply", "version": version}
            }
        }))
    }

    pub fn document_uri(&self, view: u64) -> Result<String, String> {
        file_uri(&self.workspace.path().join(format!("document-{view}.ebi")))
    }

    pub fn send(&self, message: Value) -> Result<(), String> {
        self.outgoing
            .try_send(message)
            .map_err(|error| error.to_string())
    }

    pub fn incoming(&self) -> async_channel::Receiver<Result<Value, String>> {
        self.incoming.clone()
    }
}

const SERVER: &str = if cfg!(windows) {
    "copilot-language-server.exe"
} else {
    "copilot-language-server"
};

pub fn install_path(config: &Path) -> PathBuf {
    config
        .with_file_name("npm")
        .join(std::env::consts::ARCH)
        .join(SERVER)
}

pub fn executable(config: &Path) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let directories = std::env::split_paths(&path).filter(|dir| dir.is_absolute());
    #[cfg(target_os = "macos")]
    let directories = directories
        .chain(std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".bun/bin")))
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    directories
        .map(|dir| dir.join(SERVER))
        .chain([install_path(config)])
        .find(|path| {
            let Ok(metadata) = path.metadata() else {
                return false;
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o111 == 0 {
                    return false;
                }
            }
            metadata.is_file()
        })
}

impl Drop for Process {
    fn drop(&mut self) {
        self.outgoing.close();
        self.incoming.close();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct CompletionDocument {
    document: TextDocument,
    prefix_bytes: usize,
    caret: usize,
}

impl CompletionDocument {
    pub fn new(prefix: String, source: &str, caret: usize, version: i64) -> Option<Self> {
        let prefix_bytes = prefix.len();
        if !source.is_char_boundary(caret) {
            return None;
        }
        Some(Self {
            document: TextDocument::new(prefix + source, version),
            prefix_bytes,
            caret: prefix_bytes + caret,
        })
    }

    pub fn text(&self) -> &str {
        &self.document.text
    }

    pub fn version(&self) -> i64 {
        self.document.version
    }

    pub fn source_with(&self, insertion: &str) -> String {
        let mut source = String::from(&self.document.text[self.prefix_bytes..]);
        source.insert_str(self.caret - self.prefix_bytes, insertion);
        source
    }

    pub fn position(&self) -> Value {
        self.document.position(self.caret)
    }

    pub fn end(&self) -> Value {
        self.document.position(self.document.text.len())
    }

    /// Preview only insertions. A replacement may repeat existing text on either
    /// side of the caret, but it must preserve all of that text.
    pub fn insertion(&self, item: &Value) -> Option<String> {
        let range = &item["range"];
        let (start, end) = if range.is_null() {
            (self.caret, self.caret)
        } else {
            (
                self.document.offset(&range["start"]).ok()?,
                self.document.offset(&range["end"]).ok()?,
            )
        };
        if !(self.prefix_bytes <= start && start <= self.caret && self.caret <= end) {
            return None;
        }
        let text = item["insertText"]
            .as_str()?
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let text = text
            .strip_prefix(&self.document.text[start..self.caret])?
            .strip_suffix(&self.document.text[self.caret..end])?;
        if text.trim().is_empty() || text.contains('\0') || text.len() > 4096 {
            return None;
        }
        Some(text.to_owned())
    }
}
