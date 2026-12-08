//! Stateful low-latency video streaming with hardware encoding preferred.
pub use shrimply_project_types::LiveVideoCodec;

#[cfg(feature = "stream")]
mod alpha;
#[cfg(all(feature = "stream", target_os = "android"))]
mod android;
#[cfg(feature = "stream")]
mod scaler;

pub const STREAM_MAX_LONG_EDGE: u32 = 1920;
pub const STREAM_MAX_SHORT_EDGE: u32 = 1080;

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
    let long = u64::from(width.max(height));
    let short = u64::from(width.min(height));
    let max_long = u64::from(max_long_edge).min(long);
    let max_short = u64::from(STREAM_MAX_SHORT_EDGE).min(short);
    let (num, den) = if max_short * long < max_long * short {
        (max_short, short)
    } else {
        (max_long, long)
    };
    let scale = |edge| (((u64::from(edge) * num / den) as u32) & !1).max(16);
    (scale(width), scale(height))
}

#[cfg(feature = "stream")]
mod codec_impl {
    #[cfg(target_os = "android")]
    use super::android::EncoderSurface;
    use super::scaler::{FrameScaler, PackedFrame, ScalerInput};
    use super::*;
    use crate::live_preview::{CapturedFrame, PixelFormat, packed_rows};
    use ffmpeg::{codec, format::Pixel, frame, picture};
    use ffmpeg_next as ffmpeg;

