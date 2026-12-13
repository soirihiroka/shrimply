//! Stateful low-latency video streaming with hardware encoding preferred.
pub use shrimply_project_types::LiveVideoCodec;

#[cfg(all(
    feature = "stream",
    any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    )
))]
mod alpha;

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

#[cfg(all(
    feature = "stream",
    any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    )
))]
mod codec_impl {
    use super::*;
    use crate::live_preview::{CapturedFrame, PixelFormat, copy_strided_to_packed, packed_rows};
    use crate::scaler::{FrameScaler, PackedFrame, ScalerInput, drain_packets, is_eagain};
    use ffmpeg::{codec, format::Pixel, frame, picture};
    use ffmpeg_next as ffmpeg;

    const DEFAULT_STREAM_FPS: i32 = 60;
    const FULL_HD_BITRATE_BPS: u64 = 5_000_000;
    const MIN_BITRATE_BPS: u64 = 750_000;
    const KEYFRAME_INTERVAL_SECONDS: u32 = 1;
    const MICROSECONDS_PER_SECOND: u64 = 1_000_000;

    struct EncoderCandidate {
        name: &'static str,
        codec: LiveVideoCodec,
        pixel: Pixel,
        options: &'static [(&'static str, &'static str)],
    }

    const NVENC_OPTS: &[(&str, &str)] = &[
        ("preset", "p1"),
        ("tune", "ull"),
        ("rc", "cbr"),
        ("zerolatency", "1"),
        ("delay", "0"),
        ("bf", "0"),
        ("forced-idr", "1"),
    ];
    const VIDEOTOOLBOX_OPTS: &[(&str, &str)] = &[
        ("realtime", "1"),
        ("allow_sw", "0"),
        ("prio_speed", "1"),
        ("constant_bit_rate", "1"),
    ];
    const AMF_OPTS: &[(&str, &str)] = &[
        ("usage", "ultralowlatency"),
        ("quality", "speed"),
        ("rc", "cbr"),
        ("async_depth", "1"),
        ("header_insertion_mode", "idr"),
    ];
    const QSV_OPTS: &[(&str, &str)] = &[
        ("preset", "veryfast"),
        ("async_depth", "1"),
        ("low_delay_brc", "1"),
    ];
    const VP9_OPTS: &[(&str, &str)] = &[
        ("deadline", "realtime"),
        ("cpu-used", "8"),
        ("lag-in-frames", "0"),
        ("error-resilient", "1"),
        ("row-mt", "1"),
    ];
    const X264_OPTS: &[(&str, &str)] = &[
        ("preset", "ultrafast"),
        ("tune", "zerolatency"),
        ("nal-hrd", "cbr"),
        ("forced-idr", "1"),
    ];

    /// Prefer hardware HEVC, then hardware AVC, then software.
    const ENCODER_CANDIDATES: &[EncoderCandidate] = &[
        EncoderCandidate {
            name: "hevc_nvenc",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::YUV420P,
            options: NVENC_OPTS,
        },
        EncoderCandidate {
            name: "hevc_videotoolbox",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::NV12,
            options: VIDEOTOOLBOX_OPTS,
        },
        EncoderCandidate {
            name: "hevc_amf",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::NV12,
            options: AMF_OPTS,
        },
        EncoderCandidate {
            name: "hevc_qsv",
            codec: LiveVideoCodec::Hevc,
            pixel: Pixel::NV12,
            options: QSV_OPTS,
        },
        EncoderCandidate {
            name: "h264_nvenc",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::YUV420P,
            options: NVENC_OPTS,
        },
        EncoderCandidate {
            name: "h264_videotoolbox",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::NV12,
            options: VIDEOTOOLBOX_OPTS,
        },
        EncoderCandidate {
            name: "h264_amf",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::NV12,
            options: AMF_OPTS,
        },
        EncoderCandidate {
            name: "h264_qsv",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::NV12,
            options: QSV_OPTS,
        },
        EncoderCandidate {
            name: "libvpx-vp9",
            codec: LiveVideoCodec::Vp9,
            pixel: Pixel::YUV420P,
            options: VP9_OPTS,
        },
        EncoderCandidate {
            name: "libx264",
            codec: LiveVideoCodec::H264,
            pixel: Pixel::YUV420P,
            options: X264_OPTS,
        },
    ];

