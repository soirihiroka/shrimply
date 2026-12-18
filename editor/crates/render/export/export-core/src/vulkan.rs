//! Desktop export using Ika's Vulkan compositor and FFmpeg hardware encoders.
use crate::video::{
    self, VideoBackend,
    settings::{self, EncoderKind},
};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use shrimply_preview_render_vulkan::{Compositor, Rendered};
use shrimply_project_document::project::Project;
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

fn hardware_pixel_format(encoder: settings::VideoEncoder) -> Option<Pixel> {
    match encoder.kind() {
        EncoderKind::Nvenc => Some(Pixel::CUDA),
        EncoderKind::Qsv => Some(Pixel::QSV),
        EncoderKind::Amf => Some(Pixel::D3D11),
        EncoderKind::VideoToolbox => Some(Pixel::VIDEOTOOLBOX),
        EncoderKind::Vaapi => Some(Pixel::VAAPI),
        _ => None,
    }
}

pub fn settings_backend() -> &'static settings::Encoders {
    static ENCODERS: OnceLock<settings::Encoders> = OnceLock::new();
    ENCODERS.get_or_init(|| {
        settings::Encoders::probe(|encoder| {
            let Some(fmt) = hardware_pixel_format(encoder) else {
                return false;
            };
            video::probe_encoder(encoder.format().ffmpeg, fmt, |ctx, _| {
                HardwareFrames::new(fmt, Pixel::NV12, ctx.width(), ctx.height())?
                    .configure_encoder(ctx)
            })
            .is_ok()
        })
    })
}

pub fn export_project(
    project: Project,
    settings: ExportSettings,
    cancelled: Arc<AtomicBool>,
    progress: impl FnMut(ExportProgress) + Send,
) -> Result<(), String> {
    let backend = Backend {
        options: settings.configuration.encoder,
        frames: None,
    };
    let limit = settings.resources.maximum_temporal_decoders;
    video::export_project_to(
        project,
        settings.configuration.common,
        backend,
        limit,
        None,
        cancelled,
        progress,
    )
}

struct Backend {
    options: settings::EncoderOptions,
    frames: Option<HardwareFrames>,
}

impl VideoBackend for Backend {
    fn name(&self) -> &'static str {
        "vulkan"
    }

    fn validate(&self, project: &Project, s: &video::ExportSettings) -> Result<(), String> {
        if !s.video_encoder.format().hardware {
            return Ok(());
        }
        let sz = project.canvas_size;
        if !sz.width.is_multiple_of(2) || !sz.height.is_multiple_of(2) {
            return Err("Hardware export requires even canvas dimensions".into());
        }
        if self.options.profile == settings::ExportProfile::Main10
            && s.video_encoder.codec() == ExportVideoCodec::H264
        {
            return Err("Main10 requires an H.265 or AV1 encoder".into());
        }
        if s.rate_control == ExportRateControl::ConstantQuality {
            return Err("The hardware encoder does not support CRF".into());
        }
        Ok(())
    }

    fn open_video_encoder(
        &mut self,
        project: &Project,
        settings: &video::ExportSettings,
        global_header: bool,
    ) -> Result<video::OpenVideoEncoder, String> {
        let fmt = hardware_pixel_format(settings.video_encoder)
            .ok_or("Unsupported hardware video encoder")?;
        let layout = if self.options.profile == settings::ExportProfile::Main10 {
            Pixel::P010LE
        } else {
            Pixel::NV12
        };
        let sz = project.canvas_size;
        let frames = self
            .frames
            .insert(HardwareFrames::new(fmt, layout, sz.width, sz.height)?);
        video::open_video_encoder(settings.video_encoder.format().ffmpeg, |enc, opts| {
            video::configure_video_encoder(enc, project, settings, fmt, global_header)?;
            frames.configure_encoder(enc)?;
            if fmt == Pixel::QSV && settings.rate_control == ExportRateControl::ConstantQp {
                unsafe { (*enc.as_mut_ptr()).flags |= sys::AV_CODEC_FLAG_QSCALE as i32 };
                enc.set_quality(settings.constant_qp as usize * sys::FF_QP2LAMBDA as usize);
            }
            let max_kbps = if settings.rate_control == ExportRateControl::ConstantBitrate {
                settings.bitrate_kbps
            } else {
                settings.max_bitrate_kbps
            };
            enc.set_max_bit_rate(max_kbps as usize * 1_000);
            *opts = encoder_options(settings, &self.options, fmt);
            Ok(())
        })
    }

    fn encode_frame(
        &mut self,
        compositor: &mut Compositor,
        rendered: &Rendered,
        _settings: &video::ExportSettings,
    ) -> Result<ffmpeg::frame::Video, String> {
        let mut frame = self
            .frames
            .as_ref()
            .ok_or("Encoder frame pool is unavailable")?
            .frame()?;
        compositor
            .renderer
            .write_video(&rendered.buffer, &mut frame)?;
        video::set_bt709_frame_metadata(&mut frame);
        Ok(frame)
    }
}

struct HardwareFrames {
    frames: *mut sys::AVBufferRef,
    size: [u32; 2],
    layout: Pixel,
}

