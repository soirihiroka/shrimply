use crate::{
    Buffer, Renderer, Submission,
    device::{checked_rgba_bytes, color_range},
};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use shrimply_visual_frame::VideoFrame;

pub fn decoder_backend(
    _parameters: Option<&ffmpeg::codec::Parameters>,
) -> Result<ika_video::DecoderBackend, String> {
    Ok(ika_video::DecoderBackend::Software)
}

impl Renderer {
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
            Pixel::RGBA => {
                let packed = copy_plane_rows(frame, 0, width as usize * 4, height as usize)?;
                let buffer = self.upload(&packed)?;
                Ok((buffer, Submission::empty(self.device.clone())))
            }
            Pixel::RGBA64LE => {
                let packed = copy_plane_rows(frame, 0, width as usize * 8, height as usize)?;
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
                let bpp = if is_10bit { 2 } else { 1 };
                let y_pitch = (width as usize * bpp).next_multiple_of(4);
                let uv_pitch = (width.div_ceil(2) as usize * 2 * bpp).next_multiple_of(4);
                let uv_h = height.div_ceil(2) as usize;
                let y_bytes = copy_plane_rows_padded(
                    frame,
                    0,
                    width as usize * bpp,
                    height as usize,
                    y_pitch,
                )?;
                let uv_bytes = copy_plane_rows_padded(
                    frame,
                    1,
                    width.div_ceil(2) as usize * 2 * bpp,
                    uv_h,
                    uv_pitch,
                )?;
                let (y_buf, uv_buf, y_p, uv_p) = if is_10bit {
                    let y8_pitch = (width as usize).next_multiple_of(4);
                    let uv8_pitch = (width.div_ceil(2) as usize * 2).next_multiple_of(4);
                    let y_out_len = y8_pitch * height as usize;
                    let uv_out_len = uv8_pitch * uv_h;
                    let combined_in = {
                        let mut v = Vec::with_capacity(y_bytes.len() + uv_bytes.len());
                        v.extend_from_slice(&y_bytes);
                        v.extend_from_slice(&uv_bytes);
                        self.upload(&v)?
                    };
                    let y_out = self.allocate(y_out_len)?;
                    let uv_out = self.allocate(uv_out_len)?;
                    // Convert luma then chroma via p010_to_nv12
                    let mut a_y = self.arguments("p010_to_nv12")?;
                    a_y.set_buffer("input", &combined_in)?
                        .set_buffer("output", &y_out)?
                        .set_val("count", y_out_len as u32)?
                        .set_val("y_count", y_out_len as u32)?
                        .set_val("uv_offset", y_bytes.len() as u32)?;
                    let mut a_uv = self.arguments("p010_to_nv12")?;
                    a_uv.set_buffer("input", &combined_in)?
                        .set_buffer("output", &uv_out)?
                        .set_val("count", uv_out_len as u32)?
                        .set_val("y_count", 0u32)?
                        .set_val("uv_offset", y_bytes.len() as u32)?;
                    self.dispatch_batch_extents([
                        (&a_y, [y_out_len.div_ceil(4), 1, 1]),
                        (&a_uv, [uv_out_len.div_ceil(4), 1, 1]),
                    ])?;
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
                let color = color_range(frame);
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
                let submission = self.dispatch(args, [count, 1, 1])?;
                Ok((output, submission))
            }
            other => {
                // Fallback software conversion via FFmpeg swscale to RGBA
                let mut scaler = ffmpeg::software::scaling::Context::get(
                    other,
                    width,
                    height,
                    Pixel::RGBA,
                    width,
                    height,
                    ffmpeg::software::scaling::Flags::BILINEAR,
                )
                .map_err(|e| format!("Create video converter from {other:?}: {e}"))?;
                let mut converted = ffmpeg::frame::Video::empty();
                scaler
                    .run(frame, &mut converted)
                    .map_err(|e| format!("Convert video frame from {other:?}: {e}"))?;
                let packed = copy_plane_rows(&converted, 0, width as usize * 4, height as usize)?;
                let buffer = self.upload(&packed)?;
                Ok((buffer, Submission::empty(self.device.clone())))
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
        let sw_format = unsafe {
            let raw = &*destination.as_ptr();
            if !raw.hw_frames_ctx.is_null() {
                Pixel::from(
                    (*((*raw.hw_frames_ctx).data.cast::<sys::AVHWFramesContext>())).sw_format,
                )
            } else {
                destination.format()
            }
        };
        let is_10bit = matches!(sw_format, Pixel::P010LE | Pixel::P010BE);
        let bpp = if is_10bit { 2 } else { 1 };
        let y_pitch = (width as usize * bpp).next_multiple_of(4) as u32;
        let uv_pitch = (width.div_ceil(2) as usize * 2 * bpp).next_multiple_of(4) as u32;
        let ch = height.div_ceil(2);
        let y_buf = self.allocate(y_pitch as usize * height as usize)?;
        let uv_buf = self.allocate(uv_pitch as usize * ch as usize)?;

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
            .set_val("y_pitch", y_pitch)?
            .set_val("has_rgba", 1u32)?;
        let mut a_uv = self.arguments(chroma_kernel)?;
        a_uv.set_buffer("rgba", rgba)?
            .set_val("width", width)?
            .set_val("height", height)?
            .set_buffer("uv_plane", &uv_buf)?
            .set_val("uv_pitch", uv_pitch)?
            .set_val("has_rgba", 1u32)?;
        self.dispatch_batch_extents([
            (&a_y, [(y_pitch >> 2) as usize * height as usize, 1, 1]),
            (&a_uv, [(uv_pitch >> 2) as usize * ch as usize, 1, 1]),
        ])?
        .wait()?;

        let mut y_bytes = y_buf.readback()?;
        let mut uv_bytes = uv_buf.readback()?;

        let is_hw = unsafe { !(*destination.as_ptr()).hw_frames_ctx.is_null() };
        if is_hw {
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
            write_plane_rows(destination, 0, &y_bytes, y_pitch as usize, height as usize);
            write_plane_rows(destination, 1, &uv_bytes, uv_pitch as usize, ch as usize);
        }
        Ok(())
    }
}

fn copy_plane_rows(
    frame: &ffmpeg::frame::Video,
    plane: usize,
    row_bytes: usize,
    rows: usize,
) -> Result<Vec<u8>, String> {
    copy_plane_rows_padded(frame, plane, row_bytes, rows, row_bytes)
}

fn copy_plane_rows_padded(
    frame: &ffmpeg::frame::Video,
    plane: usize,
    row_bytes: usize,
    rows: usize,
    dst_pitch: usize,
) -> Result<Vec<u8>, String> {
    let stride = frame.stride(plane);
    let data = frame.data(plane);
    if stride < row_bytes || data.len() < stride.saturating_mul(rows.saturating_sub(1)) + row_bytes
    {
        return Err("Decoded video plane is smaller than its frame dimensions".into());
    }
    let mut out = vec![0u8; dst_pitch * rows];
    for y in 0..rows {
        out[y * dst_pitch..y * dst_pitch + row_bytes]
            .copy_from_slice(&data[y * stride..y * stride + row_bytes]);
    }
    Ok(out)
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
