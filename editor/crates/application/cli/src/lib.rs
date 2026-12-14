#![recursion_limit = "256"]

use std::{ffi::OsString, fmt::Display, path::Path};

mod agent;
mod catalog;
mod lsp;
mod manim_text;
mod render;
mod search;

pub(crate) fn err_str(error: impl Display) -> String {
    error.to_string()
}

/// Handle commands before GUI startup, leaving ordinary project launching intact.
pub fn run_if_requested() -> Option<u8> {
    let mut arguments = std::env::args_os().peekable();
    let program = arguments.next()?;
    let executable = Path::new(&program).file_name().unwrap_or_default();
    #[cfg(windows)]
    let ebi = executable.eq_ignore_ascii_case("ebi") || executable.eq_ignore_ascii_case("ebi.exe");
    #[cfg(not(windows))]
    let ebi = executable == "ebi";
    if !ebi {
        let name = arguments.peek()?.to_str().unwrap_or_default();
        if name == "--manim-text" {
            return Some(match manim_text::render() {
                Ok(()) => 0,
                Err(error) => {
                    eprintln!("{error}");
                    1
                }
            });
        }
        if !(name.starts_with('-')
            || matches!(name, "cli" | "schema")
            || shrimply_editing_api::commands::COMMANDS
                .iter()
                .any(|def| def.path.split_whitespace().next() == Some(name)))
        {
            return None;
        }
    }
    #[cfg(windows)]
    if std::env::var_os("CUDA_MODULE_LOADING").is_none() {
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
