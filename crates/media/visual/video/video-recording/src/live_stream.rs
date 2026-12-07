//! Stateful low-latency video streaming with hardware encoding preferred.
pub use shrimply_project_types::LiveVideoCodec;

#[cfg(feature = "stream")]
mod alpha;

pub const STREAM_MAX_LONG_EDGE: u32 = 960;

#[derive(Clone, Debug)]
pub struct LiveEncodedPacket {
    pub codec: LiveVideoCodec,
    pub keyframe: bool,
    pub pts_us: u64,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub alpha_zlib: Vec<u8>,
}

/// Computes downscaled even target dimensions bounded by `max_long_edge`.
pub fn stream_dimensions(width: u32, height: u32, max_long_edge: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (16, 16);
    }
    let long = width.max(height);
    let (w, h) = if long > max_long_edge {
        let num = u64::from(max_long_edge);
        let den = u64::from(long);
        (
            ((u64::from(width) * num) / den) as u32,
            ((u64::from(height) * num) / den) as u32,
        )
    } else {
        (width, height)
    };
    ((w & !1).max(16), (h & !1).max(16))
}

#[cfg(feature = "stream")]
mod codec_impl {
    use super::*;
    use crate::live_preview::{CapturedFrame, PixelFormat, convert_to_rgba};
    use ffmpeg::{codec, format::Pixel, frame, picture, software::scaling};
    use ffmpeg_next as ffmpeg;
    #[cfg(target_os = "android")]
    use ika_video_render::surface::Renderer;

    const DEFAULT_STREAM_FPS: i32 = 24;
    const DEFAULT_BITRATE_BPS: usize = 750_000;
    const RATE_CONTROL_BUFFER_BITS: usize = DEFAULT_BITRATE_BPS / 4;
    const KEYFRAME_INTERVAL_SECONDS: u32 = 2;
    const MICROSECONDS_PER_SECOND: u64 = 1_000_000;

    #[cfg(target_os = "android")]
    static ANDROID_ENCODERS: std::sync::Mutex<Vec<(LiveVideoCodec, String, u32, u32)>> =
        std::sync::Mutex::new(Vec::new());

    #[cfg(target_os = "android")]
    pub fn set_android_hardware_encoders(encoders: Vec<(LiveVideoCodec, String, u32, u32)>) {
        *ANDROID_ENCODERS
            .lock()
            .expect("Android encoder inventory poisoned") = encoders;
    }

    struct EncoderCandidate {
        name: &'static str,
        codec: LiveVideoCodec,
        pixel: Pixel,
    }

    /// Prefer hardware HEVC, then hardware AVC, then software.
    const ENCODER_CANDIDATES: &[EncoderCandidate] = &[
        // 1. Hardware H.265 (HEVC)
        EncoderCandidate {
            name: "hevc_nvenc",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::YUV420P,
        },
        EncoderCandidate {
            name: "hevc_videotoolbox",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::NV12,
        },
        EncoderCandidate {
            name: "hevc_amf",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::NV12,
        },
        EncoderCandidate {
            name: "hevc_qsv",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::NV12,
        },
        EncoderCandidate {
            name: "hevc_mediacodec",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::MEDIACODEC,
        },
        // 2. Hardware H.264
        EncoderCandidate {
            name: "h264_nvenc",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::YUV420P,
        },
        EncoderCandidate {
            name: "h264_videotoolbox",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::NV12,
        },
        EncoderCandidate {
            name: "h264_amf",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::NV12,
        },
        EncoderCandidate {
            name: "h264_qsv",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::NV12,
        },
        EncoderCandidate {
            name: "h264_mediacodec",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::MEDIACODEC,
        },
        // 3. VP9 fallback
        EncoderCandidate {
            name: "libvpx-vp9",
            codec: LiveVideoCodec::Vp9,
            pixel: Pixel::YUV420P,
        },
        EncoderCandidate {
            name: "libx264",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::YUV420P,
        },
    ];

