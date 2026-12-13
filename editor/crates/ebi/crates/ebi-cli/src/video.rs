//! Exact-time Ebi video export with the host GPU encoder or standalone FFmpeg.
use crate::{Args, attach_report, parent_dir, prepare_scene};
use ebi_lang::Prepared;
use ebi_render::Renderer;
use std::{
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

const MAX_VIDEO_FRAMES: u64 = 1_000_000;
const MAX_ENCODER_DIAGNOSTIC: u64 = 16_384;

pub type NativeExport = fn(VideoExport<'_>) -> Result<String, String>;

pub struct VideoExport<'a> {
    pub source: &'a Path,
    pub output: &'a Path,
    pub frames: u64,
    pub prepared: Prepared,
}

struct HardwareEncoder {
    name: &'static str,
    device: &'static [&'static str],
    output: &'static [&'static str],
}

const ENCODERS: &[HardwareEncoder] = &[
    HardwareEncoder {
        name: "h264_nvenc",
        device: &[],
        output: &["-pix_fmt", "yuv420p"],
    },
    HardwareEncoder {
        name: "h264_videotoolbox",
        device: &[],
        output: &["-allow_sw", "0", "-pix_fmt", "yuv420p"],
    },
    HardwareEncoder {
        name: "h264_vaapi",
        device: &["-init_hw_device", "vaapi=va", "-filter_hw_device", "va"],
        output: &["-vf", "format=nv12,hwupload"],
    },
];

pub(super) fn render(
    prepared: Prepared,
    args: &Args,
    lint: &ebi_lang::LintReport,
    native: Option<NativeExport>,
) -> Result<(), String> {
    if args.time.is_some() || args.frame != 0 {
        return Err(
            "video renders the whole timeline; --time and --frame select a single PNG with render"
                .into(),
        );
    }
    let output = args
        .output
        .as_deref()
        .ok_or("video requires --output PATH.mp4")?;
    if output.extension().and_then(|s| s.to_str()) != Some("mp4") {
        return Err("video supports H.264 MP4; use an .mp4 output path".into());
    }
    if let Ok(canon) = output.canonicalize() {
        let root = parent_dir(&args.path);
        if prepared.dependencies.keys().any(|dep| {
            root.join(ebi_lang::source::dependency_path(dep))
                .canonicalize()
                .is_ok_and(|input| input == canon)
        }) {
            return Err(format!(
                "Video export would overwrite a scene input: {}",
                canon.display()
            ));
        }
    }
    let animation = &prepared.animation;
    let (rate, width, height) = (animation.rate, animation.width, animation.height);
    if width < 2 || height < 2 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err("H.264 yuv420p requires even width and height, each at least 2 pixels".into());
    }
    let duration = args
        .duration
        .or_else(|| (!animation.indefinite).then_some(animation.duration))
        .ok_or("this timeline waits forever; provide --duration 10s to render a finite video")?;
    let frames = ebi_core::math::frame_count(duration, rate)?;
    if frames == 0 || frames > MAX_VIDEO_FRAMES {
        return Err(format!(
            "video needs 1..={MAX_VIDEO_FRAMES} frames, got {frames}"
        ));
    }
    let (statistics, performance) = (prepared.statistics.clone(), prepared.performance.clone());
    let (encoder, started) = if let Some(export) = native {
        if args.ffmpeg.is_some() {
            return Err("--ffmpeg is available in the standalone ebi executable".into());
        }
        let started = Instant::now();
        let encoder = export(VideoExport {
            source: &args.path,
            output,
            frames,
            prepared,
        })?;
        (encoder, started)
    } else {
        encode(&prepared, output, args.ffmpeg.as_deref(), frames)?
    };
    let result = attach_report(
        serde_json::json!({
            "ok": true, "output": output, "encoder": encoder, "frames": frames,
            "rate": rate.to_string(), "duration": duration.to_string(),
            "render_micros": started.elapsed().as_micros(), "width": width, "height": height,
        }),
        &statistics,
        &performance,
        &lint.diagnostics,
    );
    println!("{result}");
    Ok(())
}

fn ffmpeg_cmd(executable: &Path, codec: &HardwareEncoder) -> Command {
    let mut cmd = Command::new(executable);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(codec.device);
    cmd
}

