//! MediaCodec surface adapter for the shared export pipeline and Vulkan compositor.
use crate::video::{
    self as core, ExportSettings, ExportVideoCodec, FrameTiming, RenderedFrame, VideoBackend,
};
use core::settings::VideoEncoder;
use ffmpeg_next::{
    self as ffmpeg,
    format::{Pixel, context::StreamIo},
    sys,
};
use shrimply_preview_render_vulkan::{Compositor, Rendered};
use shrimply_project_document::project::{Project, Time};
use std::{
    fs::File,
    io::{self, Seek, Write},
    os::fd::AsRawFd,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Backend {
    maximum_temporal_decoders: usize,
    compositor: Option<Compositor>,
    buffer_format: Option<Pixel>,
    scaler: Option<ffmpeg::software::scaling::Context>,
}

pub mod recording;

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
    let names = if format.hardware {
        &names.hardware
    } else {
        &names.software
    };
    match format.codec {
        ExportVideoCodec::H264 => names[0].as_deref(),
        ExportVideoCodec::H265 => names[1].as_deref(),
        _ => None,
    }
}

fn media_inputs(_encoder: VideoEncoder) -> impl Iterator<Item = Pixel> {
    MEDIA_CODEC_INPUTS.into_iter()
}

pub fn settings_backend() -> &'static core::settings::Encoders {
    static ENCODERS: OnceLock<core::settings::Encoders> = OnceLock::new();
    ENCODERS.get_or_init(|| {
        core::settings::Encoders::probe(|encoder| {
            let Some(name) = encoder_name(encoder) else {
                return false;
            };
            // Some devices reject the Vulkan swapchain on hardware input windows.
            // Test buffered input as well before declaring the encoder unavailable.
            media_inputs(encoder).any(|pixel| {
                let attempt = open_encoder(encoder.format().ffmpeg, |enc, options| {
                    core::configure_probe_encoder(enc, pixel);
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

fn open_encoder(
    name: &str,
    configure: impl FnOnce(
        &mut ffmpeg::codec::encoder::video::Video,
        &mut ffmpeg::Dictionary<'static>,
    ) -> Result<(), String>,
) -> Result<core::OpenVideoEncoder, String> {
    core::open_video_encoder(name, configure)
}

fn open_project_encoder(
    project: &Project,
    settings: &ExportSettings,
    pixel: Pixel,
) -> Result<core::OpenVideoEncoder, String> {
    open_encoder(
        settings.video_encoder.format().ffmpeg,
        |encoder, options| {
            // FFmpeg probes global headers with dummy input followed by a flush.
            // MediaCodec encoders can stall after that flush. Mux the real first packet.
            core::configure_video_encoder(encoder, project, settings, pixel, false)?;
            unsafe {
                if settings.b_frames > 0 {
                    // Android otherwise defaults AVC to Baseline, which cannot
                    // represent B frames even when the encoder supports them.
                    if settings.video_encoder.codec() == ExportVideoCodec::H264 {
                        (*encoder.as_mut_ptr()).profile = sys::AV_PROFILE_H264_MAIN;
                    }
                    (*encoder.as_mut_ptr()).strict_std_compliance = sys::FF_COMPLIANCE_EXPERIMENTAL;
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
            if settings.rate_control == core::ExportRateControl::ConstantQp {
                unsafe {
                    (*encoder.as_mut_ptr()).qmin = settings.constant_qp as i32;
                    (*encoder.as_mut_ptr()).qmax = settings.constant_qp as i32;
                }
            }
            Ok(())
        },
    )
}

impl Backend {
    pub fn new(maximum_temporal_decoders: usize) -> Self {
        Self {
            maximum_temporal_decoders,
            compositor: None,
            buffer_format: None,
            scaler: None,
        }
    }

    fn render(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<Rendered, String> {
        self.compositor
            .as_mut()
            .ok_or("Android export renderer was not prepared")?
            .render_accurate(
                project,
                position,
                u32::from_le_bytes([0, 0, 0, settings.background_alpha]),
                cancelled,
            )
    }
}

impl VideoBackend for Backend {
    fn name(&self) -> &'static str {
        "android-vulkan-mediacodec"
    }

    fn validate(&self, _project: &Project, settings: &ExportSettings) -> Result<(), String> {
        core::settings::validate_rate_control(settings)
    }

    fn prepare(
        &mut self,
        _project: &Project,
        _settings: &ExportSettings,
        _cancelled: &AtomicBool,
    ) -> Result<(), String> {
        let mut compositor = Compositor::new()?;
        compositor.set_decoder_limit(self.maximum_temporal_decoders);
        self.compositor = Some(compositor);
        Ok(())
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
            for pixel in media_inputs(settings.video_encoder) {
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

    fn render_video_frame(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String> {
        let pixel = self.buffer_format.unwrap_or(Pixel::NV12);
        let mut rendered = self.render_rgba_frame(project, settings, position, cancelled)?;
        rendered.frame = core::rgba_to_yuv(
            &mut self.scaler,
            &rendered.frame,
            pixel,
            ffmpeg::color::Space::BT709,
        )?;
        Ok(rendered)
    }

    fn render_rgba_frame(
        &mut self,
        project: &Project,
        settings: &ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String> {
        let rendered = self.render(project, settings, position, cancelled)?;
        rendered.wait()?;
        // Buffered MediaCodec, software video and GIF share this readback.
        let bytes = self
            .compositor
            .as_ref()
            .expect("prepared export compositor")
            .renderer
            .readback(&rendered.buffer)?;
        Ok(RenderedFrame {
            frame: core::rgba_frame(rendered.width, rendered.height, &bytes)?,
            timing: FrameTiming::default(),
        })
    }

    fn shutdown(&mut self) {
        self.compositor.take();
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
        Backend::new(maximum_temporal_decoders),
        Some(&mut || {
            let (writer, seekable) = document_writer(open()?, stream_cancelled.clone())
                .map_err(|error| format!("Open export stream: {error}"))?;
            if !seekable && seek_required {
                let file = tempfile::tempfile_in(
                    cache_path
                        .parent()
                        .ok_or("Missing export cache directory")?,
                )
                .map_err(|error| format!("Prepare seekable export: {error}"))?;
                staged = Some((file.try_clone().map_err(|error| error.to_string())?, writer));
                StreamIo::from_write_seek(file)
            } else if seekable {
                StreamIo::from_write_seek(writer)
            } else {
                StreamIo::from_write(writer)
            }
            .map_err(|error| format!("Open export stream: {error}"))
        }),
        cancelled,
        progress,
    )?;
    if let Some((mut file, mut destination)) = staged {
        file.rewind()
            .and_then(|()| io::copy(&mut file, &mut destination))
            .map_err(|error| format!("Copy finished export: {error}"))?;
    }
    Ok(())
}

pub fn open_document_stream(file: File, cancelled: Arc<AtomicBool>) -> Result<StreamIo, String> {
    let (writer, seekable) =
        document_writer(file, cancelled).map_err(|error| format!("Open export stream: {error}"))?;
    if seekable {
        StreamIo::from_write_seek(writer)
    } else {
        StreamIo::from_write(writer)
    }
    .map_err(|error| format!("Open export stream: {error}"))
}

pub fn write_document(file: File, bytes: &[u8], cancelled: Arc<AtomicBool>) -> io::Result<()> {
    document_writer(file, cancelled)?.0.write_all(bytes)
}

fn document_writer(
    mut file: File,
    cancelled: Arc<AtomicBool>,
) -> io::Result<(DocumentWriter, bool)> {
    let seekable = match file.stream_position() {
        Ok(_) => true,
        Err(error) if error.raw_os_error() == Some(libc::ESPIPE) => {
            let fd = file.as_raw_fd();
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
            {
                return Err(io::Error::last_os_error());
            }
            false
        }
        Err(error) => return Err(error),
    };
    Ok((DocumentWriter { file, cancelled }, seekable))
}

struct DocumentWriter {
    file: File,
    cancelled: Arc<AtomicBool>,
}

impl Write for DocumentWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        const PROVIDER_POLL_MS: libc::c_int = 100;
        loop {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(io::Error::from_raw_os_error(libc::ECANCELED));
            }
            match self.file.write(data) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    let mut pfd = libc::pollfd {
                        fd: self.file.as_raw_fd(),
                        events: libc::POLLOUT,
                        revents: 0,
                    };
                    if unsafe { libc::poll(&mut pfd, 1, PROVIDER_POLL_MS) } < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                result => return result,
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