    pub struct LiveVideoEncoder {
        #[cfg(target_os = "android")]
        surface: Option<Renderer>,
        #[cfg(target_os = "android")]
        uploader: Option<ika_video_render::Renderer>,
        codec: LiveVideoCodec,
        hardware: bool,
        encoder: codec::encoder::video::Encoder,
        scaler: Option<scaling::Context>,
        input_dims: (u32, u32),
        output_dims: (u32, u32),
        pixel: Pixel,
        rgba_frame: frame::Video,
        encoded_frame: frame::Video,
        alpha_resizer: Option<alpha::Resizer>,
        pending_masks: alpha::PendingMasks,
        fps: u64,
        last_pts: Option<i64>,
        force_keyframe: bool,
    }

    impl LiveVideoEncoder {
        pub fn new(
            source_width: u32,
            source_height: u32,
            fps: Option<i32>,
            allow_hardware: bool,
        ) -> Result<Self, String> {
            ffmpeg::init().map_err(|e| e.to_string())?;
            let (out_w, out_h) =
                stream_dimensions(source_width, source_height, STREAM_MAX_LONG_EDGE);
            let fps = fps.unwrap_or(DEFAULT_STREAM_FPS).clamp(5, 60);
            let opened = open_best_encoder(out_w, out_h, fps, allow_hardware)?;
            let output_dims = (opened.encoder.width(), opened.encoder.height());
            let encoded_frame = if opened.pixel == Pixel::MEDIACODEC {
                frame::Video::empty()
            } else {
                frame::Video::new(opened.pixel, output_dims.0, output_dims.1)
            };
            Ok(Self {
                #[cfg(target_os = "android")]
                surface: opened.surface,
                #[cfg(target_os = "android")]
                uploader: None,
                codec: opened.codec,
                hardware: opened.hardware,
                encoder: opened.encoder,
                scaler: None,
                input_dims: (0, 0),
                output_dims,
                pixel: opened.pixel,
                rgba_frame: frame::Video::empty(),
                encoded_frame,
                alpha_resizer: None,
                pending_masks: alpha::PendingMasks::default(),
                fps: fps as u64,
                last_pts: None,
                force_keyframe: true,
            })
        }

        pub fn uses_hardware(&self) -> bool {
            self.hardware
        }

        pub fn encode_frame(
            &mut self,
            frame: &CapturedFrame,
            pts_us: u64,
            force_keyframe: bool,
        ) -> Result<Vec<LiveEncodedPacket>, String> {
            self.force_keyframe |= force_keyframe;
            let pts = (pts_us.saturating_mul(self.fps) / MICROSECONDS_PER_SECOND) as i64;
            if self.last_pts.is_some_and(|last| pts <= last) {
                return self.drain_packets();
            }
            match frame {
                CapturedFrame::Pixels {
                    width,
                    height,
                    stride,
                    format,
                    bytes,
                    ..
                } => {
                    if *format == PixelFormat::Rgba && i64::from(*stride) == i64::from(*width) * 4 {
                        self.encode_rgba((*width, *height), bytes, true, pts)
                    } else {
                        let rgba = convert_to_rgba(*width, *height, *stride, *format, bytes)
                            .ok_or("Invalid live frame buffer")?;
                        self.encode_rgba((*width, *height), &rgba, format.has_alpha(), pts)
                    }
                }
                #[cfg(target_os = "android")]
                CapturedFrame::Native {
                    width,
                    height,
                    rotation,
                    image,
                    ..
                } => {
                    let image = image
                        .clone()
                        .downcast::<shrimply_visual_frame::android::AndroidImage>()
                        .map_err(|_| "Invalid native Android capture frame")?;
                    self.encode_native(&image, (*width, *height), *rotation, pts)
                }
            }
        }

