use crate::{FinishedVideoRecording, remove_incomplete_recording};
use ffmpeg::{format::Pixel, software::scaling};
use ffmpeg_next as ffmpeg;
use panko_core::{Fraction, Time};

use std::{fs, path::PathBuf, time::Instant};
use uuid::Uuid;

const DEFAULT_FPS_NUMERATOR: u64 = 30;
const DEFAULT_FPS_DENOMINATOR: u64 = 1;
pub(super) const BYTES_PER_PIXEL: usize = 4;
const NVENC_CONSTANT_QP: &str = "20";
const NVENC_B_FRAMES: usize = 0;
const NVENC_KEYFRAME_INTERVAL_SECONDS: u32 = 1;
const NVENC_ALPHA_BITRATE_RATIO: i64 = 3;

fn recording_paths(extension: &str) -> Result<(PathBuf, PathBuf), String> {
    let directory = shrimply_path_core::recording_directory()?;
    let name = Uuid::new_v4().to_string();
    let final_path = directory.join(format!("{name}.{extension}"));
    let temporary_path = directory.join(format!("{name}.{extension}.part"));
    Ok((final_path, temporary_path))
}

fn open_hevc_encoder(
    [width, height]: [u32; 2],
    frame_rate: ffmpeg::Rational,
    pixel: Pixel,
) -> Result<ffmpeg::codec::encoder::video::Encoder, ffmpeg::Error> {
    let codec =
        ffmpeg::codec::encoder::find_by_name("hevc_nvenc").ok_or(ffmpeg::Error::EncoderNotFound)?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .video()?;
    encoder.set_width(width);
    encoder.set_height(height);
    encoder.set_format(pixel);
    // Match libswscale's default RGB/gray to limited-range YUV conversion at every resolution.
    encoder.set_colorspace(ffmpeg::color::Space::SMPTE170M);
    encoder.set_color_range(ffmpeg::color::Range::MPEG);
    encoder.set_time_base(frame_rate.invert());
    encoder.set_frame_rate(Some(frame_rate));
    encoder.set_max_b_frames(NVENC_B_FRAMES);
    encoder.set_gop(
        ((u128::from(NVENC_KEYFRAME_INTERVAL_SECONDS) * frame_rate.0 as u128)
            / frame_rate.1 as u128)
            .max(1)
            .min(u128::from(u32::MAX)) as u32,
    );
    unsafe {
        let context = encoder.as_mut_ptr();
        (*context).flags |= ffmpeg::sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        if pixel == Pixel::BGRA {
            // Setting the private option directly reports an unpatched system encoder.
            let result = ffmpeg::sys::av_opt_set_int(
                (*context).priv_data,
                c"alpha_bitrate_ratio".as_ptr(),
                NVENC_ALPHA_BITRATE_RATIO,
                0,
            );
            if result < 0 {
                return Err(ffmpeg::Error::from(result));
            }
        }
    }
    let mut options = ffmpeg::Dictionary::new();
    options.set("preset", "p3");
    options.set("tune", "ll");
    options.set("profile", "main");
    options.set("rc", "constqp");
    options.set("qp", NVENC_CONSTANT_QP);
    options.set("bf", &NVENC_B_FRAMES.to_string());
    options.set("spatial-aq", "1");
    options.set("temporal-aq", "0");
    options.set("zerolatency", "1");
    options.set("delay", "0");
    encoder.open_as_with(codec, options)
}

pub(super) fn valid_fps(fps: Fraction) -> Fraction {
    if panko_core::fraction_numerator(fps) > 0 && panko_core::fraction_denominator(fps) > 0 {
        fps
    } else {
        Fraction::new_raw(DEFAULT_FPS_NUMERATOR, DEFAULT_FPS_DENOMINATOR)
    }
}

