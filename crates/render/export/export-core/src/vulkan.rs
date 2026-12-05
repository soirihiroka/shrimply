//! Desktop export using Ika's Vulkan compositor and FFmpeg hardware encoders.
use crate::video::{self, FrameTiming, RenderedFrame, VideoBackend, settings};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use shrimply_preview_render_vulkan::{Compositor, Rendered};
use shrimply_project_document::project::{Project, Time};
use std::sync::{Arc, OnceLock, atomic::AtomicBool};

pub use crate::video::{ExportProgress, ExportRateControl, ExportVideoCodec};
pub use shrimply_preview_render_core::worker::RenderResourceConfig;

pub struct ExportSettings {
    pub configuration: settings::Configuration,
    pub resources: RenderResourceConfig,
}

pub fn configure(
    configuration: settings::Configuration,
    resources: RenderResourceConfig,
) -> ExportSettings {
    ExportSettings {
        configuration,
        resources,
    }
}

pub fn settings_backend() -> &'static settings::Encoders {
    static ENCODERS: OnceLock<settings::Encoders> = OnceLock::new();
    ENCODERS.get_or_init(|| {
        settings::Encoders::probe(|encoder| {
            #[cfg(target_os = "linux")]
            let vaapi = matches!(
                encoder,
                settings::VideoEncoder::H264Vaapi | settings::VideoEncoder::H265Vaapi
            );
            #[cfg(windows)]
            let vaapi = false;
            let format = if vaapi {
                Pixel::VAAPI
            } else if encoder.is_nvenc() {
                Pixel::CUDA
            } else {
                return false;
            };
            video::hardware_encoder_opens(encoder.format().ffmpeg, format, |context, _| {
                let frames =
                    HardwareFrames::new(format, Pixel::NV12, context.width(), context.height())?;
                frames.configure_encoder(context)
            })
        })
    })
}

pub fn export_project(
    project: Project,
    settings: ExportSettings,
    cancelled: Arc<AtomicBool>,
    progress: impl FnMut(ExportProgress) + Send,
) -> Result<(), String> {
    video::export_project(
        project,
        settings.configuration.common,
        Backend {
            options: settings.configuration.encoder,
            resources: settings.resources,
            compositor: None,
            frames: None,
        },
        cancelled,
        progress,
    )
}

struct Backend {
    options: settings::EncoderOptions,
    resources: RenderResourceConfig,
    compositor: Option<Compositor>,
    frames: Option<HardwareFrames>,
}

