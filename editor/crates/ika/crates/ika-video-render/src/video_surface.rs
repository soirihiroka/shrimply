use crate::{Buffer, Renderer, Submission, device::checked_rgba_bytes};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use ika_compositing::wgpu_util;
use shrimply_visual_frame::{VideoFrame, math::video_color};
use std::borrow::Cow;

pub fn decoder_backend(
    _parameters: Option<&ffmpeg::codec::Parameters>,
) -> Result<ika_video::DecoderBackend, String> {
    Ok(ika_video::DecoderBackend::Software)
}

fn yuv_layout(width: u32, height: u32, is_10bit: bool) -> (usize, usize, usize, usize) {
    let bpp = if is_10bit { 2 } else { 1 };
    let y_pitch = (width as usize * bpp).next_multiple_of(4);
    let uv_pitch = (width.div_ceil(2) as usize * 2 * bpp).next_multiple_of(4);
    let uv_h = height.div_ceil(2) as usize;
    (bpp, y_pitch, uv_pitch, uv_h)
}

impl Renderer {
    fn upload_rgba_plane(
        &self,
        frame: &ffmpeg::frame::Video,
        width: u32,
        height: u32,
    ) -> Result<(Buffer, Submission), String> {
        let packed = plane_bytes(
            frame,
            0,
            width as usize * 4,
            height as usize,
            width as usize * 4,
        )?;
        Ok((
            self.upload(&packed)?,
            Submission::empty(self.device.clone()),
        ))
    }

    pub(crate) fn import_video(
        &mut self,
        source: &VideoFrame,
    ) -> Result<(Buffer, Submission), String> {
        let downloaded = source.download()?;
        let frame = downloaded.as_ref().unwrap_or_else(|| source.native());
        let width = frame.width();
        let height = frame.height();
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("Video dimensions overflow")?;
        let rgba_bytes = checked_rgba_bytes(width, height, "Video frame")?;

        match frame.format() {
            Pixel::RGBA => self.upload_rgba_plane(frame, width, height),
            Pixel::RGBA64LE => {
                let row = width as usize * 8;
                let packed = plane_bytes(frame, 0, row, height as usize, row)?;
                let input = self.upload(&packed)?;
                let output = self.allocate(rgba_bytes)?;
                let mut args = self.arguments("rgba16_to_rgba8")?;
                args.set_buffer("input", &input)?
                    .set_buffer("output", &output)?
                    .set_val("width", width)?
                    .set_val("height", height)?;
                let submission = self.dispatch(args, [width as usize, height as usize, 1])?;
                Ok((output, submission))
            }
            Pixel::NV12 | Pixel::P010LE => {
                let is_10bit = frame.format() == Pixel::P010LE;
                let (bpp, y_pitch, uv_pitch, uv_h) = yuv_layout(width, height, is_10bit);
                let y_bytes =
                    plane_bytes(frame, 0, width as usize * bpp, height as usize, y_pitch)?;
                let uv_bytes = plane_bytes(
                    frame,
                    1,
                    width.div_ceil(2) as usize * 2 * bpp,
                    uv_h,
                    uv_pitch,
                )?;
                let mut stages = Vec::with_capacity(if is_10bit { 3 } else { 1 });
                let (y_buf, uv_buf, y_p, uv_p) = if is_10bit {
                    let (_, y8_pitch, uv8_pitch, _) = yuv_layout(width, height, false);
                    let y_out_len = y8_pitch * height as usize;
                    let uv_out_len = uv8_pitch * uv_h;
                    let mut combined = Vec::with_capacity(y_bytes.len() + uv_bytes.len());
                    combined.extend_from_slice(&y_bytes);
                    combined.extend_from_slice(&uv_bytes);
                    let combined_in = self.upload(&combined)?;
                    let y_out = self.allocate(y_out_len)?;
                    let uv_out = self.allocate(uv_out_len)?;
                    for (out, out_len, y_count) in [
                        (&y_out, y_out_len, y_out_len as u32),
                        (&uv_out, uv_out_len, 0u32),
                    ] {
                        let mut args = self.arguments("p010_to_nv12")?;
                        args.set_buffer("input", &combined_in)?
                            .set_buffer("output", out)?
                            .set_val("count", out_len as u32)?
                            .set_val("y_count", y_count)?
                            .set_val("uv_offset", y_bytes.len() as u32)?;
                        stages.push((args, [out_len.div_ceil(4), 1, 1]));
                    }
                    (y_out, uv_out, y8_pitch as u32, uv8_pitch as u32)
                } else {
                    (
                        self.upload(&y_bytes)?,
                        self.upload(&uv_bytes)?,
                        y_pitch as u32,
                        uv_pitch as u32,
                    )
                };
                let output = self.allocate(rgba_bytes)?;
                let color = video_color(frame)?;
                let mut args = self.arguments("nv12_to_rgba")?;
                args.set_buffer("y_plane", &y_buf)?
                    .set_buffer("uv_plane", &uv_buf)?
                    .set_val("y_pitch", y_p)?
                    .set_val("uv_pitch", uv_p)?
                    .set_val("width", width)?
                    .set_val("height", height)?
                    .set_buffer("output", &output)?
                    .set_val("coefficients", color.coefficients)?
                    .set_val("full_range", u8::from(color.full_range))?
                    .set_val("chroma_offset", color.chroma_offset)?;
                stages.push((args, [count, 1, 1]));
                let submission =
                    self.dispatch_batch_extents(stages.iter().map(|(a, e)| (a, *e)))?;
                Ok((output, submission))
            }
            other => {
                let reuse = self
                    .sw_scaler
                    .as_ref()
                    .is_some_and(|(fmt, w, h, _)| *fmt == other && *w == width && *h == height);
                if !reuse {
                    let scaler = ffmpeg::software::scaling::Context::get(
                        other,
                        width,
                        height,
                        Pixel::RGBA,
                        width,
                        height,
                        ffmpeg::software::scaling::Flags::BILINEAR,
                    )
                    .map_err(|e| format!("Create video converter from {other:?}: {e}"))?;
                    self.sw_scaler = Some((other, width, height, scaler));
                }
                let mut converted = ffmpeg::frame::Video::empty();
                self.sw_scaler
                    .as_mut()
                    .unwrap()
                    .3
                    .run(frame, &mut converted)
                    .map_err(|e| format!("Convert video frame from {other:?}: {e}"))?;
                self.upload_rgba_plane(&converted, width, height)
            }
        }
    }

