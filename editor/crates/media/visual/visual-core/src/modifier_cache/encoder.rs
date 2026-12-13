use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use libc::EAGAIN;
use panko::Color;
use panko_core::Fraction;
use shrimply_project_document::project::{fraction_denominator, fraction_numerator};
use std::path::Path;

#[derive(Clone)]
pub enum HevcBackend {
    Nvenc,
    X265,
    #[cfg(target_os = "linux")]
    Vaapi {
        device: std::path::PathBuf,
    },
}

impl HevcBackend {
    fn name(&self) -> &'static str {
        match self {
            Self::Nvenc => "hevc_nvenc",
            Self::X265 => "libx265",
            #[cfg(target_os = "linux")]
            Self::Vaapi { .. } => "hevc_vaapi",
        }
    }
    fn pixel(&self) -> Pixel {
        match self {
            Self::X265 => Pixel::YUV420P,
            _ => Pixel::NV12,
        }
    }
}

#[derive(Clone, Copy)]
pub enum RgbaAlpha {
    Premultiplied,
    Straight,
}

struct EncodedStream {
    encoder: ffmpeg::codec::encoder::video::Encoder,
    index: usize,
    time_base: ffmpeg::Rational,
    pixel: Pixel,
    label: &'static str,
}

impl EncodedStream {
    fn open(
        output: &mut ffmpeg::format::context::Output,
        format: &EncoderFormat,
        qp: u32,
        alpha: bool,
        label: &'static str,
    ) -> Result<Self, String> {
        let encoder = open_encoder(format, qp, alpha)?;
        let index = {
            let mut stream = output
                .add_stream_with(encoder.as_ref())
                .map_err(|e| format!("could not add visual cache {label} stream: {e}"))?;
            stream.set_time_base(format.time_base);
            stream.index()
        };
        Ok(Self {
            encoder,
            index,
            time_base: format.time_base,
            pixel: format.backend.pixel(),
            label,
        })
    }

    fn sync_time_base(&mut self, output: &ffmpeg::format::context::Output) {
        self.time_base = output
            .stream(self.index)
            .expect("visual cache stream disappeared")
            .time_base();
    }

    fn write_frame(
        &mut self,
        output: &mut ffmpeg::format::context::Output,
        frame: &ffmpeg::frame::Video,
    ) -> Result<(), String> {
        self.encoder
            .send_frame(frame)
            .map_err(|e| format!("could not encode visual cache {}: {e}", self.label))?;
        self.drain(output)
    }

    fn finish(&mut self, output: &mut ffmpeg::format::context::Output) -> Result<(), String> {
        self.encoder
            .send_eof()
            .map_err(|e| format!("could not finalize visual cache {}: {e}", self.label))?;
        self.drain(output)
    }

    fn drain(&mut self, output: &mut ffmpeg::format::context::Output) -> Result<(), String> {
        loop {
            let mut packet = ffmpeg::Packet::empty();
            match self.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_stream(self.index);
                    packet.rescale_ts(self.encoder.time_base(), self.time_base);
                    packet
                        .write_interleaved(output)
                        .map_err(|e| format!("could not write visual cache packet: {e}"))?;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => return Ok(()),
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(e) => return Err(format!("could not receive visual cache packet: {e}")),
            }
        }
    }
}

/// Two HEVC streams: straight color followed by a lossless alpha luma plane.
pub struct VideoCacheEncoder {
    output: ffmpeg::format::context::Output,
    color: EncodedStream,
    alpha: EncodedStream,
    scaler: ffmpeg::software::scaling::context::Context,
    width: u32,
    height: u32,
}