impl HardwareFrames {
    fn new(format: Pixel, layout: Pixel, width: u32, height: u32) -> Result<Self, String> {
        let w = i32::try_from(width).map_err(|_| "Encoder width is too large")?;
        let h = i32::try_from(height).map_err(|_| "Encoder height is too large")?;
        let hw = match format {
            Pixel::VAAPI => sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
            Pixel::CUDA => sys::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA,
            Pixel::VIDEOTOOLBOX => sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
            Pixel::D3D11 => sys::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA,
            Pixel::QSV => sys::AVHWDeviceType::AV_HWDEVICE_TYPE_QSV,
            _ => return Err("Unsupported hardware encoder pixel format".into()),
        };
        let mut dev = std::ptr::null_mut();
        let rc = unsafe {
            sys::av_hwdevice_ctx_create(&mut dev, hw, std::ptr::null(), std::ptr::null_mut(), 0)
        };
        video::ffmpeg_check(rc, "Create hardware encoder device")?;
        let frames = unsafe { sys::av_hwframe_ctx_alloc(dev) };
        unsafe { sys::av_buffer_unref(&mut dev) };
        if frames.is_null() {
            return Err("Could not allocate the hardware encoder frame pool".into());
        }
        let result = Self {
            frames,
            size: [width, height],
            layout,
        };
        unsafe {
            let ctx = &mut *(*frames).data.cast::<sys::AVHWFramesContext>();
            (
                ctx.format,
                ctx.sw_format,
                ctx.width,
                ctx.height,
                ctx.initial_pool_size,
            ) = (format.into(), layout.into(), w, h, 32);
            video::ffmpeg_check(
                sys::av_hwframe_ctx_init(frames),
                "Initialize hardware encoder frame pool",
            )?;
        }
        Ok(result)
    }

    fn configure_encoder(
        &self,
        enc: &mut ffmpeg::codec::encoder::video::Video,
    ) -> Result<(), String> {
        unsafe {
            let ctx = &mut *enc.as_mut_ptr();
            ctx.sw_pix_fmt = self.layout.into();
            ctx.hw_frames_ctx = sys::av_buffer_ref(self.frames);
            if ctx.hw_frames_ctx.is_null() {
                return Err("Could not retain the hardware encoder frame pool".into());
            }
        }
        Ok(())
    }

    fn frame(&self) -> Result<ffmpeg::frame::Video, String> {
        let mut frame = ffmpeg::frame::Video::empty();
        let rc = unsafe { sys::av_hwframe_get_buffer(self.frames, frame.as_mut_ptr(), 0) };
        video::ffmpeg_check(rc, "Allocate hardware encoder frame")?;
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
    s: &video::ExportSettings,
    opt: &settings::EncoderOptions,
    format: Pixel,
) -> ffmpeg::Dictionary<'static> {
    use ExportRateControl::*;
    let flag = |b| if b { "1" } else { "0" };
    let mut dict = ffmpeg::Dictionary::new();
    let (rate, codec) = (s.rate_control, s.video_encoder.codec());
    let lossless = rate == Lossless;
    let rc_mode = |cqp, cbr, vbr| match rate {
        ConstantQp => cqp,
        ConstantBitrate => cbr,
        _ => vbr,
    };
    match format {
        Pixel::VAAPI => dict.set("rc_mode", rc_mode("CQP", "CBR", "VBR")),
        Pixel::D3D11 => dict.set("rc", rc_mode("cqp", "cbr", "vbr_peak")),
        Pixel::CUDA => {
            let aq = flag(opt.adaptive_quantization && !lossless);
            let bref = if opt.b_frame_as_reference && s.b_frames > 0 {
                "middle"
            } else {
                "disabled"
            };
            let nv_rc = if lossless {
                "constqp"
            } else {
                rc_mode("constqp", "cbr", "vbr")
            };
            for (k, v) in [
                ("preset", opt.preset.as_ffmpeg()),
                (
                    "tune",
                    if lossless {
                        "lossless"
                    } else {
                        opt.tuning.as_ffmpeg()
                    },
                ),
                ("multipass", opt.multipass.as_ffmpeg()),
                ("rc", nv_rc),
                ("b_ref_mode", bref),
                ("spatial-aq", aq),
                ("temporal-aq", aq),
                ("rc-lookahead", if opt.look_ahead { "8" } else { "0" }),
            ] {
                dict.set(k, v);
            }
        }
        #[cfg(target_os = "macos")]
        Pixel::VIDEOTOOLBOX => {
            for (k, v) in [
                ("allow_sw", "0"),
                ("prio_speed", flag(opt.prioritize_speed)),
                ("power_efficient", flag(opt.power_efficient)),
                ("spatial_aq", flag(opt.spatial_aq)),
            ] {
                dict.set(k, v);
            }
            if opt.max_reference_frames > 0 {
                dict.set("max_ref_frames", &opt.max_reference_frames.to_string());
            }
            if codec == ExportVideoCodec::H264 {
                dict.set("profile", &opt.videotoolbox_h264_profile);
                dict.set(
                    "coder",
                    if opt.videotoolbox_cabac {
                        "cabac"
                    } else {
                        "cavlc"
                    },
                );
            }
        }
        _ => {}
    }
    let vt_h264 = cfg!(target_os = "macos")
        && format == Pixel::VIDEOTOOLBOX
        && codec == ExportVideoCodec::H264;
    if codec != ExportVideoCodec::Av1 && !vt_h264 {
        dict.set("profile", opt.profile.as_ffmpeg());
    }
    if format != Pixel::QSV && matches!(rate, ConstantQp | Lossless) {
        let qp = if lossless { 0 } else { s.constant_qp }.to_string();
        if format == Pixel::D3D11 {
            for k in ["qp_i", "qp_p", "qp_b"] {
                dict.set(k, &qp);
            }
        } else {
            dict.set("qp", &qp);
        }
    }
    if rate == VariableBitrateTargetQuality {
        dict.set("cq", &s.target_quality.to_string());
    }
    dict
}