    /// Convert RGBA on GPU to NV12 or P010 and write into the encoder surface.
    pub fn write_video(
        &mut self,
        rgba: &Buffer,
        destination: &mut ffmpeg::frame::Video,
    ) -> Result<(), String> {
        let width = destination.width();
        let height = destination.height();
        if checked_rgba_bytes(width, height, "Encoder RGBA")? != rgba.len() {
            return Err("RGBA buffer does not match encoder dimensions".into());
        }
        let is_hw = unsafe { !(*destination.as_ptr()).hw_frames_ctx.is_null() };
        let sw_format = if is_hw {
            unsafe {
                let ctx = (*destination.as_ptr()).hw_frames_ctx;
                Pixel::from((*((*ctx).data.cast::<sys::AVHWFramesContext>())).sw_format)
            }
        } else {
            destination.format()
        };
        let is_10bit = matches!(sw_format, Pixel::P010LE | Pixel::P010BE);
        let (_, y_pitch, uv_pitch, ch) = yuv_layout(width, height, is_10bit);
        let y_len = y_pitch * height as usize;
        let uv_len = uv_pitch * ch;
        let y_buf = self.allocate(y_len)?;
        let uv_buf = self.allocate(uv_len)?;

        let (luma_kernel, chroma_kernel) = if is_10bit {
            ("rgba_to_p010_luma", "rgba_to_p010_chroma")
        } else {
            ("rgba_to_nv12_luma", "rgba_to_nv12_chroma")
        };
        let mut a_y = self.arguments(luma_kernel)?;
        a_y.set_buffer("rgba", rgba)?
            .set_val("width", width)?
            .set_val("height", height)?
            .set_buffer("y_plane", &y_buf)?
            .set_val("y_pitch", y_pitch as u32)?
            .set_val("has_rgba", 1u32)?;
        let mut a_uv = self.arguments(chroma_kernel)?;
        a_uv.set_buffer("rgba", rgba)?
            .set_val("width", width)?
            .set_val("height", height)?
            .set_buffer("uv_plane", &uv_buf)?
            .set_val("uv_pitch", uv_pitch as u32)?
            .set_val("has_rgba", 1u32)?;

        let y_copy = (y_len as u64).next_multiple_of(4);
        let uv_copy = (uv_len as u64).next_multiple_of(4);
        let total = y_copy + uv_copy;
        let needs_alloc = self
            .export_staging
            .as_ref()
            .is_none_or(|(_, cap)| *cap < total);
        if needs_alloc {
            let staging = wgpu_util::buffer(
                &self.device.device,
                "Ika export readback",
                total,
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            );
            self.export_staging = Some((staging, total));
        }
        let staging = self.export_staging.as_ref().unwrap().0.clone();
        let _ = self.flush_frame_encoder();
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika video export"),
                });
        self.encode_batch_extents(
            &mut encoder,
            [
                (&a_y, [(y_pitch >> 2) * height as usize, 1, 1]),
                (&a_uv, [(uv_pitch >> 2) * ch, 1, 1]),
            ],
        );
        encoder.copy_buffer_to_buffer(y_buf.raw(), 0, &staging, 0, y_copy);
        encoder.copy_buffer_to_buffer(uv_buf.raw(), 0, &staging, y_copy, uv_copy);
        let submission = self.device.queue.submit(Some(encoder.finish()));
        self.reset_uniform_cursor();
        if let Err(error) = wgpu_util::map_buffer_sync(&self.device.device, &staging, submission) {
            self.export_staging = None;
            return Err(error);
        }
        let result = (|| -> Result<(), String> {
            let mapped = staging
                .slice(..total)
                .get_mapped_range()
                .map_err(|error| format!("GPU export readback range failed: {error}"))?;
            let y_slice = &mapped[..y_len];
            let uv_slice = &mapped[y_copy as usize..y_copy as usize + uv_len];
            if is_hw {
                // Reuse one persistent scratch buffer instead of 2x per-frame mmap+memcpy.
                let needed = y_len + uv_len;
                self.export_hw_scratch.clear();
                self.export_hw_scratch.reserve(needed);
                self.export_hw_scratch.extend_from_slice(y_slice);
                self.export_hw_scratch.extend_from_slice(uv_slice);
                let (y_bytes, uv_bytes) = self.export_hw_scratch.split_at_mut(y_len);
                let mut packed = ffmpeg::frame::Video::empty();
                unsafe {
                    let raw = packed.as_mut_ptr();
                    (*raw).format = sys::AVPixelFormat::from(sw_format) as i32;
                    (*raw).width = width as i32;
                    (*raw).height = height as i32;
                    (*raw).data[0] = y_bytes.as_mut_ptr();
                    (*raw).linesize[0] = y_pitch as i32;
                    (*raw).data[1] = uv_bytes.as_mut_ptr();
                    (*raw).linesize[1] = uv_pitch as i32;
                    let status = sys::av_hwframe_transfer_data(destination.as_mut_ptr(), raw, 0);
                    (*raw).data[0] = std::ptr::null_mut();
                    (*raw).data[1] = std::ptr::null_mut();
                    if status < 0 {
                        return Err(format!(
                            "Upload hardware encoder frame: {}",
                            ffmpeg::Error::from(status)
                        ));
                    }
                }
            } else {
                write_plane_rows(destination, 0, y_slice, y_pitch, height as usize);
                write_plane_rows(destination, 1, uv_slice, uv_pitch, ch);
            }
            Ok(())
        })();
        staging.unmap();
        result
    }
}

