//! Stateful low-latency video streaming with hardware encoding preferred.
pub use shrimply_project_types::LiveVideoCodec;

pub const STREAM_MAX_LONG_EDGE: u32 = 960;

#[derive(Clone, Debug)]
pub struct LiveEncodedPacket {
    pub codec: LiveVideoCodec,
    pub keyframe: bool,
    pub pts_us: u64,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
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
    use crate::live_preview::{PixelFormat, convert_to_rgba};
    use ffmpeg::{codec, format::Pixel, frame, picture, software::scaling};
    use ffmpeg_next as ffmpeg;

    const DEFAULT_STREAM_FPS: i32 = 24;
    const DEFAULT_BITRATE_BPS: usize = 750_000;
    const RATE_CONTROL_BUFFER_BITS: usize = DEFAULT_BITRATE_BPS / 4;
    const KEYFRAME_INTERVAL_SECONDS: u32 = 2;
    const MICROSECONDS_PER_SECOND: u64 = 1_000_000;

    #[cfg(target_os = "android")]
    static ANDROID_ENCODERS: std::sync::Mutex<Vec<(LiveVideoCodec, String, bool)>> =
        std::sync::Mutex::new(Vec::new());

    #[cfg(target_os = "android")]
    pub fn set_android_hardware_encoders(encoders: Vec<(LiveVideoCodec, String, bool)>) {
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
            pixel: Pixel::NV12,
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
            pixel: Pixel::NV12,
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

    pub struct RawVideoFrame<'a> {
        pub width: u32,
        pub height: u32,
        pub stride: i32,
        pub format: PixelFormat,
        pub bytes: &'a [u8],
    }

    pub struct LiveVideoEncoder {
        codec: LiveVideoCodec,
        encoder: codec::encoder::video::Encoder,
        scaler: Option<scaling::Context>,
        input_dims: (u32, u32),
        output_dims: (u32, u32),
        pixel: Pixel,
        rgba_frame: frame::Video,
        encoded_frame: frame::Video,
        fps: u64,
        last_pts: Option<i64>,
        force_keyframe: bool,
    }

    impl LiveVideoEncoder {
        pub fn new(
            source_width: u32,
            source_height: u32,
            fps: Option<i32>,
        ) -> Result<Self, String> {
            ffmpeg::init().map_err(|e| e.to_string())?;
            let (out_w, out_h) =
                stream_dimensions(source_width, source_height, STREAM_MAX_LONG_EDGE);
            let fps = fps.unwrap_or(DEFAULT_STREAM_FPS).clamp(5, 60);
            let (codec, encoder, pixel) = open_best_encoder(out_w, out_h, fps)?;
            Ok(Self {
                codec,
                encoder,
                scaler: None,
                input_dims: (0, 0),
                output_dims: (out_w, out_h),
                pixel,
                rgba_frame: frame::Video::empty(),
                encoded_frame: frame::Video::new(pixel, out_w, out_h),
                fps: fps as u64,
                last_pts: None,
                force_keyframe: true,
            })
        }

        pub fn codec(&self) -> LiveVideoCodec {
            self.codec
        }

        pub fn output_size(&self) -> (u32, u32) {
            self.output_dims
        }

        pub fn encode_frame(
            &mut self,
            frame: RawVideoFrame<'_>,
            pts_us: u64,
            force_keyframe: bool,
        ) -> Result<Vec<LiveEncodedPacket>, String> {
            self.force_keyframe |= force_keyframe;
            let pts = (pts_us.saturating_mul(self.fps) / MICROSECONDS_PER_SECOND) as i64;
            if self.last_pts.is_some_and(|last| pts <= last) {
                return self.drain_packets();
            }
            if frame.format == PixelFormat::Rgba
                && i64::from(frame.stride) == i64::from(frame.width) * 4
            {
                return self.encode_rgba(frame.width, frame.height, frame.bytes, pts);
            }
            let rgba = convert_to_rgba(
                frame.width,
                frame.height,
                frame.stride,
                frame.format,
                frame.bytes,
            )
            .ok_or("Invalid live frame buffer")?;
            self.encode_rgba(frame.width, frame.height, &rgba, pts)
        }

