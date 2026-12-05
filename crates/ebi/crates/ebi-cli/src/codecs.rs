use std::{ffi::OsString, path::PathBuf, process::Command};

pub fn run(arguments: impl IntoIterator<Item = OsString>) -> u8 {
    let tool = std::env::var_os("SHRIMPLY_CODEC_DIR")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(format!("shrimply-codecs{}", std::env::consts::EXE_SUFFIX));
    match Command::new(&tool).args(arguments).status() {
        Ok(status) => status
            .code()
            .and_then(|code| code.try_into().ok())
            .unwrap_or(1),
        Err(error) => {
            eprintln!(
                "Could not start {}: {error}. Install the separate codec package or set SHRIMPLY_CODEC_DIR.",
                tool.display()
            );
            1
        }
    }
}
