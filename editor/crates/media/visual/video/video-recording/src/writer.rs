use crate::{
    FinishedVideoRecording, elapsed_time,
    live_preview::{BYTES_PER_PIXEL, copy_rows_into_plane, frame_layout},
    new_recording_path, positive_fps_parts, remove_incomplete_recording,
    scaler::{FrameScaler, configure_video_encoder, dictionary, drain_packets, ensure_frame},
};
use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use panko_core::{Fraction, Time};
use std::{fs, path::PathBuf, time::Instant};

const NVENC_KEYFRAME_INTERVAL_SECONDS: u32 = 1;
const NVENC_ALPHA_BITRATE_RATIO: i64 = 3;
const NVENC_OPTIONS: &[(&str, &str)] = &[
    ("preset", "p3"),
    ("tune", "ll"),
    ("profile", "main"),
    ("rc", "constqp"),
    ("qp", "20"),
    ("bf", "0"),
    ("spatial-aq", "1"),
    ("temporal-aq", "0"),
    ("zerolatency", "1"),
    ("delay", "0"),
];

fn open_hevc_encoder(
    [width, height]: [u32; 2],
    frame_rate: ffmpeg::Rational,
    pixel: Pixel,
) -> Result<ffmpeg::codec::encoder::video::Encoder, ffmpeg::Error> {
    let codec =
        ffmpeg::codec::encoder::find_by_name("hevc_nvenc").ok_or(ffmpeg::Error::EncoderNotFound)?;
    let gop = ((u128::from(NVENC_KEYFRAME_INTERVAL_SECONDS) * frame_rate.0 as u128)
        / frame_rate.1 as u128)
        .max(1)
        .min(u128::from(u32::MAX)) as u32;
    let mut encoder = configure_video_encoder(codec, (width, height), pixel, frame_rate, gop)?;
    // Match libswscale's default RGB/gray to limited-range YUV conversion at every resolution.
    encoder.set_colorspace(ffmpeg::color::Space::SMPTE170M);
    encoder.set_color_range(ffmpeg::color::Range::MPEG);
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
    encoder.open_as_with(codec, dictionary(NVENC_OPTIONS.iter().copied()))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CaptureFormat {
    pub pixel: Pixel,
    pub width: u32,
    pub height: u32,
    /// Whether alpha is available from the fourth byte or should be filled as opaque.
    pub alpha: Option<bool>,
}

struct Track {
    encoder: ffmpeg::codec::encoder::video::Encoder,
    index: usize,
    scaler: FrameScaler,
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
            stream.set_metadata(dictionary([("title", title)]));
        }
        let mut source = ffmpeg::frame::Video::new(input.pixel, input.width, input.height);
        if input.pixel == Pixel::GRAY8 && input.alpha != Some(true) {
            source.data_mut(0).fill(u8::MAX);
        }
        Ok(Self {
            index: stream.index(),
            encoder,
            scaler: FrameScaler::new(c"bilinear")?,
            input: source,
            frame: ffmpeg::frame::Video::new(pixel, size[0], size[1]),
        })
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
        let encoder_tb = self.encoder.time_base();
        let index = self.index;
        drain_packets(&mut self.encoder, |packet| {
            packet.set_stream(index);
            packet.rescale_ts(encoder_tb, time_base);
            packet.write_interleaved(output).map_err(|e| e.to_string())
        })
    }
}

pub(super) struct VideoWriter {
    output: Option<ffmpeg::format::context::Output>,
    color: Track,
    alpha: Option<Track>,
    input: CaptureFormat,
    width: u32,
    height: u32,
    fps: Fraction,
    first_timestamp: Option<(i64, u64)>,
    started: Option<Instant>,
    last_pts: Option<i64>,
    final_path: PathBuf,
    temporary_path: Option<PathBuf>,
}

impl Drop for VideoWriter {
    fn drop(&mut self) {
        self.output.take();
        if let Some(path) = self.temporary_path.take() {
            remove_incomplete_recording(&path);
        }
    }
}

impl VideoWriter {
    pub fn start_with_frame(
        input: CaptureFormat,
        fps: Fraction,
        bytes: &[u8],
        stride: i32,
    ) -> Result<Self, String> {
        let size = [input.width & !1, input.height & !1];
        if size.contains(&0) {
            return Err("Screen capture frame is too small".into());
        }
        let (num, den) = positive_fps_parts(fps);
        let fps = panko_core::fraction_new(num, den);
        let rate = match (i32::try_from(num), i32::try_from(den)) {
            (Ok(n), Ok(d)) => ffmpeg::Rational(n, d),
            _ => return Err("Recording frame rate is outside FFmpeg's supported range".into()),
        };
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
        let final_path = new_recording_path(container)?;
        let temporary_path = final_path.with_extension(format!("{container}.part"));
        let built = (|| {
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
            Ok::<_, String>((output, color, alpha))
        })();
        let (output, color, alpha) = match built {
            Ok(parts) => parts,
            Err(error) => {
                remove_incomplete_recording(&temporary_path);
                return Err(error);
            }
        };
        let mut writer = Self {
            output: Some(output),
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
            temporary_path: Some(temporary_path),
        };
        writer.write_frame(bytes, stride, None)?;
        Ok(writer)
    }