        fn encode_rgba(
            &mut self,
            width: u32,
            height: u32,
            rgba: &[u8],
            pts: i64,
        ) -> Result<Vec<LiveEncodedPacket>, String> {
            if self.input_dims != (width, height) || self.scaler.is_none() {
                self.scaler = Some(
                    scaling::Context::get(
                        Pixel::RGBA,
                        width,
                        height,
                        self.pixel,
                        self.output_dims.0,
                        self.output_dims.1,
                        scaling::Flags::BILINEAR,
                    )
                    .map_err(|e| e.to_string())?,
                );
                self.rgba_frame = frame::Video::new(Pixel::RGBA, width, height);
                self.input_dims = (width, height);
            }
            let row_bytes = width as usize * 4;
            let expected_bytes = row_bytes
                .checked_mul(height as usize)
                .ok_or("Live RGBA frame dimensions overflow")?;
            if rgba.len() < expected_bytes {
                return Err("Live RGBA frame buffer is shorter than expected".into());
            }
            let dst_stride = self.rgba_frame.stride(0);
            let dst = self.rgba_frame.data_mut(0);
            for row in 0..height as usize {
                let src = &rgba[row * row_bytes..(row + 1) * row_bytes];
                dst[row * dst_stride..row * dst_stride + row_bytes].copy_from_slice(src);
            }
            self.scaler
                .as_mut()
                .expect("scaler initialized")
                .run(&self.rgba_frame, &mut self.encoded_frame)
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

    fn open_best_encoder(
        width: u32,
        height: u32,
        fps: i32,
    ) -> Result<(LiveVideoCodec, codec::encoder::video::Encoder, Pixel), String> {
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
                    .filter(|(codec, _, _)| *codec == candidate.codec)
                    .map(|(_, name, nv12)| {
                        (
                            candidate,
                            if *nv12 { Pixel::NV12 } else { Pixel::YUV420P },
                            Some(name.as_str()),
                        )
                    })
                    .collect();
            }
            vec![(candidate, candidate.pixel, None::<&str>)]
        });
        for (candidate, pixel, device_name) in candidates {
            let Some(codec) = codec::encoder::find_by_name(candidate.name) else {
                continue;
            };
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
            match encoder.open_as_with(codec, options) {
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
                    return Ok((candidate.codec, opened, pixel));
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
        codec: LiveVideoCodec,
        decoder: codec::decoder::Video,
        scaler: Option<scaling::Context>,
        scaler_key: (Pixel, u32, u32),
        decoded: frame::Video,
        rgba: frame::Video,
        synced: bool,
    }

    impl LiveVideoDecoder {
        pub fn new(live_codec: LiveVideoCodec) -> Result<Self, String> {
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
                codec: live_codec,
                decoder,
                scaler: None,
                scaler_key: (Pixel::None, 0, 0),
                decoded: frame::Video::empty(),
                rgba: frame::Video::empty(),
                synced: false,
            })
        }

        pub fn codec(&self) -> LiveVideoCodec {
            self.codec
        }

        pub fn reset_sync(&mut self) {
            self.synced = false;
            self.decoder.flush();
        }

        pub fn decode(
            &mut self,
            data: &[u8],
            keyframe: bool,
            pts_us: u64,
        ) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            if !self.synced {
                if !keyframe {
                    return Ok(None);
                }
                self.synced = true;
            }
            let mut av_packet = ffmpeg::Packet::copy(data);
            av_packet.set_pts(Some(pts_us as i64));
            if let Err(error) = self.decoder.send_packet(&av_packet) {
                self.reset_sync();
                return Err(error.to_string());
            }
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
                        if self.scaler.is_none() || self.scaler_key != (fmt, w, h) {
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
                            self.scaler_key = (fmt, w, h);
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
                        latest = Some((w, h, out));
                    }
                    Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => break,
                    Err(ffmpeg::Error::Eof) => break,
                    Err(error) => {
                        self.reset_sync();
                        return Err(error.to_string());
                    }
                }
            }
            Ok(latest)
        }
    }
}

#[cfg(feature = "stream")]
pub use codec_impl::{LiveVideoDecoder, LiveVideoEncoder, RawVideoFrame};

#[cfg(all(feature = "stream", target_os = "android"))]
pub use codec_impl::set_android_hardware_encoders;