impl Backend {
    fn render(
        &mut self,
        project: &Project,
        settings: &video::ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<Rendered, String> {
        self.compositor
            .as_mut()
            .ok_or("Export compositor is unavailable")?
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
        "vulkan"
    }

    fn validate(&self, project: &Project, settings: &video::ExportSettings) -> Result<(), String> {
        if !settings.video_encoder.format().hardware {
            return Ok(());
        }
        let size = project.canvas_size;
        if !size.width.is_multiple_of(2) || !size.height.is_multiple_of(2) {
            return Err("Hardware export requires even canvas dimensions".into());
        }
        if self.options.profile == settings::ExportProfile::Main10
            && settings.video_encoder.codec() == ExportVideoCodec::H264
        {
            return Err("Main10 requires an H.265 or AV1 encoder".into());
        }
        if settings.rate_control == ExportRateControl::ConstantQuality {
            return Err("The hardware encoder does not support CRF".into());
        }
        Ok(())
    }

    fn prepare(
        &mut self,
        _project: &Project,
        _settings: &video::ExportSettings,
        _cancelled: &AtomicBool,
    ) -> Result<(), String> {
        let mut compositor = Compositor::new()?;
        compositor.set_decoder_limit(self.resources.maximum_temporal_decoders);
        self.compositor = Some(compositor);
        Ok(())
    }

    fn open_video_encoder(
        &mut self,
        project: &Project,
        settings: &video::ExportSettings,
        global_header: bool,
    ) -> Result<ffmpeg::codec::encoder::video::Encoder, String> {
        let format = if settings.video_encoder.is_nvenc() {
            Pixel::CUDA
        } else {
            Pixel::VAAPI
        };
        let layout = if self.options.profile == settings::ExportProfile::Main10 {
            Pixel::P010LE
        } else {
            Pixel::NV12
        };
        let frames = self.frames.insert(HardwareFrames::new(
            format,
            layout,
            project.canvas_size.width,
            project.canvas_size.height,
        )?);
        let name = settings.video_encoder.format().ffmpeg;
        let codec = ffmpeg::codec::encoder::find_by_name(name)
            .ok_or_else(|| format!("FFmpeg encoder {name} is unavailable"))?;
        let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
            .encoder()
            .video()
            .map_err(|error| error.to_string())?;
        video::configure_video_encoder(&mut encoder, project, settings, format, global_header)?;
        frames.configure_encoder(&mut encoder)?;
        encoder.set_max_bit_rate(
            if settings.rate_control == ExportRateControl::ConstantBitrate {
                settings.bitrate_kbps
            } else {
                settings.max_bitrate_kbps
            } as usize
                * 1000,
        );
        let options = encoder_options(settings, &self.options, format);
        encoder
            .open_as_with(codec, options)
            .map_err(|error| format!("Open {name}: {error}"))
    }

    fn render_video_frame(
        &mut self,
        project: &Project,
        settings: &video::ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String> {
        let rendered = self.render(project, settings, position, cancelled)?;
        let mut frame = self
            .frames
            .as_ref()
            .ok_or("Encoder frame pool is unavailable")?
            .frame()?;
        self.compositor
            .as_mut()
            .expect("export compositor")
            .renderer
            .write_video(&rendered.buffer, &mut frame)?
            .wait()?;
        video::set_bt709_frame_metadata(&mut frame);
        Ok(RenderedFrame {
            frame,
            timing: FrameTiming::default(),
        })
    }

    fn render_rgba_frame(
        &mut self,
        project: &Project,
        settings: &video::ExportSettings,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<RenderedFrame, String> {
        let rendered = self.render(project, settings, position, cancelled)?;
        let pixels = self
            .compositor
            .as_ref()
            .expect("export compositor")
            .renderer
            .readback(&rendered.buffer)?;
        let frame = video::rgba_frame(rendered.width, rendered.height, &pixels)?;
        Ok(RenderedFrame {
            frame,
            timing: FrameTiming::default(),
        })
    }

    fn shutdown(&mut self) {
        self.compositor = None;
        self.frames = None;
    }
}

struct HardwareFrames {
    frames: *mut sys::AVBufferRef,
    size: [u32; 2],
    layout: Pixel,
}

impl HardwareFrames {
    fn new(format: Pixel, layout: Pixel, width: u32, height: u32) -> Result<Self, String> {
        let coded_width = i32::try_from(width).map_err(|_| "Encoder width is too large")?;
        let coded_height = i32::try_from(height).map_err(|_| "Encoder height is too large")?;
        let (available, mut device) = ika_video_render::device::Device::get()?.encoder_device()?;
        if available != format {
            unsafe { sys::av_buffer_unref(&mut device) };
            return Err("The selected encoder is unavailable on the render device".into());
        }
        let frames = unsafe { sys::av_hwframe_ctx_alloc(device) };
        unsafe { sys::av_buffer_unref(&mut device) };
        if frames.is_null() {
            return Err("Could not allocate the hardware encoder frame pool".into());
        }
        let result = Self {
            frames,
            size: [width, height],
            layout,
        };
        unsafe {
            let context = &mut *(*frames).data.cast::<sys::AVHWFramesContext>();
            context.format = format.into();
            context.sw_format = layout.into();
            context.width = coded_width;
            context.height = coded_height;
            context.initial_pool_size = 32;
            video::ffmpeg_check(
                sys::av_hwframe_ctx_init(frames),
                "Initialize hardware encoder frame pool",
            )?;
        }
        Ok(result)
    }

    fn configure_encoder(
        &self,
        encoder: &mut ffmpeg::codec::encoder::video::Video,
    ) -> Result<(), String> {
        unsafe {
            let context = &mut *encoder.as_mut_ptr();
            context.sw_pix_fmt = self.layout.into();
            context.hw_frames_ctx = sys::av_buffer_ref(self.frames);
            if context.hw_frames_ctx.is_null() {
                return Err("Could not retain the hardware encoder frame pool".into());
            }
        }
        Ok(())
    }

    fn frame(&self) -> Result<ffmpeg::frame::Video, String> {
        let mut frame = ffmpeg::frame::Video::empty();
        video::ffmpeg_check(
            unsafe { sys::av_hwframe_get_buffer(self.frames, frame.as_mut_ptr(), 0) },
            "Allocate hardware encoder frame",
        )?;
        frame.set_width(self.size[0]);
        frame.set_height(self.size[1]);
        Ok(frame)
    }
}

impl Drop for HardwareFrames {
    fn drop(&mut self) {
        unsafe { sys::av_buffer_unref(&mut self.frames) };
    }
}

fn encoder_options(
    settings: &video::ExportSettings,
    options: &settings::EncoderOptions,
    format: Pixel,
) -> ffmpeg::Dictionary<'static> {
    use settings::{ExportMultipass, ExportPreset, ExportProfile, ExportTuning};

    let mut dictionary = ffmpeg::Dictionary::new();
    let rate = settings.rate_control;
    let lossless = rate == ExportRateControl::Lossless;
    if format == Pixel::VAAPI {
        let mode = match rate {
            ExportRateControl::ConstantQp => "CQP",
            ExportRateControl::ConstantBitrate => "CBR",
            _ => "VBR",
        };
        dictionary.set("rc_mode", mode);
    } else {
        dictionary.set(
            "preset",
            match options.preset {
                ExportPreset::P1 => "p1",
                ExportPreset::P2 => "p2",
                ExportPreset::P3 => "p3",
                ExportPreset::P4 => "p4",
                ExportPreset::P5 => "p5",
                ExportPreset::P6 => "p6",
                ExportPreset::P7 => "p7",
            },
        );
        dictionary.set(
            "tune",
            if lossless {
                "lossless"
            } else {
                match options.tuning {
                    ExportTuning::UltraHighQuality => "uhq",
                    ExportTuning::HighQuality => "hq",
                    ExportTuning::LowLatency => "ll",
                    ExportTuning::UltraLowLatency => "ull",
                }
            },
        );
        dictionary.set(
            "multipass",
            match options.multipass {
                ExportMultipass::SinglePass => "disabled",
                ExportMultipass::QuarterResolution => "qres",
                ExportMultipass::FullResolution => "fullres",
            },
        );
        dictionary.set(
            "rc",
            match rate {
                ExportRateControl::ConstantQp | ExportRateControl::Lossless => "constqp",
                ExportRateControl::ConstantBitrate => "cbr",
                _ => "vbr",
            },
        );
        dictionary.set(
            "b_ref_mode",
            if options.b_frame_as_reference && settings.b_frames > 0 {
                "middle"
            } else {
                "disabled"
            },
        );
        let aq = if options.adaptive_quantization && !lossless {
            "1"
        } else {
            "0"
        };
        dictionary.set("spatial-aq", aq);
        dictionary.set("temporal-aq", aq);
        dictionary.set("rc-lookahead", if options.look_ahead { "8" } else { "0" });
    }
    if settings.video_encoder.codec() != ExportVideoCodec::Av1 {
        dictionary.set(
            "profile",
            if options.profile == ExportProfile::Main10 {
                "main10"
            } else {
                "main"
            },
        );
    }
    if matches!(
        rate,
        ExportRateControl::ConstantQp | ExportRateControl::Lossless
    ) {
        dictionary.set(
            "qp",
            &if lossless { 0 } else { settings.constant_qp }.to_string(),
        );
    }
    if rate == ExportRateControl::VariableBitrateTargetQuality {
        dictionary.set("cq", &settings.target_quality.to_string());
    }
    dictionary
}