    pub struct LiveVideoEncoder {
        codec: LiveVideoCodec,
        hardware: bool,
        encoder: codec::encoder::video::Encoder,
        scaler: FrameScaler,
        output_dims: (u32, u32),
        pixel: Pixel,
        input_frame: frame::Video,
        encoded_frame: frame::Video,
        alpha_resizer: Option<(FrameScaler, frame::Video)>,
        alpha_scratch: Vec<u8>,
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
                codec: opened.codec,
                hardware: opened.hardware,
                encoder: opened.encoder,
                scaler: FrameScaler::new(c"fast_bilinear")?,
                output_dims,
                pixel: opened.pixel,
                input_frame: frame::Video::empty(),
                encoded_frame: frame::Video::empty(),
                alpha_resizer: None,
                alpha_scratch: Vec::new(),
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
            let CapturedFrame::Pixels {
                width,
                height,
                stride,
                format,
                bytes,
                ..
            } = frame;
            self.encode_pixels((*width, *height), *stride, *format, bytes, pts)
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
            let premultiplied = format == PixelFormat::BgraPremultiplied;
            let borrowed = if !with_alpha || (shrink_alpha && premultiplied) {
                PackedFrame::from_padded_rows(input, stride, bytes)
            } else {
                None
            };
            if borrowed.is_none() {
                prepare_frame(&mut self.input_frame, input);
                let dst_stride = self.input_frame.stride(0);
                for (dst, src) in self
                    .input_frame
                    .data_mut(0)
                    .chunks_mut(dst_stride)
                    .zip(rows)
                {
                    dst[..src.len()].copy_from_slice(src);
                }
                // Resize associated color together with alpha to keep edges clean.
                if shrink_alpha && !premultiplied {
                    alpha::convert_alpha(&mut self.input_frame, true);
                } else if with_alpha && !shrink_alpha && premultiplied {
                    alpha::convert_alpha(&mut self.input_frame, false);
                }
            }
            let input_frame = borrowed
                .as_ref()
                .map_or_else(|| ScalerInput::from(&self.input_frame), ScalerInput::from);
            let (source, alpha_zlib) = if shrink_alpha {
                let (scaler, resized) = match &mut self.alpha_resizer {
                    Some(pair) => pair,
                    slot @ None => {
                        slot.insert((FrameScaler::new(c"fast_bilinear")?, frame::Video::empty()))
                    }
                };
                prepare_frame(
                    resized,
                    (input_pixel, self.output_dims.0, self.output_dims.1),
                );
                scaler.run(input_frame, resized)?;
                alpha::convert_alpha(resized, false);
                let compressed = alpha::compress(resized, &mut self.alpha_scratch)?;
                (ScalerInput::from(&*resized), compressed)
            } else if with_alpha {
                (
                    input_frame,
                    alpha::compress(&self.input_frame, &mut self.alpha_scratch)?,
                )
            } else {
                (input_frame, Vec::new())
            };
            prepare_frame(
                &mut self.encoded_frame,
                (self.pixel, self.output_dims.0, self.output_dims.1),
            );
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
            let (codec, output_dims, fps, last_pts) =
                (self.codec, self.output_dims, self.fps, self.last_pts);
            let pending_masks = &mut self.pending_masks;
            drain_packets(&mut self.encoder, |packet| {
                if let Some(data) = packet.data()
                    && !data.is_empty()
                {
                    packets.push(LiveEncodedPacket {
                        codec,
                        keyframe: packet.is_key(),
                        pts_us: (packet.pts().or(last_pts).unwrap_or(0).max(0) as u64)
                            .saturating_mul(MICROSECONDS_PER_SECOND)
                            / fps,
                        width: output_dims.0,
                        height: output_dims.1,
                        data: data.to_vec(),
                        alpha_zlib: pending_masks.take(packet.pts())?,
                    });
                }
                Ok(())
            })?;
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
    }