fn ffmpeg(
    override_path: Option<&Path>,
    size: &str,
    rate: &str,
) -> Result<(PathBuf, &'static HardwareEncoder), String> {
    let executable = override_path.map(Path::to_owned).unwrap_or_else(|| {
        let bundled = std::env::current_exe().ok().map(|app| {
            app.with_file_name(format!("shrimply-ffmpeg{}", std::env::consts::EXE_SUFFIX))
        });
        let dev = std::env::var_os("FFMPEG_DIR").map(|prefix| {
            PathBuf::from(prefix).join(if cfg!(windows) {
                "tools/ffmpeg/ffmpeg.exe"
            } else {
                "bin/ffmpeg"
            })
        });
        bundled
            .into_iter()
            .chain(dev)
            .find(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("ffmpeg"))
    });
    let probe = Command::new(&executable)
        .arg("-encoders")
        .output()
        .map_err(|e| {
            format!("could not start FFmpeg: {e}; install ffmpeg or pass --ffmpeg PATH")
        })?;
    let banner = String::from_utf8_lossy(&probe.stderr);
    if !probe.status.success() {
        return Err(format!(
            "could not query FFmpeg encoders at {} ({}): {}",
            executable.display(),
            probe.status,
            banner.trim()
        ));
    }
    let expected = include_str!("../../../../../../external/ffmpeg/RELEASE").trim();
    let version = banner
        .lines()
        .find_map(|l| l.strip_prefix("ffmpeg version "))
        .and_then(|l| l.split_ascii_whitespace().next())
        .unwrap_or("unknown");
    if version.strip_prefix('n').unwrap_or(version) != expected {
        return Err(format!(
            "expected FFmpeg {expected}, found {version} at {}; pass --ffmpeg PATH",
            executable.display()
        ));
    }
    let listing = String::from_utf8_lossy(&probe.stdout);
    let mut failures = Vec::new();
    for encoder in ENCODERS {
        if !listing
            .lines()
            .any(|l| l.split_ascii_whitespace().nth(1) == Some(encoder.name))
        {
            continue;
        }
        let probe = ffmpeg_cmd(&executable, encoder)
            .args(["-f", "lavfi", "-i"])
            .arg(format!("color=size={size}:rate={rate},format=rgba"))
            .args(["-frames:v", "1", "-c:v", encoder.name])
            .args(encoder.output)
            .args(["-f", "null", "-"])
            .output()
            .map_err(|e| format!("could not probe {}: {e}", encoder.name))?;
        if probe.status.success() {
            return Ok((executable, encoder));
        }
        failures.push(format!(
            "{}: {}",
            encoder.name,
            String::from_utf8_lossy(&probe.stderr).trim()
        ));
    }
    Err(format!(
        "No usable hardware H.264 encoder for {size} at {rate} fps. {}",
        failures.join("\n")
    ))
}

fn encode(
    prepared: &Prepared,
    output: &Path,
    ffmpeg_override: Option<&Path>,
    frames: u64,
) -> Result<(String, Instant), String> {
    let mut renderer = Renderer::default();
    let (scene, mut options) = prepare_scene(prepared, &mut renderer)?;
    options.encode_png = false;
    renderer.record(&scene, scene.animation().frame_time(0)?, &options)?;
    let temporary = tempfile::Builder::new()
        .prefix(".ebi-video-")
        .suffix(".mp4")
        .tempfile_in(parent_dir(output))
        .map_err(|e| format!("video output: {e}"))?;
    let mut errors = tempfile::tempfile().map_err(|e| e.to_string())?;
    let (size, fps) = (
        format!("{}x{}", options.width, options.height),
        prepared.animation.rate.to_string(),
    );
    let (executable, codec) = ffmpeg(ffmpeg_override, &size, &fps)?;
    let mut encoder = ffmpeg_cmd(&executable, codec)
        .args([
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &size,
            "-framerate",
            &fps,
            "-i",
            "pipe:0",
            "-an",
            "-c:v",
            codec.name,
        ])
        .args(codec.output)
        .args(["-movflags", "+faststart", "-f", "mp4"])
        .arg(temporary.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(errors.try_clone().map_err(|e| e.to_string())?))
        .spawn()
        .map_err(|e| format!("could not start FFmpeg encoder: {e}"))?;
    let started = Instant::now();
    let result = (|| {
        let mut input = encoder.stdin.take().ok_or("FFmpeg stdin unavailable")?;
        for index in 0..frames {
            let frame =
                renderer.render_opaque(&scene, scene.animation().frame_time(index)?, &options)?;
            input
                .write_all(&frame.rgba)
                .map_err(|e| format!("FFmpeg frame {index}: {e}"))?;
        }
        Ok::<_, String>(())
    })();
    if result.is_err() {
        let _ = encoder.kill();
    }
    let status = encoder
        .wait()
        .map_err(|e| format!("FFmpeg wait failed: {e}"))?;
    if !status.success() || result.is_err() {
        errors.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut diag = String::new();
        errors
            .take(MAX_ENCODER_DIAGNOSTIC)
            .read_to_string(&mut diag)
            .map_err(|e| e.to_string())?;
        return Err(format!(
            "video encoding failed ({status}): {}\n{}",
            result.err().unwrap_or_default(),
            diag.trim()
        ));
    }
    temporary
        .persist(output)
        .map_err(|e| format!("cannot publish video: {e}"))?;
    Ok((codec.name.to_owned(), started))
}
