#![recursion_limit = "256"]

use std::{ffi::OsString, path::Path};

mod agent;
mod catalog;
mod lsp;
mod playback;
mod render;
mod render_options;
mod search;

/// Handle commands before GUI startup, leaving ordinary project launching intact.
pub fn run_if_requested() -> Option<u8> {
    let mut arguments = std::env::args_os().peekable();
    let program = arguments.next()?;
    let executable = Path::new(&program).file_name().unwrap_or_default();
    #[cfg(windows)]
    let ebi = executable.eq_ignore_ascii_case("ebi") || executable.eq_ignore_ascii_case("ebi.exe");
    #[cfg(not(windows))]
    let ebi = executable == "ebi";
    if !ebi && arguments.peek().is_some_and(|name| name == "codecs") {
        arguments.next();
        return Some(ebi_cli::run_codecs(arguments));
    }
    if !ebi {
        let name = arguments.peek()?.to_str().unwrap_or_default();
        if !(name.starts_with('-')
            || matches!(name, "cli" | "schema")
            || shrimply_editing_api::commands::COMMANDS
                .iter()
                .any(|definition| definition.path.split_whitespace().next() == Some(name)))
        {
            return None;
        }
    }
    #[cfg(windows)]
    if std::env::var_os("CUDA_MODULE_LOADING").is_none() {
        // Before diagnostics, native libraries, or the editing runtime start threads.
        unsafe { std::env::set_var("CUDA_MODULE_LOADING", "EAGER") };
    }
    Some(if ebi {
        run_ebi(arguments.collect())
    } else {
        agent::run(
            std::iter::once(OsString::from("shrimply"))
                .chain(arguments)
                .collect(),
        )
    })
}

fn run_ebi(arguments: Vec<OsString>) -> u8 {
    ebi_cli::run_with_video_export(arguments, Some(render::export_ebi))
}