    fn tracks_mut(
        &mut self,
        mut work: impl FnMut(&mut Track, &mut ffmpeg::format::context::Output) -> Result<(), String>,
    ) -> Result<(), String> {
        let output = self.output.as_mut().expect("writer output");
        for track in std::iter::once(&mut self.color).chain(self.alpha.iter_mut()) {
            work(track, output)?;
        }
        Ok(())
    }

    pub fn configure_input(&mut self, input: CaptureFormat) {
        if self.input == input {
            return;
        }
        ensure_frame(
            &mut self.color.input,
            input.pixel,
            input.width,
            input.height,
        );
        if let Some(track) = &mut self.alpha {
            ensure_frame(&mut track.input, Pixel::GRAY8, input.width, input.height);
            if input.alpha != Some(true) {
                track.input.data_mut(0).fill(u8::MAX);
            }
        }
        self.input = input;
    }

    pub fn write_frame(
        &mut self,
        bytes: &[u8],
        stride: i32,
        timestamp: Option<i64>,
    ) -> Result<(), String> {
        let layout = frame_layout(self.input.width, self.input.height, stride, bytes.len())
            .ok_or("Screen capture returned an incomplete frame")?;
        let wall_ns =
            elapsed_time(*self.started.get_or_insert_with(Instant::now)).as_nonnegative_nanos();
        let elapsed = match timestamp {
            Some(timestamp) => {
                let (first, offset) = *self.first_timestamp.get_or_insert((timestamp, wall_ns));
                offset.saturating_add(timestamp.saturating_sub(first).max(0) as u64)
            }
            None => wall_ns,
        };
        let pts = panko_core::frame_index(Time::from_nanos(elapsed), self.fps)
            .ok_or("Invalid recording frame rate")?;
        if self.last_pts.is_some_and(|last| pts <= last) {
            return Ok(());
        }
        let color_stride = self.color.input.stride(0);
        copy_rows_into_plane(layout, bytes, self.color.input.data_mut(0), color_stride);
        if self.input.alpha == Some(true)
            && let Some(track) = &mut self.alpha
        {
            let alpha_stride = track.input.stride(0);
            for (dst, src) in track
                .input
                .data_mut(0)
                .chunks_mut(alpha_stride)
                .zip(layout.rows(bytes))
            {
                for (alpha, pixel) in dst.iter_mut().zip(src.as_chunks::<BYTES_PER_PIXEL>().0) {
                    *alpha = pixel[3];
                }
            }
        }
        self.tracks_mut(|track, output| {
            track.scaler.run(&track.input, &mut track.frame)?;
            track.submit(pts, output)
        })?;
        self.last_pts = Some(pts);
        Ok(())
    }

    pub fn finish(mut self) -> Result<FinishedVideoRecording, String> {
        let last = self
            .last_pts
            .ok_or("Screen recording captured no video frames")?;
        // A damage-driven capture can stop producing frames while the screen is static.
        // Both timelines start at the first delivered sample.
        let elapsed = elapsed_time(self.started.expect("encoded frame has a start time"));
        let end = panko_core::frame_index(elapsed, self.fps)
            .ok_or("Invalid recording frame rate")?
            .max(last);
        self.tracks_mut(|track, output| {
            if end > last {
                track.submit(end, output)?;
            }
            track.encoder.send_eof().map_err(|e| e.to_string())?;
            track.drain(output)
        })?;
        let mut output = self.output.take().expect("writer output");
        output.write_trailer().map_err(|e| e.to_string())?;
        drop(output);
        let temp = self.temporary_path.as_ref().expect("temporary path");
        fs::rename(temp, &self.final_path).map_err(|e| e.to_string())?;
        self.temporary_path = None;
        let (num, den) = positive_fps_parts(self.fps);
        let duration = Time::from_fraction(end.saturating_add(1).saturating_mul(den), num);
        Ok(FinishedVideoRecording::new(
            std::mem::take(&mut self.final_path),
            duration,
            self.width,
            self.height,
            self.alpha.as_ref().map(|track| track.index as u32),
        ))
    }
}