fn fps_parts_i32(fps: Fraction) -> Result<(i32, i32), String> {
    let numerator = panko_core::fraction_numerator(fps);
    let denominator = panko_core::fraction_denominator(fps);
    if numerator <= 0
        || denominator <= 0
        || numerator > i64::from(i32::MAX)
        || denominator > i64::from(i32::MAX)
    {
        return Err("Recording frame rate is outside FFmpeg's supported range".to_string());
    }
    Ok((numerator as i32, denominator as i32))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CaptureFormat {
    pub pixel: Pixel,
    pub width: u32,
    pub height: u32,
    /// Whether alpha is available from the fourth byte or should be filled as opaque.
    pub alpha: Option<bool>,
}

impl CaptureFormat {
    pub fn frame_layout(self, stride: i32, len: usize) -> Option<(usize, usize)> {
        let stride = stride.unsigned_abs() as usize;
        let row_bytes = self.width as usize * BYTES_PER_PIXEL;
        let required = stride
            .saturating_mul(self.height.saturating_sub(1) as usize)
            .saturating_add(row_bytes);
        (stride >= row_bytes && len >= required).then_some((stride, row_bytes))
    }
}

struct Track {
    encoder: ffmpeg::codec::encoder::video::Encoder,
    index: usize,
    scaler: scaling::Context,
    input: ffmpeg::frame::Video,
    frame: ffmpeg::frame::Video,
}

impl Track {
    fn new(
        output: &mut ffmpeg::format::context::Output,
        input: CaptureFormat,
        encoder: ffmpeg::codec::encoder::video::Encoder,
        title: Option<&str>,
    ) -> Result<Self, String> {
        let rate = encoder.frame_rate();
        let size = [encoder.width(), encoder.height()];
        let pixel = encoder.format();
        let mut stream = output
            .add_stream_with(encoder.as_ref())
            .map_err(|e| e.to_string())?;
        stream.set_time_base(encoder.time_base());
        stream.set_rate(rate);
        stream.set_avg_frame_rate(rate);
        if pixel == Pixel::BGRA {
            unsafe {
                (*(*stream.as_mut_ptr()).codecpar).codec_tag = u32::from_le_bytes(*b"hvc1");
            }
        }
        if let Some(title) = title {
            let mut metadata = ffmpeg::Dictionary::new();
            metadata.set("title", title);
            stream.set_metadata(metadata);
        }
        let (scaler, source) = Self::scaler(input, pixel, size)?;
        Ok(Self {
            index: stream.index(),
            encoder,
            scaler,
            input: source,
            frame: ffmpeg::frame::Video::new(pixel, size[0], size[1]),
        })
    }

    fn scaler(
        input: CaptureFormat,
        pixel: Pixel,
        [w, h]: [u32; 2],
    ) -> Result<(scaling::Context, ffmpeg::frame::Video), String> {
        let scaler = scaling::Context::get(
            input.pixel,
            input.width,
            input.height,
            pixel,
            w,
            h,
            scaling::Flags::BILINEAR,
        )
        .map_err(|e| e.to_string())?;
        Ok((
            scaler,
            ffmpeg::frame::Video::new(input.pixel, input.width, input.height),
        ))
    }

    fn submit(
        &mut self,
        pts: i64,
        output: &mut ffmpeg::format::context::Output,
    ) -> Result<(), String> {
        self.frame.set_pts(Some(pts));
        self.encoder
            .send_frame(&self.frame)
            .map_err(|e| e.to_string())?;
        self.drain(output)
    }

    fn drain(&mut self, output: &mut ffmpeg::format::context::Output) -> Result<(), String> {
        // The muxer chooses the final stream time base when it writes the header.
        let time_base = output
            .stream(self.index)
            .ok_or("Missing screen recording stream")?
            .time_base();
        loop {
            let mut packet = ffmpeg::Packet::empty();
            match self.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_stream(self.index);
                    packet.rescale_ts(self.encoder.time_base(), time_base);
                    packet
                        .write_interleaved(output)
                        .map_err(|error| error.to_string())?;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                    return Ok(());
                }
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(error) => return Err(error.to_string()),
            }
        }
    }
}

pub(super) struct VideoWriter {
    output: ffmpeg::format::context::Output,
    color: Track,
    alpha: Option<Track>,
    input: CaptureFormat,
    pub width: u32,
    pub height: u32,
    fps: Fraction,
    first_timestamp: Option<(i64, u64)>,
    started: Option<Instant>,
    last_pts: Option<i64>,
    final_path: PathBuf,
    temporary_path: PathBuf,
}

impl VideoWriter {
    pub fn start_with_frame(
        input: CaptureFormat,
        fps: Fraction,
        bytes: &[u8],
        stride: i32,
    ) -> Result<(Self, PathBuf), String> {
        let size = [input.width & !1, input.height & !1];
        if size.contains(&0) {
            return Err("Screen capture frame is too small".into());
        }
        let fps = valid_fps(fps);
        let (num, den) = fps_parts_i32(fps)?;
        let rate = ffmpeg::Rational(num, den);
        let open = |pixel| open_hevc_encoder(size, rate, pixel);
        let encoder_error = |error| format!("Could not open hevc_nvenc: {error}");
        let (encoder, separate_alpha) = if input.alpha.is_some() {
            match open(Pixel::BGRA) {
                Ok(encoder) => (encoder, false),
                Err(
                    error @ (ffmpeg::Error::OptionNotFound
                    | ffmpeg::Error::Other {
                        errno: ffmpeg::error::ENOSYS,
                    }),
                ) => {
                    tracing::debug!(%error, "Using a separate recording alpha track");
                    (open(Pixel::YUV420P).map_err(encoder_error)?, true)
                }
                Err(error) => return Err(encoder_error(error)),
            }
        } else {
            (open(Pixel::YUV420P).map_err(encoder_error)?, false)
        };
        let container = if encoder.format() == Pixel::BGRA {
            "mov"
        } else {
            "mp4"
        };
        let (final_path, temporary_path) = recording_paths(container)?;
        let result = (|| {
            let mut output =
                ffmpeg::format::output_as(&temporary_path, container).map_err(|e| e.to_string())?;
            let color = Track::new(&mut output, input, encoder, separate_alpha.then_some("RGB"))?;
            let alpha = separate_alpha
                .then(|| {
                    Track::new(
                        &mut output,
                        CaptureFormat {
                            pixel: Pixel::GRAY8,
                            ..input
                        },
                        open(Pixel::YUV420P).map_err(encoder_error)?,
                        Some("Alpha"),
                    )
                })
                .transpose()?;
            output.write_header().map_err(|e| e.to_string())?;
            let mut writer = Self {
                output,
                color,
                alpha,
                input,
                width: size[0],
                height: size[1],
                fps,
                first_timestamp: None,
                started: None,
                last_pts: None,
                final_path,
                temporary_path: temporary_path.clone(),
            };
            writer.write_frame(bytes, stride, None)?;
            Ok(writer)
        })();
        if result.is_err() {
            remove_incomplete_recording(&temporary_path);
        }
        result.map(|writer| (writer, temporary_path))
    }

