use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};

use tempfile::NamedTempFile;

pub const EDITOR_STOPPED_HEADING: &str = "Editor Stopped Unexpectedly";
pub const SHOW_DUMP_LABEL: &str = "Show Dump";
const MAX_DIAGNOSTICS_BYTES: u64 = 1024 * 1024;

pub struct EditorProcess {
    child: Child,
    diagnostics: io::Result<NamedTempFile>,
}

pub enum EditorExit {
    Closed,
    Canceled,
    Stopped {
        message: String,
        dump: Option<PathBuf>,
    },
}

impl EditorProcess {
    pub(super) fn spawn(mut command: Command) -> io::Result<Self> {
        // Capture native stderr too. A regular file can still be written during
        // a fatal signal and doesn't depend on a live pipe reader.
        let diagnostics = NamedTempFile::new().and_then(|file| {
            command.stderr(Stdio::from(file.reopen()?));
            Ok(file)
        });
        let child = command.spawn()?;
        Ok(Self { child, diagnostics })
    }

    pub fn wait(mut self) -> io::Result<EditorExit> {
        let status = self.child.wait()?;
        if status.success() {
            return Ok(EditorExit::Closed);
        }
        if status.code() == Some(i32::from(super::EDITOR_OPEN_CANCELED_EXIT_CODE)) {
            return Ok(EditorExit::Canceled);
        }
        eprintln!("editor exited with {status}");
        let (message, dump) = match self.diagnostics.and_then(|mut diagnostics| {
            save_dump(diagnostics.as_file_mut(), status, self.child.id())
        }) {
            Ok(path) => (
                shrimply_i18n::text("A crash dump was saved on this device.").into_owned(),
                Some(path),
            ),
            Err(error) => (
                format!(
                    "{} {error}",
                    shrimply_i18n::text("Could not save the crash dump.")
                ),
                None,
            ),
        };
        Ok(EditorExit::Stopped { message, dump })
    }
}

fn save_dump(diagnostics: &mut fs::File, status: ExitStatus, pid: u32) -> io::Result<PathBuf> {
    let directory = shrimply_path_core::config_directory().join("crash-reports");
    fs::create_dir_all(&directory)?;
    let mut dump = tempfile::Builder::new()
        .prefix("shrimply-crash-")
        .suffix(".txt")
        .tempfile_in(directory)?;
    writeln!(dump, "Shrimply {}", super::version())?;
    writeln!(
        dump,
        "Platform: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )?;
    writeln!(dump, "Editor PID: {pid}\nExit: {status}\n")?;
    let start = diagnostics
        .metadata()?
        .len()
        .saturating_sub(MAX_DIAGNOSTICS_BYTES);
    if start != 0 {
        writeln!(dump, "Earlier output was omitted.\n")?;
    }
    diagnostics.seek(SeekFrom::Start(start))?;
    let mut output = Vec::new();
    diagnostics
        .take(MAX_DIAGNOSTICS_BYTES)
        .read_to_end(&mut output)?;
    let output = String::from_utf8_lossy(&output);
    // Keep the first failure and its backtrace visible even in truncated copies.
    let (earlier, crash) = output.split_at(output.find("shrimply crash: ").unwrap_or(0));
    dump.write_all(crash.as_bytes())?;
    if !earlier.is_empty() {
        write!(dump, "\nEarlier output\n{earlier}")?;
    }
    dump.flush()?;
    dump.keep()
        .map(|(_, path)| path)
        .map_err(|error| error.error)
}