fn plane_bytes<'a>(
    frame: &'a ffmpeg::frame::Video,
    plane: usize,
    row_bytes: usize,
    rows: usize,
    dst_pitch: usize,
) -> Result<Cow<'a, [u8]>, String> {
    let stride = frame.stride(plane);
    let data = frame.data(plane);
    if stride < row_bytes || data.len() < stride.saturating_mul(rows.saturating_sub(1)) + row_bytes
    {
        return Err("Decoded video plane is smaller than its frame dimensions".into());
    }
    if stride == dst_pitch && data.len() >= dst_pitch * rows {
        return Ok(Cow::Borrowed(&data[..dst_pitch * rows]));
    }
    let mut out = vec![0u8; dst_pitch * rows];
    for y in 0..rows {
        out[y * dst_pitch..y * dst_pitch + row_bytes]
            .copy_from_slice(&data[y * stride..y * stride + row_bytes]);
    }
    Ok(Cow::Owned(out))
}

fn write_plane_rows(
    frame: &mut ffmpeg::frame::Video,
    plane: usize,
    src: &[u8],
    src_pitch: usize,
    rows: usize,
) {
    let dst_stride = frame.stride(plane);
    let copy_len = src_pitch.min(dst_stride);
    let dst = frame.data_mut(plane);
    for y in 0..rows {
        dst[y * dst_stride..y * dst_stride + copy_len]
            .copy_from_slice(&src[y * src_pitch..y * src_pitch + copy_len]);
    }
}