    pub fn configure_input(&mut self, input: CaptureFormat) -> Result<(), String> {
        if self.input == input {
            return Ok(());
        }
        let size = [self.width, self.height];
        (self.color.scaler, self.color.input) =
            Track::scaler(input, self.color.frame.format(), size)?;
        if let Some(track) = &mut self.alpha {
            let input = CaptureFormat {
                pixel: Pixel::GRAY8,
                ..input
            };
            (track.scaler, track.input) = Track::scaler(input, track.frame.format(), size)?;
        }
        self.input = input;
        Ok(())
    }

    pub fn write_frame(
        &mut self,
        bytes: &[u8],
        stride: i32,
        timestamp: Option<i64>,
    ) -> Result<(), String> {
        let bottom_up = stride < 0;
        let (stride, row_bytes) = self
            .input
            .frame_layout(stride, bytes.len())
            .ok_or("Screen capture returned an incomplete frame")?;
        let width = self.input.width as usize;
        let height = self.input.height as usize;
        let wall_time = self.started.get_or_insert_with(Instant::now).elapsed();
        let elapsed_ns = u64::try_from(wall_time.as_nanos()).unwrap_or(u64::MAX);
        let elapsed = match timestamp {
            Some(timestamp) => {
                let (first, offset) = *self.first_timestamp.get_or_insert((timestamp, elapsed_ns));
                offset.saturating_add(timestamp.saturating_sub(first).max(0) as u64)
            }
            None => elapsed_ns,
        };
        let pts = panko_core::frame_index(Time::from_nanos(elapsed), self.fps)
            .ok_or("Invalid recording frame rate")?;
        if self.last_pts.is_some_and(|last| pts <= last) {
            return Ok(());
        }
        let color_stride = self.color.input.stride(0);
        let color = self.color.input.data_mut(0);
        let mut alpha = self.alpha.as_mut().map(|track| {
            let stride = track.input.stride(0);
            (stride, track.input.data_mut(0))
        });
        for row in 0..height {
            let start = (if bottom_up { height - row - 1 } else { row }) * stride;
            let src = &bytes[start..start + row_bytes];
            color[row * color_stride..row * color_stride + row_bytes].copy_from_slice(src);
            if let Some((stride, plane)) = &mut alpha {
                let offset = row * *stride;
                let dst = &mut plane[offset..offset + width];
                if self.input.alpha == Some(true) {
                    for (alpha, pixel) in dst
                        .iter_mut()
                        .zip(src.as_chunks::<BYTES_PER_PIXEL>().0.iter())
                    {
                        *alpha = pixel[3];
                    }
                } else {
                    dst.fill(u8::MAX);
                }
            }
        }
        for track in std::iter::once(&mut self.color).chain(self.alpha.iter_mut()) {
            track
                .scaler
                .run(&track.input, &mut track.frame)
                .map_err(|e| e.to_string())?;
            track.submit(pts, &mut self.output)?;
        }
        self.last_pts = Some(pts);
        Ok(())
    }

    pub fn finish(mut self) -> Result<FinishedVideoRecording, String> {
        let last = self
            .last_pts
            .ok_or("Screen recording captured no video frames")?;
        // A damage-driven capture can stop producing frames while the screen is static.
        // Both timelines start at the first delivered sample.
        let elapsed = self
            .started
            .expect("encoded frame has a start time")
            .elapsed();
        let end = panko_core::frame_index(
            Time::from_nanos(u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)),
            self.fps,
        )
        .ok_or("Invalid recording frame rate")?
        .max(last);
        for track in std::iter::once(&mut self.color).chain(self.alpha.iter_mut()) {
            if end > last {
                track.submit(end, &mut self.output)?;
            }
            track.encoder.send_eof().map_err(|e| e.to_string())?;
            track.drain(&mut self.output)?;
        }
        self.output.write_trailer().map_err(|e| e.to_string())?;
        drop(self.output);
        fs::rename(&self.temporary_path, &self.final_path).map_err(|e| e.to_string())?;
        let duration = Time::from_fraction(
            end.saturating_add(1)
                .saturating_mul(panko_core::fraction_denominator(self.fps)),
            panko_core::fraction_numerator(self.fps),
        );
        Ok(FinishedVideoRecording::new(
            self.final_path,
            duration,
            self.width,
            self.height,
            self.alpha.map(|track| track.index as u32),
        ))
    }
}