        #[cfg(target_os = "android")]
        fn encode_native(
            &mut self,
            image: &std::sync::Arc<shrimply_visual_frame::android::AndroidImage>,
            (width, height): (u32, u32),
            rotation: i32,
            pts: i64,
        ) -> Result<Vec<LiveEncodedPacket>, String> {
            if self.uploader.is_none() {
                self.uploader = Some(ika_video_render::Renderer::new()?);
            }
            let uploader = self.uploader.as_mut().expect("Android capture renderer");
            let (width, height) = stream_dimensions(width, height, STREAM_MAX_LONG_EDGE);
            let (buffer, imported) = uploader.import_android_image(image, (width, height))?;
            imported.wait()?;
            if let Some(surface) = &mut self.surface {
                let (texture, submitted) = uploader.display_texture(&buffer, width, height)?;
                submitted.wait()?;
                let timestamp = (pts as u64).saturating_mul(1_000_000_000) / self.fps;
                let mut layer = ika_video_render::surface::Layer::full(&texture, surface.size());
                layer.sampling = ika_video_render::surface::Sampling::Nearest;
                layer.turns = match rotation {
                    90 => 1,
                    180 => 2,
                    270 => 3,
                    _ => 0,
                };
                let valid =
                    surface.present(panko::Color::TRANSPARENT, &[layer], Some(timestamp.max(1)))?;
                if !valid {
                    return Err("Live encoder surface could not accept the frame".into());
                }
                let mut frame = shrimply_visual_frame::android::encoder_submission(
                    self.output_dims.0,
                    self.output_dims.1,
                )?;
                frame.set_pts(Some(pts));
                self.encoder
                    .send_frame(&frame)
                    .map_err(|error| error.to_string())?;
                self.last_pts = Some(pts);
                self.force_keyframe = false;
                return self.drain_packets();
            }
            let rgba = uploader.readback(&buffer)?;
            if rotation == 0 {
                return self.encode_rgba((width, height), &rgba, false, pts);
            }
            let (width, height) = (width as usize, height as usize);
            let (out_width, out_height) = if matches!(rotation, 90 | 270) {
                (height, width)
            } else {
                (width, height)
            };
            let mut oriented = vec![0; rgba.len()];
            for (index, pixel) in oriented.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (index % out_width, index / out_width);
                let (sx, sy) = match rotation {
                    90 => (y, height - x - 1),
                    180 => (width - x - 1, height - y - 1),
                    270 => (width - y - 1, x),
                    _ => (x, y),
                };
                let offset = (sy * width + sx) * 4;
                pixel.copy_from_slice(&rgba[offset..offset + 4]);
            }
            self.encode_rgba((out_width as u32, out_height as u32), &oriented, false, pts)
        }

