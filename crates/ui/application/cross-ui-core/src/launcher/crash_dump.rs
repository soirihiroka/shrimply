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
    dump.write_all(String::from_utf8_lossy(&output).as_bytes())?;
    dump.flush()?;
    dump.keep()
        .map(|(_, path)| path)
        .map_err(|error| error.error)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn crash_dump_preserves_native_exception_and_skips_success_and_cancellation() {
        let count = || {
            let directory = shrimply_path_core::config_directory().join("crash-reports");
            fs::read_dir(directory).map_or(0, |files| files.count())
        };
        let baseline = count();
        let shell = |script: &str| {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", script]);
            EditorProcess::spawn(command).unwrap().wait().unwrap()
        };
        assert!(matches!(shell("exit 0"), EditorExit::Closed));
        assert!(matches!(shell("exit 2"), EditorExit::Canceled));
        assert_eq!(count(), baseline);

        let native = std::env::var_os("SHRIMPLY_TEST_NATIVE_CRASH").unwrap();
        let command = Command::new(&native);
        let result = EditorProcess::spawn(command).unwrap().wait().unwrap();
        let EditorExit::Stopped {
            dump: Some(path), ..
        } = result
        else {
            panic!("Expected a dump after the native exception");
        };
        assert_eq!(count(), baseline + 1);
        let dump = fs::read_to_string(&path).unwrap();
        assert!(dump.contains("Shrimply "), "{dump}");
        assert!(dump.contains("no common ancestor"), "{dump}");
        assert!(dump.contains("NSLayoutConstraint setActive"), "{dump}");
        assert!(dump.contains("SIGABRT"), "{dump}");
        fs::remove_file(path).unwrap();

        let mut command = Command::new(native);
        command.arg("attached");
        assert!(matches!(
            EditorProcess::spawn(command).unwrap().wait().unwrap(),
            EditorExit::Closed
        ));
        assert_eq!(count(), baseline);
    }
}
