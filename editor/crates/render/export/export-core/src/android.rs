//! MediaCodec adapter for the shared export pipeline and Vulkan compositor.
use crate::video::{self as core, ExportSettings, ExportVideoCodec, VideoBackend};
use core::settings::VideoEncoder;
use ffmpeg_next::{
    self as ffmpeg,
    format::{Pixel, context::StreamIo},
    sys,
};
use shrimply_preview_render_vulkan::{Compositor, Rendered};
use shrimply_project_document::project::Project;
use std::{
    fs::File,
    io::{self, Seek, Write},
    os::fd::AsRawFd,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

const MEDIA_CODEC_INPUTS: [Pixel; 2] = [Pixel::NV12, Pixel::YUV420P];

#[derive(serde::Deserialize)]
pub struct EncoderNames {
    hardware: [Option<String>; 2],
    software: [Option<String>; 2],
}

static ENCODER_NAMES: OnceLock<EncoderNames> = OnceLock::new();

pub fn set_encoder_names(names: EncoderNames) {
    ENCODER_NAMES.get_or_init(|| names);
}

fn encoder_name(encoder: VideoEncoder) -> Option<&'static str> {
    let names = ENCODER_NAMES.get()?;
    let format = encoder.format();
    let list = if format.hardware {
        &names.hardware
    } else {
        &names.software
    };
    match format.codec {
        ExportVideoCodec::H264 => list[0].as_deref(),
        ExportVideoCodec::H265 => list[1].as_deref(),
        _ => None,
    }
}

pub fn settings_backend() -> &'static core::settings::Encoders {
    static ENCODERS: OnceLock<core::settings::Encoders> = OnceLock::new();
    ENCODERS.get_or_init(|| {
        core::settings::Encoders::probe(|encoder| {
            let Some(name) = encoder_name(encoder) else {
                return false;
            };
            MEDIA_CODEC_INPUTS.into_iter().any(|pixel| {
                let attempt = core::probe_encoder(encoder.format().ffmpeg, pixel, |_, options| {
                    set_input_options(options, name);
                    options.set("bitrate_mode", "vbr");
                    Ok(())
                });
                if let Err(error) = &attempt {
                    tracing::debug!(name, ?pixel, %error, "MediaCodec input probe failed");
                }
                attempt.is_ok()
            })
        })
    })
}

fn set_input_options(options: &mut ffmpeg::Dictionary<'static>, name: &str) {
    options.set("codec_name", name);
    options.set("ndk_codec", "1");
    options.set("pts_as_dts", "0");
}

fn open_project_encoder(
    project: &Project,
    settings: &ExportSettings,
    pixel: Pixel,
) -> Result<core::OpenVideoEncoder, String> {
    core::open_video_encoder(
        settings.video_encoder.format().ffmpeg,
        |encoder, options| {
            core::configure_video_encoder(encoder, project, settings, pixel, false)?;
            unsafe {
                let ctx = &mut *encoder.as_mut_ptr();
                if settings.b_frames > 0 {
                    if settings.video_encoder.codec() == ExportVideoCodec::H264 {
                        ctx.profile = sys::AV_PROFILE_H264_MAIN;
                    }
                    ctx.strict_std_compliance = sys::FF_COMPLIANCE_EXPERIMENTAL;
                }
                if settings.rate_control == core::ExportRateControl::ConstantQp {
                    ctx.qmin = settings.constant_qp as i32;
                    ctx.qmax = settings.constant_qp as i32;
                }
            }
            let name = encoder_name(settings.video_encoder)
                .ok_or("No MediaCodec encoder for this format")?;
            set_input_options(options, name);
            options.set(
                "bitrate_mode",
                if settings.rate_control == core::ExportRateControl::ConstantBitrate {
                    "cbr"
                } else {
                    "vbr"
                },
            );
            Ok(())
        },
    )
}

#[derive(Default)]
struct Backend {
    buffer_format: Option<Pixel>,
    scaler: Option<ffmpeg::software::scaling::Context>,
}