impl VideoCacheEncoder {
    pub fn new(
        path: &Path,
        width: u32,
        height: u32,
        fps: Fraction,
        color_qp: u32,
        backend: HevcBackend,
    ) -> Result<Self, String> {
        ffmpeg::init().map_err(|e| format!("could not initialize FFmpeg: {e}"))?;
        let time_base = ffmpeg::Rational(
            i32::try_from(fraction_denominator(fps)).map_err(|_| "cache FPS denominator is too large")?,
            i32::try_from(fraction_numerator(fps)).map_err(|_| "cache FPS numerator is too large")?,
        );
        let frame_rate = ffmpeg::Rational(time_base.1, time_base.0);
        let mut output = ffmpeg::format::output(path)
            .map_err(|e| format!("could not create visual cache media: {e}"))?;
        let global_header = output
            .format()
            .flags()
            .contains(ffmpeg::format::Flags::GLOBAL_HEADER);
        let format = EncoderFormat {
            width,
            height,
            time_base,
            frame_rate,
            global_header,
            backend: backend.clone(),
        };
        let mut color = EncodedStream::open(&mut output, &format, color_qp, false, "color")?;
        #[cfg(target_os = "linux")]
        let alpha_backend = if matches!(backend, HevcBackend::Vaapi { .. }) {
            HevcBackend::X265
        } else {
            backend.clone()
        };
        #[cfg(not(target_os = "linux"))]
        let alpha_backend = backend.clone();
        let alpha_format = EncoderFormat {
            backend: alpha_backend,
            ..format
        };
        let mut alpha = EncodedStream::open(&mut output, &alpha_format, 0, true, "alpha")?;
        output
            .write_header()
            .map_err(|e| format!("could not write visual cache header: {e}"))?;
        color.sync_time_base(&output);
        alpha.sync_time_base(&output);
        let scaler = ffmpeg::software::scaling::context::Context::get(
            Pixel::RGBA,
            width,
            height,
            color.pixel,
            width,
            height,
            ffmpeg::software::scaling::flag::Flags::BILINEAR,
        )
        .map_err(|e| format!("could not create visual cache color converter: {e}"))?;
        Ok(Self {
            output,
            color,
            alpha,
            scaler,
            width,
            height,
        })
    }

    pub fn write(
        &mut self,
        source: &ffmpeg::frame::Video,
        frame_index: u64,
        alpha_mode: RgbaAlpha,
    ) -> Result<(), String> {
        if source.format() != Pixel::RGBA
            || source.width() > self.width
            || source.height() > self.height
        {
            return Err("visual cache requires an RGBA frame within the coded dimensions".into());
        }
        let mut rgba = ffmpeg::frame::Video::new(Pixel::RGBA, self.width, self.height);
        rgba.data_mut(0).fill(0);
        let (src_stride, dst_stride, src_w) =
            (source.stride(0), rgba.stride(0), source.width() as usize);
        for row in 0..source.height() as usize {
            let src = &source.data(0)[row * src_stride..][..src_w * 4];
            let dst = &mut rgba.data_mut(0)[row * dst_stride..][..src_w * 4];
            if matches!(alpha_mode, RgbaAlpha::Straight) {
                dst.copy_from_slice(src);
                continue;
            }
            for (s, d) in src.as_chunks::<4>().0.iter().zip(dst.as_chunks_mut::<4>().0) {
                let c = Color::from(*s);
                *d = if c.a == 0 { Color::<u8>::TRANSPARENT } else { c.unpremultiply() }.to_array();
            }
        }
        let mut color = ffmpeg::frame::Video::new(self.color.pixel, self.width, self.height);
        self.scaler
            .run(&rgba, &mut color)
            .map_err(|e| format!("could not convert visual cache color frame: {e}"))?;
        let mut alpha = ffmpeg::frame::Video::new(self.alpha.pixel, self.width, self.height);
        alpha.set_color_range(ffmpeg::color::Range::JPEG);
        alpha.data_mut(0).fill(0);
        for plane in 1..alpha.planes() {
            alpha.data_mut(plane).fill(128);
        }
        let (rgba_stride, alpha_stride) = (rgba.stride(0), alpha.stride(0));
        for row in 0..self.height as usize {
            for col in 0..self.width as usize {
                alpha.data_mut(0)[row * alpha_stride + col] =
                    rgba.data(0)[row * rgba_stride + col * 4 + 3];
            }
        }
        let pts = i64::try_from(frame_index).map_err(|_| "cache is too long".to_string())?;
        for frame in [&mut color, &mut alpha] {
            frame.set_pts(Some(pts));
            frame.set_kind(ffmpeg::util::picture::Type::I);
        }
        #[cfg(target_os = "linux")]
        let color = if self.color.encoder.format() == Pixel::VAAPI {
            upload_vaapi(&self.color.encoder, &color, pts)?
        } else {
            color
        };
        self.color.write_frame(&mut self.output, &color)?;
        self.alpha.write_frame(&mut self.output, &alpha)
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.color.finish(&mut self.output)?;
        self.alpha.finish(&mut self.output)?;
        self.output
            .write_trailer()
            .map_err(|e| format!("could not finalize visual cache media: {e}"))
    }
}

struct EncoderFormat {
    width: u32,
    height: u32,
    time_base: ffmpeg::Rational,
    frame_rate: ffmpeg::Rational,
    global_header: bool,
    backend: HevcBackend,
}