        fn encode_rgba(
            &mut self,
            (width, height): (u32, u32),
            rgba: &[u8],
            capture_alpha: bool,
            pts: i64,
        ) -> Result<Vec<LiveEncodedPacket>, String> {
            let row_bytes = width as usize * 4;
            let expected_bytes = row_bytes
                .checked_mul(height as usize)
                .ok_or("Live RGBA frame dimensions overflow")?;
            let rgba = rgba
                .get(..expected_bytes)
                .ok_or("Live RGBA frame buffer is shorter than expected")?;
            if self.input_dims != (width, height) {
                self.rgba_frame = frame::Video::new(Pixel::RGBA, width, height);
                self.input_dims = (width, height);
            }
            let dst_stride = self.rgba_frame.stride(0);
            let dst = self.rgba_frame.data_mut(0);
            for row in 0..height as usize {
                let src = &rgba[row * row_bytes..(row + 1) * row_bytes];
                dst[row * dst_stride..row * dst_stride + row_bytes].copy_from_slice(src);
            }
            let with_alpha = capture_alpha
                && rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != u8::MAX);
            let source = if with_alpha && self.input_dims != self.output_dims {
                if self
                    .alpha_resizer
                    .as_ref()
                    .is_none_or(|resizer| resizer.input != self.input_dims)
                {
                    self.alpha_resizer =
                        Some(alpha::Resizer::new(self.input_dims, self.output_dims)?);
                }
                self.alpha_resizer
                    .as_mut()
                    .expect("alpha resizer initialized")
                    .resize(&mut self.rgba_frame)?
            } else {
                &self.rgba_frame
            };
            let alpha_zlib = if with_alpha {
                alpha::compress(source)?
            } else {
                Vec::new()
            };
            if self.scaler.as_ref().is_none_or(|scaler| {
                let input = scaler.input();
                (input.width, input.height) != (source.width(), source.height())
            }) {
                self.scaler = Some(
                    scaling::Context::get(
                        Pixel::RGBA,
                        source.width(),
                        source.height(),
                        self.pixel,
                        self.output_dims.0,
                        self.output_dims.1,
                        scaling::Flags::BILINEAR,
                    )
                    .map_err(|e| e.to_string())?,
                );
            }
            self.scaler
                .as_mut()
                .expect("scaler initialized")
                .run(source, &mut self.encoded_frame)
                .map_err(|e| e.to_string())?;
            self.encoded_frame.set_pts(Some(pts));
            self.encoded_frame.set_kind(if self.force_keyframe {
                picture::Type::I
            } else {
                picture::Type::None
            });
            self.encoder
                .send_frame(&self.encoded_frame)
                .map_err(|e| e.to_string())?;
            self.pending_masks.insert(pts, alpha_zlib)?;
            self.last_pts = Some(pts);
            self.force_keyframe = false;
            self.drain_packets()
        }

        pub fn drain_packets(&mut self) -> Result<Vec<LiveEncodedPacket>, String> {
            let mut packets = Vec::new();
            let mut packet = ffmpeg::Packet::empty();
            loop {
                match self.encoder.receive_packet(&mut packet) {
                    Ok(()) => {
                        if let Some(data) = packet.data()
                            && !data.is_empty()
                        {
                            packets.push(LiveEncodedPacket {
                                codec: self.codec,
                                keyframe: packet.is_key(),
                                pts_us: (packet.pts().or(self.last_pts).unwrap_or(0).max(0) as u64)
                                    .saturating_mul(MICROSECONDS_PER_SECOND)
                                    / self.fps,
                                width: self.output_dims.0,
                                height: self.output_dims.1,
                                data: data.to_vec(),
                                alpha_zlib: self.pending_masks.take(packet.pts())?,
                            });
                        }
                    }
                    Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => break,
                    Err(ffmpeg::Error::Eof) => break,
                    Err(error) => return Err(error.to_string()),
                }
            }
            Ok(packets)
        }
    }

    struct OpenEncoder {
        codec: LiveVideoCodec,
        hardware: bool,
        encoder: codec::encoder::video::Encoder,
        pixel: Pixel,
        #[cfg(target_os = "android")]
        surface: Option<Renderer>,
    }

    fn open_best_encoder(
        width: u32,
        height: u32,
        fps: i32,
        allow_hardware: bool,
    ) -> Result<OpenEncoder, String> {
        let mut errors = Vec::new();
        #[cfg(target_os = "android")]
        let hardware = ANDROID_ENCODERS
            .lock()
            .expect("Android encoder inventory poisoned")
            .clone();
        let candidates = ENCODER_CANDIDATES.iter().flat_map(|candidate| {
            #[cfg(target_os = "android")]
            if candidate.name.ends_with("_mediacodec") {
                return hardware
                    .iter()
                    .filter(|(codec, _, _, _)| *codec == candidate.codec)
                    .filter_map(|(_, name, width_alignment, height_alignment)| {
                        let width = width.checked_next_multiple_of((*width_alignment).max(2))?;
                        let height = height.checked_next_multiple_of((*height_alignment).max(2))?;
                        Some((candidate, Some(name.as_str()), width, height))
                    })
                    .collect();
            }
            vec![(candidate, None::<&str>, width, height)]
        });
        for (candidate, device_name, width, height) in candidates {
            let hardware = !candidate.name.starts_with("lib");
            if hardware && !allow_hardware {
                continue;
            }
            let Some(codec) = codec::encoder::find_by_name(candidate.name) else {
                continue;
            };
            let pixel = candidate.pixel;
            let mut encoder = match codec::Context::new_with_codec(codec).encoder().video() {
                Ok(enc) => enc,
                Err(error) => {
                    errors.push(format!("{}: {error}", candidate.name));
                    continue;
                }
            };
            let rate = ffmpeg::Rational(fps, 1);
            encoder.set_width(width);
            encoder.set_height(height);
            encoder.set_format(pixel);
            encoder.set_time_base(rate.invert());
            encoder.set_frame_rate(Some(rate));
            encoder.set_bit_rate(DEFAULT_BITRATE_BPS);
            encoder.set_max_bit_rate(DEFAULT_BITRATE_BPS);
            encoder.set_max_b_frames(0);
            encoder.set_gop(
                (fps as u32)
                    .saturating_mul(KEYFRAME_INTERVAL_SECONDS)
                    .max(1),
            );

            let mut options = ffmpeg::Dictionary::new();
            options.set("minrate", &DEFAULT_BITRATE_BPS.to_string());
            options.set("bufsize", &RATE_CONTROL_BUFFER_BITS.to_string());
            if let Some(device_name) = device_name {
                options.set("codec_name", device_name);
            }
            match candidate.name {
                "hevc_nvenc" | "h264_nvenc" => {
                    options.set("preset", "p1");
                    options.set("tune", "ull");
                    options.set("rc", "cbr");
                    options.set("zerolatency", "1");
                    options.set("delay", "0");
                    options.set("bf", "0");
                    options.set("forced-idr", "1");
                }
                "hevc_videotoolbox" | "h264_videotoolbox" => {
                    options.set("realtime", "1");
                    options.set("allow_sw", "0");
                    options.set("prio_speed", "1");
                    options.set("constant_bit_rate", "1");
                }
                "hevc_amf" | "h264_amf" => {
                    options.set("usage", "ultralowlatency");
                    options.set("quality", "speed");
                    options.set("rc", "cbr");
                    options.set("async_depth", "1");
                    options.set("header_insertion_mode", "idr");
                }
                "hevc_qsv" | "h264_qsv" => {
                    options.set("preset", "veryfast");
                    options.set("async_depth", "1");
                    options.set("low_delay_brc", "1");
                }
                "hevc_mediacodec" | "h264_mediacodec" => {
                    options.set("bitrate_mode", "cbr");
                    options.set("ndk_codec", "1");
                    options.set("repeat_headers", "1");
                    options.set("operating_rate", &fps.to_string());
                }
                "libvpx-vp9" => {
                    options.set("deadline", "realtime");
                    options.set("cpu-used", "8");
                    options.set("lag-in-frames", "0");
                    options.set("error-resilient", "1");
                    options.set("row-mt", "1");
                }
                "libx264" => {
                    options.set("preset", "ultrafast");
                    options.set("tune", "zerolatency");
                    options.set("nal-hrd", "cbr");
                    options.set("forced-idr", "1");
                }
                _ => {}
            }
            let opened = (|| {
                #[cfg(target_os = "android")]
                let window = (pixel == Pixel::MEDIACODEC)
                    .then(|| {
                        if !ika_video_render::device::Device::get()?.presentation_timing {
                            return Err(
                                "Android encoder surface requires Vulkan presentation timing"
                                    .into(),
                            );
                        }
                        shrimply_visual_frame::android::encoder_surface(&mut encoder)
                    })
                    .transpose()?;
                let encoder = encoder
                    .open_as_with(codec, options)
                    .map_err(|error| error.to_string())?;
                #[cfg(target_os = "android")]
                let surface = window
                    .map(|window| {
                        let renderer = Renderer::try_new(&window, width, height)?;
                        if renderer.size() != (encoder.width(), encoder.height()) {
                            return Err("Live encoder surface has an unexpected size".into());
                        }
                        Ok::<_, String>(renderer)
                    })
                    .transpose()?;
                Ok::<_, String>(OpenEncoder {
                    codec: candidate.codec,
                    hardware,
                    encoder,
                    pixel,
                    #[cfg(target_os = "android")]
                    surface,
                })
            })();
            match opened {
                Ok(opened) => {
                    tracing::info!(
                        encoder = candidate.name,
                        ?device_name,
                        codec = ?candidate.codec,
                        width,
                        height,
                        fps,
                        bitrate = DEFAULT_BITRATE_BPS,
                        "Opened live preview stream encoder"
                    );
                    return Ok(opened);
                }
                Err(error) => {
                    errors.push(format!("{}: {error}", candidate.name));
                }
            }
        }
        Err(format!(
            "No live video encoder available: {}",
            errors.join("; ")
        ))
    }

    pub struct LiveVideoDecoder {
        decoder: codec::decoder::Video,
        output_dims: (u32, u32),
        scaler: Option<scaling::Context>,
        decoded: frame::Video,
        rgba: frame::Video,
        synced: bool,
        pending_masks: alpha::PendingMasks,
    }

    impl LiveVideoDecoder {
        pub fn new(live_codec: LiveVideoCodec, output_dims: (u32, u32)) -> Result<Self, String> {
            ffmpeg::init().map_err(|e| e.to_string())?;
            let id = match live_codec {
                LiveVideoCodec::Hevc => codec::Id::HEVC,
                LiveVideoCodec::H264 => codec::Id::H264,
                LiveVideoCodec::Vp9 => codec::Id::VP9,
            };
            let decoder_codec = codec::decoder::find(id)
                .ok_or_else(|| format!("FFmpeg decoder for {live_codec:?} not found"))?;
            let mut context = codec::Context::new_with_codec(decoder_codec);
            unsafe {
                (*context.as_mut_ptr()).flags |= ffmpeg::sys::AV_CODEC_FLAG_LOW_DELAY as i32;
                (*context.as_mut_ptr()).thread_count = 2;
            }
            let decoder = context.decoder().video().map_err(|e| e.to_string())?;
            Ok(Self {
                decoder,
                output_dims,
                scaler: None,
                decoded: frame::Video::empty(),
                rgba: frame::Video::empty(),
                synced: false,
                pending_masks: alpha::PendingMasks::default(),
            })
        }

        pub fn reset_sync(&mut self) {
            self.synced = false;
            self.decoder.flush();
            self.pending_masks = alpha::PendingMasks::default();
        }

        pub fn decode(
            &mut self,
            data: &[u8],
            alpha_zlib: &[u8],
            keyframe: bool,
            pts_us: u64,
        ) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            if !self.synced {
                if !keyframe {
                    return Ok(None);
                }
                self.synced = true;
            }
            let decoded = self.decode_packet(data, alpha_zlib, pts_us);
            if decoded.is_err() {
                self.reset_sync();
            }
            decoded
        }

        fn decode_packet(
            &mut self,
            data: &[u8],
            alpha_zlib: &[u8],
            pts_us: u64,
        ) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            let mut av_packet = ffmpeg::Packet::copy(data);
            let pts = i64::try_from(pts_us).map_err(|_| "Invalid live video timestamp")?;
            av_packet.set_pts(Some(pts));
            self.decoder
                .send_packet(&av_packet)
                .map_err(|error| error.to_string())?;
            self.pending_masks.insert(pts, alpha_zlib.to_vec())?;
            let mut latest = None;
            loop {
                match self.decoder.receive_frame(&mut self.decoded) {
                    Ok(()) => {
                        let w = self.decoded.width();
                        let h = self.decoded.height();
                        let fmt = self.decoded.format();
                        if w == 0 || h == 0 {
                            continue;
                        }
                        let mask = self.pending_masks.take(self.decoded.pts())?;
                        if !mask.is_empty() && (w, h) != self.output_dims {
                            return Err("Live alpha dimensions do not match decoded video".into());
                        }
                        if self.scaler.as_ref().is_none_or(|scaler| {
                            let input = scaler.input();
                            (input.format, input.width, input.height) != (fmt, w, h)
                        }) {
                            self.scaler = Some(
                                scaling::Context::get(
                                    fmt,
                                    w,
                                    h,
                                    Pixel::RGBA,
                                    w,
                                    h,
                                    scaling::Flags::BILINEAR,
                                )
                                .map_err(|e| e.to_string())?,
                            );
                            self.rgba = frame::Video::new(Pixel::RGBA, w, h);
                        }
                        self.scaler
                            .as_mut()
                            .expect("decoder scaler initialized")
                            .run(&self.decoded, &mut self.rgba)
                            .map_err(|e| e.to_string())?;
                        let row_bytes = w as usize * 4;
                        let stride = self.rgba.stride(0);
                        let src = self.rgba.data(0);
                        let mut out = vec![0_u8; row_bytes * h as usize];
                        for row in 0..h as usize {
                            out[row * row_bytes..(row + 1) * row_bytes]
                                .copy_from_slice(&src[row * stride..row * stride + row_bytes]);
                        }
                        alpha::apply(&mask, w, h, &mut out)?;
                        latest = Some((w, h, out));
                    }
                    Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => break,
                    Err(ffmpeg::Error::Eof) => break,
                    Err(error) => return Err(error.to_string()),
                }
            }
            Ok(latest)
        }
    }
}

#[cfg(feature = "stream")]
pub use codec_impl::{LiveVideoDecoder, LiveVideoEncoder};

#[cfg(all(feature = "stream", target_os = "android"))]
pub use codec_impl::set_android_hardware_encoders;
