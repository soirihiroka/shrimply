use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use libc::EAGAIN;
use panko_core::Fraction;
use shrimply_project_document::project::{fraction_denominator, fraction_numerator};
use std::path::Path;

#[derive(Clone)]
pub enum HevcBackend {
    X265,
}

#[derive(Clone, Copy)]
pub enum RgbaAlpha {
    Straight,
}

struct EncodedStream {
    encoder: ffmpeg::codec::encoder::video::Encoder,
    index: usize,
    time_base: ffmpeg::Rational,
    label: &'static str,
}

impl EncodedStream {
    fn open(
        output: &mut ffmpeg::format::context::Output,
        width: u32,
        height: u32,
        time_base: ffmpeg::Rational,
        frame_rate: ffmpeg::Rational,
        global_header: bool,
        qp: u32,
        alpha: bool,
        label: &'static str,
    ) -> Result<Self, String> {
        let codec = ffmpeg::codec::encoder::find_by_name("libx265")
            .ok_or("FFmpeg encoder libx265 was not found")?;
        let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
            .encoder()
            .video()
            .map_err(|e| format!("could not configure libx265: {e}"))?;
        encoder.set_width(width);
        encoder.set_height(height);
        encoder.set_time_base(time_base);
        encoder.set_frame_rate(Some(frame_rate));
        encoder.set_gop(2);
        encoder.set_max_b_frames(0);
        encoder.set_format(Pixel::YUV420P);
        if alpha {
            encoder.set_color_range(ffmpeg::color::Range::JPEG);
        }
        if global_header {
            unsafe {
                (*encoder.as_mut_ptr()).flags |= ffmpeg::sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            }
        }
        let mut options = ffmpeg::Dictionary::new();
        let qp_str = qp.to_string();
        options.set("forced-idr", "1");
        options.set("qp", &qp_str);
        options.set("preset", "fast");
        options.set("tune", "zerolatency");
        if qp == 0 {
            options.set("x265-params", "lossless=1");
        }
        let encoder = encoder
            .open_as_with(codec, options)
            .map_err(|e| format!("could not open libx265: {e}"))?;
        let index = {
            let mut stream = output
                .add_stream_with(encoder.as_ref())
                .map_err(|e| format!("could not add visual cache {label} stream: {e}"))?;
            stream.set_time_base(time_base);
            stream.index()
        };
        Ok(Self {
            encoder,
            index,
            time_base,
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
    rgba_buf: ffmpeg::frame::Video,
    color_buf: ffmpeg::frame::Video,
    alpha_buf: ffmpeg::frame::Video,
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
        _backend: HevcBackend,
    ) -> Result<Self, String> {
        ffmpeg::init().map_err(|e| format!("could not initialize FFmpeg: {e}"))?;
        let time_base = ffmpeg::Rational(
            i32::try_from(fraction_denominator(fps))
                .map_err(|_| "cache FPS denominator is too large")?,
            i32::try_from(fraction_numerator(fps))
                .map_err(|_| "cache FPS numerator is too large")?,
        );
        let frame_rate = ffmpeg::Rational(time_base.1, time_base.0);
        let mut output = ffmpeg::format::output(path)
            .map_err(|e| format!("could not create visual cache media: {e}"))?;
        let global_header = output
            .format()
            .flags()
            .contains(ffmpeg::format::Flags::GLOBAL_HEADER);
        let mut color = EncodedStream::open(
            &mut output,
            width,
            height,
            time_base,
            frame_rate,
            global_header,
            color_qp,
            false,
            "color",
        )?;
        let mut alpha = EncodedStream::open(
            &mut output,
            width,
            height,
            time_base,
            frame_rate,
            global_header,
            0,
            true,
            "alpha",
        )?;
        output
            .write_header()
            .map_err(|e| format!("could not write visual cache header: {e}"))?;
        color.sync_time_base(&output);
        alpha.sync_time_base(&output);
        let scaler = ffmpeg::software::scaling::context::Context::get(
            Pixel::RGBA,
            width,
            height,
            Pixel::YUV420P,
            width,
            height,
            ffmpeg::software::scaling::flag::Flags::BILINEAR,
        )
        .map_err(|e| format!("could not create visual cache color converter: {e}"))?;
        let rgba_buf = ffmpeg::frame::Video::new(Pixel::RGBA, width, height);
        let color_buf = ffmpeg::frame::Video::new(Pixel::YUV420P, width, height);
        let mut alpha_buf = ffmpeg::frame::Video::new(Pixel::YUV420P, width, height);
        alpha_buf.set_color_range(ffmpeg::color::Range::JPEG);
        for plane in 1..alpha_buf.planes() {
            alpha_buf.data_mut(plane).fill(128);
        }
        Ok(Self {
            output,
            color,
            alpha,
            scaler,
            rgba_buf,
            color_buf,
            alpha_buf,
            width,
            height,
        })
    }

    pub fn write(
        &mut self,
        source: &ffmpeg::frame::Video,
        frame_index: u64,
        _alpha_mode: RgbaAlpha,
    ) -> Result<(), String> {
        if source.format() != Pixel::RGBA
            || source.width() > self.width
            || source.height() > self.height
        {
            return Err("visual cache requires an RGBA frame within the coded dimensions".into());
        }
        let rgba: &ffmpeg::frame::Video =
            if source.width() == self.width && source.height() == self.height {
                source
            } else {
                self.rgba_buf.data_mut(0).fill(0);
                let (src_stride, dst_stride, row_bytes) = (
                    source.stride(0),
                    self.rgba_buf.stride(0),
                    source.width() as usize * 4,
                );
                let src_data = source.data(0);
                let dst_data = self.rgba_buf.data_mut(0);
                for row in 0..source.height() as usize {
                    dst_data[row * dst_stride..][..row_bytes]
                        .copy_from_slice(&src_data[row * src_stride..][..row_bytes]);
                }
                &self.rgba_buf
            };
        self.scaler
            .run(rgba, &mut self.color_buf)
            .map_err(|e| format!("could not convert visual cache color frame: {e}"))?;

        let (rgba_stride, alpha_stride, width, height) = (
            rgba.stride(0),
            self.alpha_buf.stride(0),
            self.width as usize,
            self.height as usize,
        );
        let src_data = rgba.data(0);
        let alpha_data = self.alpha_buf.data_mut(0);
        for row in 0..height {
            let src_row = &src_data[row * rgba_stride..][..width * 4];
            let dst_row = &mut alpha_data[row * alpha_stride..][..width];
            for (dst, pixel) in dst_row.iter_mut().zip(src_row.as_chunks::<4>().0) {
                *dst = pixel[3];
            }
        }
        let pts = i64::try_from(frame_index).map_err(|_| "cache is too long".to_string())?;
        for frame in [&mut self.color_buf, &mut self.alpha_buf] {
            frame.set_pts(Some(pts));
            frame.set_kind(ffmpeg::util::picture::Type::I);
        }
        self.color.write_frame(&mut self.output, &self.color_buf)?;
        self.alpha.write_frame(&mut self.output, &self.alpha_buf)
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.color.finish(&mut self.output)?;
        self.alpha.finish(&mut self.output)?;
        self.output
            .write_trailer()
            .map_err(|e| format!("could not finalize visual cache media: {e}"))
    }
}