fn open_encoder(
    format: &EncoderFormat,
    qp: u32,
    alpha: bool,
) -> Result<ffmpeg::codec::encoder::video::Encoder, String> {
    let name = format.backend.name();
    let codec = ffmpeg::codec::encoder::find_by_name(name)
        .ok_or_else(|| format!("FFmpeg encoder {name} was not found"))?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(|e| format!("could not configure {name}: {e}"))?;
    encoder.set_width(format.width);
    encoder.set_height(format.height);
    encoder.set_time_base(format.time_base);
    encoder.set_frame_rate(Some(format.frame_rate));
    encoder.set_gop(2);
    encoder.set_max_b_frames(0);
    encoder.set_format(format.backend.pixel());
    #[cfg(target_os = "linux")]
    if let HevcBackend::Vaapi { device } = &format.backend {
        let frames = vaapi_frames(device, format.width, format.height)?;
        unsafe { (*encoder.as_mut_ptr()).hw_frames_ctx = frames };
        encoder.set_format(Pixel::VAAPI);
    }
    if alpha {
        encoder.set_color_range(ffmpeg::color::Range::JPEG);
    }
    if format.global_header {
        unsafe { (*encoder.as_mut_ptr()).flags |= ffmpeg::sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32 };
    }
    let mut options = ffmpeg::Dictionary::new();
    let qp_str = qp.to_string();
    options.set("forced-idr", "1");
    options.set("qp", &qp_str);
    match &format.backend {
        HevcBackend::Nvenc => {
            options.set("preset", if qp == 0 { "lossless" } else { "p4" });
            options.set("rc", "constqp");
            options.set("bf", "0");
            options.set("rc-lookahead", "0");
            options.set("tune", if qp == 0 { "lossless" } else { "hq" });
        }
        #[cfg(target_os = "linux")]
        HevcBackend::Vaapi { .. } => options.set("rc_mode", "CQP"),
        HevcBackend::X265 => {
            options.set("preset", "fast");
            options.set("tune", "zerolatency");
            if qp == 0 {
                options.set("x265-params", "lossless=1");
            }
        }
    }
    encoder
        .open_as_with(codec, options)
        .map_err(|e| format!("could not open {name}: {e}"))
}

#[cfg(target_os = "linux")]
fn upload_vaapi(
    encoder: &ffmpeg::codec::encoder::video::Encoder,
    color: &ffmpeg::frame::Video,
    pts: i64,
) -> Result<ffmpeg::frame::Video, String> {
    let mut hardware = ffmpeg::frame::Video::empty();
    let context = unsafe { (*encoder.as_ptr()).hw_frames_ctx };
    let res = unsafe { ffmpeg::sys::av_hwframe_get_buffer(context, hardware.as_mut_ptr(), 0) };
    if res < 0 {
        return Err(format!("Allocate Intel visual cache surface: {}", ffmpeg::Error::from(res)));
    }
    let res = unsafe {
        ffmpeg::sys::av_hwframe_transfer_data(hardware.as_mut_ptr(), color.as_ptr(), 0)
    };
    if res < 0 {
        return Err(format!("Upload Intel visual cache surface: {}", ffmpeg::Error::from(res)));
    }
    hardware.set_pts(Some(pts));
    hardware.set_kind(ffmpeg::util::picture::Type::I);
    Ok(hardware)
}

#[cfg(target_os = "linux")]
fn vaapi_frames(
    path: &Path,
    width: u32,
    height: u32,
) -> Result<*mut ffmpeg::sys::AVBufferRef, String> {
    use ffmpeg::sys;
    use std::{ffi::CString, os::unix::ffi::OsStrExt, ptr};
    let width = i32::try_from(width).map_err(|_| "Cache width exceeds FFmpeg limits")?;
    let height = i32::try_from(height).map_err(|_| "Cache height exceeds FFmpeg limits")?;
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let mut device = ptr::null_mut();
    let res = unsafe {
        sys::av_hwdevice_ctx_create(
            &mut device,
            sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
            path.as_ptr(),
            ptr::null_mut(),
            0,
        )
    };
    if res < 0 {
        return Err(format!("Open Intel cache encoder: {}", ffmpeg::Error::from(res)));
    }
    let mut frames = unsafe { sys::av_hwframe_ctx_alloc(device) };
    unsafe { sys::av_buffer_unref(&mut device) };
    if frames.is_null() {
        return Err("Allocate Intel cache frame pool".into());
    }
    let context = unsafe { &mut *(*frames).data.cast::<sys::AVHWFramesContext>() };
    context.format = sys::AVPixelFormat::AV_PIX_FMT_VAAPI;
    context.sw_format = sys::AVPixelFormat::AV_PIX_FMT_NV12;
    context.width = width;
    context.height = height;
    context.initial_pool_size = 2;
    let res = unsafe { sys::av_hwframe_ctx_init(frames) };
    if res < 0 {
        unsafe { sys::av_buffer_unref(&mut frames) };
        return Err(format!("Initialize Intel cache frame pool: {}", ffmpeg::Error::from(res)));
    }
    Ok(frames)
}