impl VideoBackend for Backend {
    fn name(&self) -> &'static str {
        "android-vulkan-mediacodec"
    }

    fn validate(&self, _project: &Project, settings: &ExportSettings) -> Result<(), String> {
        core::settings::validate_rate_control(settings)
    }

    fn open_video_encoder(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        _global_header: bool,
    ) -> Result<core::OpenVideoEncoder, String> {
        let mut attempt = settings.clone();
        let mut first_error = None;
        for b_frames in
            std::iter::once(settings.b_frames).chain((settings.b_frames != 0).then_some(0))
        {
            attempt.b_frames = b_frames;
            for pixel in MEDIA_CODEC_INPUTS {
                match open_project_encoder(project, &attempt, pixel) {
                    Ok(encoder) => {
                        self.buffer_format = Some(pixel);
                        if b_frames != settings.b_frames {
                            tracing::warn!(
                                requested = settings.b_frames,
                                "MediaCodec opened without B-frames"
                            );
                        }
                        return Ok(encoder);
                    }
                    Err(error) => {
                        tracing::debug!(?pixel, b_frames, %error, "MediaCodec export input failed");
                        first_error.get_or_insert(error);
                    }
                }
            }
        }
        Err(first_error.expect("at least one MediaCodec input"))
    }

    fn encode_frame(
        &mut self,
        compositor: &mut Compositor,
        rendered: &Rendered,
        _settings: &ExportSettings,
    ) -> Result<ffmpeg::frame::Video, String> {
        let pixel = self.buffer_format.ok_or("MediaCodec encoder is not open")?;
        if pixel == Pixel::NV12 {
            let frame = ffmpeg::frame::Video::new(pixel, rendered.width, rendered.height);
            return core::write_encoder_frame(compositor, rendered, frame);
        }
        let rgba = core::readback_rgba(compositor, rendered)?;
        core::rgba_to_yuv(&mut self.scaler, &rgba, pixel, ffmpeg::color::Space::BT709)
    }
}

pub fn export_project<F: FnMut(core::ExportProgress) + Send>(
    project: Project,
    settings: ExportSettings,
    maximum_temporal_decoders: usize,
    open: &mut dyn FnMut() -> Result<File, String>,
    cancelled: Arc<AtomicBool>,
    progress: F,
) -> Result<(), String> {
    let seek_required = matches!(
        settings.container,
        core::ExportContainer::Avi | core::ExportContainer::Apng
    );
    let cache_path = settings.path.clone();
    let stream_cancelled = cancelled.clone();
    let mut staged = None;
    core::export_project_to(
        project,
        settings,
        Backend::default(),
        maximum_temporal_decoders,
        Some(&mut || {
            let (writer, seekable) = document_writer(open()?, stream_cancelled.clone())
                .map_err(|e| format!("Open export stream: {e}"))?;
            if !seekable && seek_required {
                let file = tempfile::tempfile_in(
                    cache_path
                        .parent()
                        .ok_or("Missing export cache directory")?,
                )
                .map_err(|e| format!("Prepare seekable export: {e}"))?;
                staged = Some((file.try_clone().map_err(|e| e.to_string())?, writer));
                StreamIo::from_write_seek(file)
            } else if seekable {
                StreamIo::from_write_seek(writer)
            } else {
                StreamIo::from_write(writer)
            }
            .map_err(|e| format!("Open export stream: {e}"))
        }),
        cancelled,
        progress,
    )?;
    if let Some((mut file, mut dest)) = staged {
        file.rewind()
            .and_then(|()| io::copy(&mut file, &mut dest))
            .map_err(|e| format!("Copy finished export: {e}"))?;
    }
    Ok(())
}

fn document_writer(
    mut file: File,
    cancelled: Arc<AtomicBool>,
) -> io::Result<(DocumentWriter, bool)> {
    let seekable = match file.stream_position() {
        Ok(_) => true,
        Err(e) if e.raw_os_error() == Some(libc::ESPIPE) => {
            let fd = file.as_raw_fd();
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
            {
                return Err(io::Error::last_os_error());
            }
            false
        }
        Err(e) => return Err(e),
    };
    Ok((DocumentWriter { file, cancelled }, seekable))
}

struct DocumentWriter {
    file: File,
    cancelled: Arc<AtomicBool>,
}

impl Write for DocumentWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        loop {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(io::Error::from_raw_os_error(libc::ECANCELED));
            }
            match self.file.write(data) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let mut pfd = libc::pollfd {
                        fd: self.file.as_raw_fd(),
                        events: libc::POLLOUT,
                        revents: 0,
                    };
                    if unsafe { libc::poll(&mut pfd, 1, 100) } < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                res => return res,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Seek for DocumentWriter {
    fn seek(&mut self, position: io::SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}
