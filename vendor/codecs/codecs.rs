// SPDX-License-Identifier: MIT

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const USAGE: &str = "Usage: shrimply-codecs <command>\n\
    \n  braw INPUT.braw OUTPUT.mkv              Decode BRAW to 16-bit lossless video\n\
      fdk-aac INPUT OUTPUT.m4a [BITRATE]      Encode AAC-LC (default 192000 bit/s)\n\
      shrimply-aac INPUT.f32 OUTPUT.aac RATE BITRATE\n\
                                               Encode stereo f32le to ADTS AAC-LC";

fn main() -> std::process::ExitCode {
    match run(&env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[std::ffi::OsString]) -> Result<(), Box<dyn std::error::Error>> {
    let Some(command) = arguments.first() else {
        println!("{USAGE}");
        return Ok(());
    };
    if command == "--help" || command == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    let directory = env::current_exe()?;
    let directory = directory
        .parent()
        .ok_or("Cannot locate the codec package")?;
    let [_, input, output, options @ ..] = arguments else {
        return Err(USAGE.into());
    };
    let input = fs::canonicalize(input)?;
    let output = Path::new(output);
    let (extension, encode) = match command.to_str() {
        Some("braw") if options.is_empty() => ("mkv", Encoding::Braw),
        Some("fdk-aac") if options.len() <= 1 => {
            let bitrate = options
                .first()
                .map_or(Some("192000"), |value| value.to_str());
            let bitrate = bitrate
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|value| *value > 0)
                .ok_or("BITRATE must be positive bits per second")?;
            ("m4a", Encoding::Fdk(bitrate))
        }
        Some("shrimply-aac") if options.len() == 2 => ("aac", Encoding::Shrimply(options)),
        _ => return Err(USAGE.into()),
    };
    if !output
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err(format!("This encoder requires a .{extension} output").into());
    }
    if output.try_exists()? {
        return Err(format!("Output already exists: {}", output.display()).into());
    }
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = format!(".shrimply-codecs-{}", std::process::id());
    let work = parent.join(name);
    fs::create_dir(&work)?;
    let work = WorkDirectory(work);
    let temporary = work.0.join(format!("output.{extension}"));
    match encode {
        Encoding::Braw => braw(directory, &input, &temporary)?,
        Encoding::Fdk(bitrate) => checked(
            Command::new(tool(directory, "shrimply-ffmpeg-fdk"))
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-xerror",
                    "-i",
                ])
                .arg(&input)
                .args([
                    "-map",
                    "0:a:0",
                    "-c:a",
                    "libfdk_aac",
                    "-profile:a",
                    "aac_low",
                    "-b:a",
                ])
                .arg(bitrate.to_string())
                .arg(&temporary),
        )?,
        Encoding::Shrimply(options) => checked(
            Command::new(tool(directory, "shrimply-aac"))
                .arg(&input)
                .arg(&temporary)
                .args(options),
        )?,
    }
    // Publish only after both processes have succeeded, and never replace an existing file.
    fs::hard_link(&temporary, output).map_err(|error| {
        format!("Could not publish {}: {error}. Use an output directory on a filesystem that supports hard links.", output.display())
    })?;
    Ok(())
}

enum Encoding<'a> {
    Braw,
    Fdk(u32),
    Shrimply(&'a [std::ffi::OsString]),
}

struct WorkDirectory(PathBuf);

impl Drop for WorkDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tool(directory: &Path, name: &str) -> PathBuf {
    directory.join(format!("{name}{}", env::consts::EXE_SUFFIX))
}

fn checked(command: &mut Command) -> Result<(), Box<dyn std::error::Error>> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .map_err(|error| format!("Could not start {name}: {error}"))?;
    if !status.success() {
        return Err(format!("{name} failed ({status})").into());
    }
    Ok(())
}

fn braw(directory: &Path, input: &Path, output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let probe = Command::new(env::var_os("FFPROBE").unwrap_or_else(|| "ffprobe".into()))
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=avg_frame_rate",
            "-of",
            "csv=p=0",
        ])
        .arg(input)
        .output()?;
    if !probe.status.success() {
        return Err(format!(
            "Could not probe BRAW: {}",
            String::from_utf8_lossy(&probe.stderr)
        )
        .into());
    }
    let rate = std::str::from_utf8(&probe.stdout)?.trim();
    let rate_component = |value: &str| value.parse::<u32>().is_ok_and(|value| value > 0);
    if !rate
        .split_once('/')
        .is_some_and(|(num, den)| rate_component(num) && rate_component(den))
    {
        return Err("BRAW has no positive frame rate".into());
    }
    let runtime = env::var_os("BRAW_RUNTIME_DIR")
        .map_or_else(|| directory.join("BlackmagicRawAPI"), PathBuf::from);
    let mut decoder = Command::new(tool(directory, "shrimply-braw"))
        .arg(input)
        .arg(runtime)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let frames = decoder
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Missing BRAW decoder pipe"))?;
    let encoded = checked(
        Command::new(env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-xerror",
                "-f",
                "image2pipe",
                "-c:v",
                "ppm",
                "-framerate",
                rate,
                "-i",
                "pipe:0",
                "-i",
            ])
            .arg(input)
            .args([
                "-map", "0:v:0", "-map", "1:a?", "-c:v", "ffv1", "-pix_fmt", "gbrp16le", "-c:a",
                "copy",
            ])
            .arg(output)
            .stdin(frames),
    );
    if encoded.is_err() {
        let _ = decoder.kill();
    }
    let status = decoder.wait();
    encoded?;
    if !status?.success() {
        return Err("Blackmagic RAW decoding failed".into());
    }
    Ok(())
}