    const DEFAULT_STREAM_FPS: i32 = 60;
    const FULL_HD_BITRATE_BPS: u64 = 5_000_000;
    const MIN_BITRATE_BPS: u64 = 750_000;
    const KEYFRAME_INTERVAL_SECONDS: u32 = 1;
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
        surface: Option<EncoderSurface>,
        #[cfg(target_os = "android")]
        uploader: Option<ika_video_render::Renderer>,
        codec: LiveVideoCodec,
        hardware: bool,
        encoder: codec::encoder::video::Encoder,
        scaler: FrameScaler,
        output_dims: (u32, u32),
        pixel: Pixel,
        input_frame: frame::Video,
        encoded_frame: frame::Video,
        alpha_resizer: Option<alpha::Resizer>,
        pending_masks: alpha::PendingMasks,
        fps: u64,
        next_capture_tick: Option<u64>,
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
            Ok(Self {
                #[cfg(target_os = "android")]
                surface: opened.surface,
                #[cfg(target_os = "android")]
                uploader: None,
                codec: opened.codec,
                hardware: opened.hardware,
                encoder: opened.encoder,
                scaler: FrameScaler::new()?,
                output_dims,
                pixel: opened.pixel,
                input_frame: frame::Video::empty(),
                encoded_frame: frame::Video::empty(),
                alpha_resizer: None,
                pending_masks: alpha::PendingMasks::default(),
                fps: fps as u64,
                next_capture_tick: None,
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
            // Anchor the cadence to capture time, leaving room for callback jitter at vsync.
            let tick = pts_us.saturating_mul(self.fps);
            let next = self.next_capture_tick.unwrap_or(tick);
            if tick.saturating_add(MICROSECONDS_PER_SECOND / 4) < next {
                return self.drain_packets();
            }
            let interval = MICROSECONDS_PER_SECOND;
            self.next_capture_tick = Some(if tick > next.saturating_add(interval) {
                tick.saturating_add(interval)
            } else {
                next.saturating_add(interval)
            });
            let mut pts = (tick / interval) as i64;
            if let Some(last) = self.last_pts {
                pts = pts.max(last + 1);
            }
            match frame {
                CapturedFrame::Pixels {
                    width,
                    height,
                    stride,
                    format,
                    bytes,
                    ..
                } => self.encode_pixels((*width, *height), *stride, *format, bytes, pts),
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
            if let Some(surface) = &mut self.surface {
                let timestamp = pts.saturating_mul(1_000_000_000) / self.fps as i64;
                let alpha_plane = surface.present(image, rotation, timestamp.max(1))?;
                let mut frame = shrimply_visual_frame::android::encoder_submission(
                    self.output_dims.0,
                    self.output_dims.1,
                )?;
                frame.set_pts(Some(pts));
                self.encoder
                    .send_frame(&frame)
                    .map_err(|error| error.to_string())?;
                self.pending_masks
                    .insert(pts, alpha::compress_plane(alpha_plane)?)?;
                self.last_pts = Some(pts);
                self.force_keyframe = false;
                return self.drain_packets();
            }
            if self.uploader.is_none() {
                self.uploader = Some(ika_video_render::Renderer::new()?);
            }
            let uploader = self.uploader.as_mut().expect("Android capture renderer");
            let (width, height) = stream_dimensions(width, height, STREAM_MAX_LONG_EDGE);
            let (buffer, imported) = uploader.import_android_image(image, (width, height))?;
            imported.wait()?;
            let rgba = uploader.readback(&buffer)?;
            let format = if image.has_alpha() {
                PixelFormat::Rgba
            } else {
                PixelFormat::Rgbx
            };
            if rotation == 0 {
                return self.encode_pixels((width, height), width as i32 * 4, format, &rgba, pts);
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
            self.encode_pixels(
                (out_width as u32, out_height as u32),
                out_width as i32 * 4,
                format,
                &oriented,
                pts,
            )
        }

        fn encode_pixels(
            &mut self,
            (width, height): (u32, u32),
            stride: i32,
            format: PixelFormat,
            bytes: &[u8],
            pts: i64,
        ) -> Result<Vec<LiveEncodedPacket>, String> {
            let rows =
                packed_rows(width, height, stride, bytes).ok_or("Invalid live frame buffer")?;
            let with_alpha = format.has_alpha()
                && rows
                    .clone()
                    .any(|row| row[3..].iter().step_by(4).any(|&alpha| alpha != u8::MAX));
            let input_pixel = match (format, with_alpha) {
                (PixelFormat::Rgba, true) => Pixel::RGBA,
                (PixelFormat::Rgba | PixelFormat::Rgbx, false) => Pixel::RGBZ,
                (_, true) => Pixel::BGRA,
                (_, false) => Pixel::BGRZ,
            };
            let input = (input_pixel, width, height);
            let shrink_alpha = with_alpha && (width, height) != self.output_dims;
            let half_size =
                shrink_alpha && (width, height) == (self.output_dims.0 * 2, self.output_dims.1 * 2);
            let premultiplied = format == PixelFormat::BgraPremultiplied;
            let borrowed = if !with_alpha || (shrink_alpha && premultiplied && !half_size) {
                PackedFrame::from_padded_rows(input, stride, bytes)
            } else {
                None
            };
            if !half_size && borrowed.is_none() {
                prepare_frame(&mut self.input_frame, input);
                let dst_stride = self.input_frame.stride(0);
                for (dst, src) in self
                    .input_frame
                    .data_mut(0)
                    .chunks_mut(dst_stride)
                    .zip(rows.clone())
                {
                    dst[..src.len()].copy_from_slice(src);
                }
                // Resize associated color together with alpha to keep edges clean.
                if shrink_alpha && !premultiplied {
                    alpha::premultiply(&mut self.input_frame);
                } else if with_alpha && !shrink_alpha && premultiplied {
                    alpha::unpremultiply(&mut self.input_frame);
                }
            }
            let input_frame = borrowed
                .as_ref()
                .map_or_else(|| ScalerInput::from(&self.input_frame), ScalerInput::from);
            let (source, alpha_zlib) = if shrink_alpha {
                if self
                    .alpha_resizer
                    .as_ref()
                    .is_none_or(|resizer| resizer.input != input)
                {
                    self.alpha_resizer = Some(alpha::Resizer::new(input, self.output_dims)?);
                }
                let resizer = self
                    .alpha_resizer
                    .as_mut()
                    .expect("alpha resizer initialized");
                let resized = if half_size {
                    resizer.halve(rows, premultiplied)
                } else {
                    resizer.resize(input_frame)?
                };
                (resized.into(), alpha::compress(resized)?)
            } else if with_alpha {
                (input_frame, alpha::compress(&self.input_frame)?)
            } else {
                (input_frame, Vec::new())
            };
            let output_format = (self.pixel, self.output_dims.0, self.output_dims.1);
            prepare_frame(&mut self.encoded_frame, output_format);
            self.scaler.run(source, &mut self.encoded_frame)?;
            let encoded = &mut self.encoded_frame;
            encoded.set_pts(Some(pts));
            encoded.set_kind(if self.force_keyframe {
                picture::Type::I
            } else {
                picture::Type::None
            });
            self.encoder
                .send_frame(encoded)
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

    fn prepare_frame(frame: &mut frame::Video, (pixel, width, height): (Pixel, u32, u32)) {
        // An encoder can retain its input. Allocate a replacement instead of
        // copying pixels we are about to overwrite into a writable buffer.
        if (frame.format(), frame.width(), frame.height()) != (pixel, width, height)
            || unsafe { ffmpeg::sys::av_frame_is_writable(frame.as_mut_ptr()) } == 0
        {
            *frame = frame::Video::new(pixel, width, height);
        }
    }

    struct OpenEncoder {
        codec: LiveVideoCodec,
        hardware: bool,
        encoder: codec::encoder::video::Encoder,
        pixel: Pixel,
        #[cfg(target_os = "android")]
        surface: Option<EncoderSurface>,
    }

    #[cfg(target_os = "android")]
    fn aligned_stream_edge(edge: u32, alignment: u32, limit: u32) -> Option<u32> {
        let alignment = alignment.max(2);
        edge.checked_next_multiple_of(alignment)
            .filter(|&size| size <= limit)
            .or_else(|| {
                let aligned = limit / alignment * alignment;
                (aligned >= 16).then_some(aligned)
            })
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
                let (max_width, max_height) = if width >= height {
                    (STREAM_MAX_LONG_EDGE, STREAM_MAX_SHORT_EDGE)
                } else {
                    (STREAM_MAX_SHORT_EDGE, STREAM_MAX_LONG_EDGE)
                };
                return hardware
                    .iter()
                    .filter(|(codec, _, _, _)| *codec == candidate.codec)
                    .filter_map(|(_, name, width_alignment, height_alignment)| {
                        let width = aligned_stream_edge(width, *width_alignment, max_width)?;
                        let height = aligned_stream_edge(height, *height_alignment, max_height)?;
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
            let pixel_rate = u64::from(width) * u64::from(height) * fps as u64;
            let full_hd_rate = u64::from(STREAM_MAX_LONG_EDGE)
                * u64::from(STREAM_MAX_SHORT_EDGE)
                * DEFAULT_STREAM_FPS as u64;
            let bitrate =
                (FULL_HD_BITRATE_BPS * pixel_rate / full_hd_rate).max(MIN_BITRATE_BPS) as usize;
            encoder.set_bit_rate(bitrate);
            encoder.set_max_bit_rate(bitrate);
            encoder.set_max_b_frames(0);
            encoder.set_gop(
                (fps as u32)
                    .saturating_mul(KEYFRAME_INTERVAL_SECONDS)
                    .max(1),
            );

            let mut options = ffmpeg::Dictionary::new();
            options.set("minrate", &bitrate.to_string());
            options.set("bufsize", &(bitrate / 4).to_string());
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
                    .then(|| shrimply_visual_frame::android::encoder_surface(&mut encoder))
                    .transpose()?;
                let encoder = encoder
                    .open_as_with(codec, options)
                    .map_err(|error| error.to_string())?;
                #[cfg(target_os = "android")]
                let surface = window
                    .map(|window| unsafe {
                        EncoderSurface::new(window.ptr().cast(), encoder.width(), encoder.height())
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
                        bitrate,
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
        scaler: FrameScaler,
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
                (*context.as_mut_ptr()).thread_type = ffmpeg::sys::FF_THREAD_SLICE;
            }
            let decoder = context.decoder().video().map_err(|e| e.to_string())?;
            Ok(Self {
                decoder,
                output_dims,
                scaler: FrameScaler::new()?,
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
                        if w == 0 || h == 0 {
                            continue;
                        }
                        let mask = self.pending_masks.take(self.decoded.pts())?;
                        if !mask.is_empty() && (w, h) != self.output_dims {
                            return Err("Live alpha dimensions do not match decoded video".into());
                        }
                        if (self.rgba.width(), self.rgba.height()) != (w, h) {
                            self.rgba = frame::Video::new(Pixel::RGBA, w, h);
                        }
                        self.scaler.run(&self.decoded, &mut self.rgba)?;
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
