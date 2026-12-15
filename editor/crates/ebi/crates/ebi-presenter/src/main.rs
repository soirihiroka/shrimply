mod player;
mod window;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("Ebi Presenter supports Linux and macOS");

use player::Player;
use std::{path::Path, process::ExitCode};

const USAGE: &str = "Usage: ebi-presenter <deck.ebi>";

async fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next().ok_or(USAGE)?;
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    match arg.to_str() {
        Some("--help" | "-h") => println!(
            "{USAGE}\nRight, Page Down, or Space go forward. Left or Page Up go back. F11 toggles fullscreen."
        ),
        Some("--version" | "-V") => println!("ebi-presenter {}", env!("CARGO_PKG_VERSION")),
        _ => {
            let (name, player) = Player::open(Path::new(&arg)).await?;
            window::run(&format!("{name} — Ebi Presenter"), player)?;
        }
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