    fn open_best_encoder(
        width: u32,
        height: u32,
        fps: i32,
        allow_hardware: bool,
    ) -> Result<OpenEncoder, String> {
        let mut errors = Vec::new();
        let pixel_rate = u64::from(width) * u64::from(height) * fps as u64;
        let full_hd_rate = u64::from(STREAM_MAX_LONG_EDGE)
            * u64::from(STREAM_MAX_SHORT_EDGE)
            * DEFAULT_STREAM_FPS as u64;
        let bitrate =
            (FULL_HD_BITRATE_BPS * pixel_rate / full_hd_rate).max(MIN_BITRATE_BPS) as usize;
        let rate = ffmpeg::Rational(fps, 1);
        let gop = (fps as u32)
            .saturating_mul(KEYFRAME_INTERVAL_SECONDS)
            .max(1);

        for candidate in ENCODER_CANDIDATES {
            let hardware = !candidate.name.starts_with("lib");
            if hardware && !allow_hardware {
                continue;
            }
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
            encoder.set_width(width);
            encoder.set_height(height);
            encoder.set_format(candidate.pixel);
            encoder.set_time_base(rate.invert());
            encoder.set_frame_rate(Some(rate));
            encoder.set_bit_rate(bitrate);
            encoder.set_max_bit_rate(bitrate);
            encoder.set_max_b_frames(0);
            encoder.set_gop(gop);

            let mut options = ffmpeg::Dictionary::new();
            options.set("minrate", &bitrate.to_string());
            options.set("bufsize", &(bitrate / 4).to_string());
            for &(key, value) in candidate.options {
                options.set(key, value);
            }
            match encoder.open_as_with(codec, options) {
                Ok(encoder) => {
                    tracing::info!(
                        encoder = candidate.name,
                        codec = ?candidate.codec,
                        width,
                        height,
                        fps,
                        bitrate,
                        "Opened live preview stream encoder"
                    );
                    return Ok(OpenEncoder {
                        codec: candidate.codec,
                        hardware,
                        encoder,
                        pixel: candidate.pixel,
                    });
                }
                Err(error) => errors.push(format!("{}: {error}", candidate.name)),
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
        alpha_scratch: Vec<u8>,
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
                scaler: FrameScaler::new(c"fast_bilinear")?,
                decoded: frame::Video::empty(),
                rgba: frame::Video::empty(),
                alpha_scratch: Vec::new(),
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
            let mut mask = Vec::new();
            let mut received = false;
            loop {
                match self.decoder.receive_frame(&mut self.decoded) {
                    Ok(()) => {
                        mask = self.pending_masks.take(self.decoded.pts())?;
                        received = true;
                    }
                    Err(ffmpeg::Error::Eof) => break,
                    Err(error) if is_eagain(&error) => break,
                    Err(error) => return Err(error.to_string()),
                }
            }
            if !received {
                return Ok(None);
            }
            let (w, h) = (self.decoded.width(), self.decoded.height());
            if w == 0 || h == 0 {
                return Ok(None);
            }
            if !mask.is_empty() && (w, h) != self.output_dims {
                return Err("Live alpha dimensions do not match decoded video".into());
            }
            if (self.rgba.width(), self.rgba.height()) != (w, h) {
                self.rgba = frame::Video::new(Pixel::RGBA, w, h);
            }
            self.scaler.run(&self.decoded, &mut self.rgba)?;
            let mut out = copy_strided_to_packed(
                self.rgba.data(0),
                self.rgba.stride(0),
                w as usize * 4,
                h as usize,
            );
            alpha::apply(&mask, w, h, &mut out, &mut self.alpha_scratch)?;
            Ok(Some((w, h, out)))
        }
    }
}

#[cfg(all(
    feature = "stream",
    any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    )
))]
pub use codec_impl::{LiveVideoDecoder, LiveVideoEncoder};
