use crate::{Buffer, Renderer, Submission, SubmissionState, device::checked_rgba_bytes};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use ika_compositing::wgpu_util;
use shrimply_visual_frame::{
    VideoFrame,
    math::{VideoColor, video_color},
};
use std::{borrow::Cow, sync::Arc};

pub(crate) struct Nv12TextureInput<'a> {
    pub(crate) y_view: &'a wgpu::TextureView,
    pub(crate) uv_view: &'a wgpu::TextureView,
    pub(crate) uv_size: [u32; 2],
    pub(crate) crop_origin: [u32; 2],
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) color: VideoColor,
    pub(crate) p010: bool,
}

pub(crate) struct Nv12UploadTextures {
    size: [u32; 2],
    y_texture: wgpu::Texture,
    y_view: wgpu::TextureView,
    uv_texture: wgpu::Texture,
    uv_view: wgpu::TextureView,
}

fn yuv_layout(width: u32, height: u32, is_10bit: bool) -> (usize, usize, usize) {
    let bpp = if is_10bit { 2 } else { 1 };
    let y_pitch = (width as usize * bpp).next_multiple_of(4);
    let uv_pitch = (width.div_ceil(2) as usize * 2 * bpp).next_multiple_of(4);
    let uv_h = height.div_ceil(2) as usize;
    (y_pitch, uv_pitch, uv_h)
}

fn surface_format(frame: &ffmpeg::frame::Video) -> Option<Pixel> {
    let ctx = unsafe { (*frame.as_ptr()).hw_frames_ctx.as_ref()? };
    Some(Pixel::from(unsafe {
        (*ctx.data.cast::<sys::AVHWFramesContext>()).sw_format
    }))
}

impl Renderer {
    #[cfg(any(target_os = "linux", windows))]
    fn try_import_cuda_video(
        &mut self,
        frame: &ffmpeg::frame::Video,
        [width, height]: [u32; 2],
        rgba_bytes: usize,
        (y_pitch, uv_pitch, uv_h): (usize, usize, usize),
        color: &VideoColor,
        p010: bool,
    ) -> Result<Option<(Buffer, Submission)>, String> {
        let y_len = (y_pitch * height as usize) as u64;
        let uv_offset = y_len.next_multiple_of(self.device.min_storage_align);
        let uv_len = (uv_pitch * uv_h) as u64;
        let total = uv_offset
            .checked_add(uv_len)
            .ok_or("CUDA shared video buffer overflow")?;
        let Some(transfer) = self.cuda_input.acquire_input(
            &self.device.device,
            frame,
            [y_pitch, uv_pitch],
            [0, uv_offset],
            total,
        )?
        else {
            return Ok(None);
        };
        let _ = self.flush_frame_encoder();
        let output = self.allocate(rgba_bytes)?;
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika CUDA video -> RGBA"),
                });
        let (y_keep, uv_keep);
        let mut args = self.arguments("video_420_to_rgba")?;
        if transfer.storage_capable {
            y_keep = None;
            uv_keep = None;
            args.set_raw_buffer_slice("y_plane", &transfer.buffer, 0, y_len)?
                .set_raw_buffer_slice("uv_plane", &transfer.buffer, uv_offset, uv_len)?;
        } else {
            let y = self.allocate(y_len as usize)?;
            let uv = self.allocate(uv_len as usize)?;
            encoder.copy_buffer_to_buffer(&transfer.buffer, 0, y.raw(), 0, y_len);
            encoder.copy_buffer_to_buffer(&transfer.buffer, uv_offset, uv.raw(), 0, uv_len);
            args.set_buffer("y_plane", &y)?
                .set_buffer("uv_plane", &uv)?;
            y_keep = Some(y);
            uv_keep = Some(uv);
        }
        args.set_val("y_pitch", y_pitch as u32)?
            .set_val("uv_pitch", uv_pitch as u32)?
            .set_val("width", width)?
            .set_val("height", height)?
            .set_buffer("output", &output)?
            .set_val("p010", u32::from(p010))?
            .set_val("planar", 0u32)?
            .set_val("coefficients", color.coefficients)?
            .set_val("full_range", u32::from(color.full_range))?
            .set_val("chroma_offset", color.chroma_offset)?;
        self.encode_batch_extents(
            &mut encoder,
            [(&args, [width as usize, height as usize, 1])],
        );
        let state = SubmissionState::pending();
        let state_done = state.clone();
        let keepalive = (output.clone(), y_keep, uv_keep);
        let _submit = shrimply_profiling::measure("Video transfer / Vulkan video submit");
        let index = self.cuda_input.commit_input(
            transfer.slot,
            &self.device.queue,
            transfer.acquire,
            encoder.finish(),
            transfer.release,
            move || {
                state_done.mark_done();
                wgpu_util::defer_drop(keepalive);
            },
        )?;
        state.set_index(index);
        self.reset_uniform_cursor();
        shrimply_profiling::increment("Video transfer / CUDA to Vulkan");
        Ok(Some((
            output,
            Submission::from_state(self.device.clone(), state),
        )))
    }

    fn video_planes(
        &mut self,
        source: &VideoFrame,
        (y_pitch, uv_pitch, uv_h): (usize, usize, usize),
        format: Pixel,
    ) -> Result<(Buffer, Buffer), String> {
        let frame = source.native();
        let width = frame.width() as usize;
        let height = frame.height() as usize;
        let downloaded = source.download()?;
        let frame = downloaded.as_ref().unwrap_or(frame);
        if frame.format() != format {
            return Err(format!(
                "Expected {format:?} video planes, received {:?}",
                frame.format()
            ));
        }
        let sample_bytes = if format == Pixel::P010LE { 2 } else { 1 };
        let y_bytes = plane_bytes(frame, 0, width * sample_bytes, height, y_pitch)?;
        if format == Pixel::YUV420P {
            // Store U and V consecutively so the same shader can sample planar
            // and interleaved input without a CPU conversion or a third binding.
            let plane_len = uv_pitch * uv_h;
            let uv = self.allocate(2 * plane_len)?;
            for (offset, index) in [(0, 1), (plane_len, 2)] {
                let bytes = plane_bytes(frame, index, width.div_ceil(2), uv_h, uv_pitch)?;
                self.device
                    .queue
                    .write_buffer(uv.raw(), offset as u64, &bytes);
            }
            shrimply_profiling::increment("Video transfer / Planar YUV420P upload");
            return Ok((self.upload(&y_bytes)?, uv));
        }
        let uv_bytes = plane_bytes(
            frame,
            1,
            width.div_ceil(2) * 2 * sample_bytes,
            uv_h,
            uv_pitch,
        )?;
        Ok((self.upload(&y_bytes)?, self.upload(&uv_bytes)?))
    }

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

    pub(crate) fn encode_rgba_to_yuv_planes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        rgba: &Buffer,
        width: u32,
        height: u32,
        is_10bit: bool,
        row_align: usize,
    ) -> Result<(Buffer, Buffer, usize, usize, usize), String> {
        let bpp = if is_10bit { 2 } else { 1 };
        let y_pitch = (width as usize * bpp).next_multiple_of(row_align);
        let uv_pitch = (width.div_ceil(2) as usize * 2 * bpp).next_multiple_of(row_align);
        let uv_h = height.div_ceil(2) as usize;
        let y_buf = self.allocate(y_pitch * height as usize)?;
        let uv_buf = self.allocate(uv_pitch * uv_h)?;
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
        self.encode_batch_extents(
            encoder,
            [
                (&a_y, [(y_pitch >> 2) * height as usize, 1, 1]),
                (&a_uv, [(uv_pitch >> 2) * uv_h, 1, 1]),
            ],
        );
        Ok((y_buf, uv_buf, y_pitch, uv_pitch, uv_h))
    }

    pub(crate) fn encode_nv12_texture_to_rgba(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: Nv12TextureInput<'_>,
    ) -> Result<Buffer, String> {
        let output = self.allocate(checked_rgba_bytes(
            input.width,
            input.height,
            "Video frame",
        )?)?;
        let mut args = self.arguments("video_nv12_texture_to_rgba")?;
        args.set_texture("y_tex", input.y_view)?
            .set_texture("uv_tex", input.uv_view)?
            .set_sampler("uv_sampler", &self.linear_sampler)?
            .set_buffer("output", &output)?
            .set_val("crop_origin", input.crop_origin)?
            .set_val("width", input.width)?
            .set_val("height", input.height)?
            .set_val("coefficients", input.color.coefficients)?
            .set_val("full_range", u32::from(input.color.full_range))?
            .set_val("chroma_offset", input.color.chroma_offset)?
            .set_val(
                "uv_size",
                [input.uv_size[0] as f32, input.uv_size[1] as f32],
            )?
            .set_val("p010", u32::from(input.p010))?;
        self.encode_batch_extents(
            encoder,
            [(&args, [input.width as usize, input.height as usize, 1])],
        );
        Ok(output)
    }

    fn import_nv12_texture(
        &mut self,
        frame: &ffmpeg::frame::Video,
        width: u32,
        height: u32,
        color: VideoColor,
    ) -> Result<(Buffer, Submission), String> {
        let uv_w = width.div_ceil(2);
        let uv_h = height.div_ceil(2);
        let plane_slice =
            |plane: usize, row_bytes: usize, rows: u32| -> Result<(&[u8], u32), String> {
                let stride = frame.stride(plane);
                let required = stride
                    .checked_mul(rows.saturating_sub(1) as usize)
                    .and_then(|n| n.checked_add(row_bytes))
                    .ok_or("Decoded NV12 frame dimensions overflow")?;
                let data = frame.data(plane);
                let stride_u32 =
                    u32::try_from(stride).map_err(|_| "Decoded NV12 stride overflow")?;
                if stride < row_bytes || data.len() < required {
                    return Err("Decoded NV12 frame is smaller than its dimensions".into());
                }
                Ok((&data[..required], stride_u32))
            };
        let (y_slice, y_stride) = plane_slice(0, width as usize, height)?;
        let (uv_slice, uv_stride) = plane_slice(1, uv_w as usize * 2, uv_h)?;

        if self
            .nv12_upload
            .as_ref()
            .is_none_or(|t| t.size != [width, height])
        {
            let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
            let y_texture = ika::gpu::texture_2d_with_mips(
                &self.device.device,
                "Ika NV12 Y upload",
                [width, height],
                1,
                1,
                wgpu::TextureFormat::R8Unorm,
                usage,
            );
            let uv_texture = ika::gpu::texture_2d_with_mips(
                &self.device.device,
                "Ika NV12 UV upload",
                [uv_w, uv_h],
                1,
                1,
                wgpu::TextureFormat::Rg8Unorm,
                usage,
            );
            let y_view = y_texture.create_view(&Default::default());
            let uv_view = uv_texture.create_view(&Default::default());
            self.nv12_upload = Some(Nv12UploadTextures {
                size: [width, height],
                y_texture,
                y_view,
                uv_texture,
                uv_view,
            });
        }
        let textures = self.nv12_upload.as_ref().expect("NV12 upload textures");
        let upload_plane = |texture: &wgpu::Texture, data: &[u8], stride: u32, w: u32, h: u32| {
            self.device.queue.write_texture(
                texture.as_image_copy(),
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        };
        upload_plane(&textures.y_texture, y_slice, y_stride, width, height);
        upload_plane(&textures.uv_texture, uv_slice, uv_stride, uv_w, uv_h);

        let _ = self.flush_frame_encoder();
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika NV12 texture upload -> RGBA"),
                });
        let output = self.encode_nv12_texture_to_rgba(
            &mut encoder,
            Nv12TextureInput {
                y_view: &textures.y_view,
                uv_view: &textures.uv_view,
                uv_size: [uv_w, uv_h],
                crop_origin: [0, 0],
                width,
                height,
                color,
                p010: false,
            },
        )?;
        let state = SubmissionState::pending();
        state.attach_submit(&self.device, Some(encoder.finish()), output.clone());
        self.reset_uniform_cursor();
        shrimply_profiling::increment("Video transfer / NV12 texture upload");
        Ok((output, Submission::from_state(self.device.clone(), state)))
    }

    pub(crate) fn import_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<(Buffer, Submission), String> {
        let frame = source.native();
        #[cfg(target_os = "android")]
        if frame.format() == Pixel::MEDIACODEC {
            return self.import_android_video(source);
        }
        #[cfg(target_os = "macos")]
        if let Some(imported) = self.try_import_macos_video(source)? {
            return Ok(imported);
        }
        #[cfg(target_os = "linux")]
        if let Some(imported) = self.try_import_vaapi_video(source)? {
            return Ok(imported);
        }
        #[cfg(windows)]
        if let Some(imported) = self.try_import_windows_video(source)? {
            return Ok(imported);
        }
        let width = frame.width();
        let height = frame.height();
        let rgba_bytes = checked_rgba_bytes(width, height, "Video frame")?;

        let sw_surface = surface_format(frame);
        let format = sw_surface.unwrap_or_else(|| frame.format());
        if sw_surface.is_none()
            && format == Pixel::UYVY422
            && let Ok(color) = video_color(frame)
        {
            let row = width.div_ceil(2) as usize * 4;
            let packed = plane_bytes(frame, 0, row, height as usize, row)?;
            let input = self.upload(&packed)?;
            let output = self.allocate(rgba_bytes)?;
            let mut args = self.arguments("video_uyvy_to_rgba")?;
            args.set_buffer("input", &input)?
                .set_buffer("output", &output)?
                .set_val("width", width)?
                .set_val("height", height)?
                .set_val("coefficients", color.coefficients)?
                .set_val("full_range", u32::from(color.full_range))?
                .set_val("chroma_x", color.chroma_offset[0])?;
            let submission = self.dispatch(args, [width as usize, height as usize, 1])?;
            shrimply_profiling::increment("Video transfer / Packed UYVY422 upload");
            return Ok((output, submission));
        }
        if sw_surface.is_none()
            && format == Pixel::NV12
            && let Ok(color) = video_color(frame)
        {
            return self.import_nv12_texture(frame, width, height, color);
        }
        if matches!(format, Pixel::NV12 | Pixel::P010LE | Pixel::YUV420P)
            && let Ok(color) = video_color(frame)
        {
            let p010 = format == Pixel::P010LE;
            let (y_pitch, mut uv_pitch, uv_h) = yuv_layout(width, height, p010);
            if format == Pixel::YUV420P {
                uv_pitch = (width.div_ceil(2) as usize).next_multiple_of(4);
            }
            #[cfg(any(target_os = "linux", windows))]
            if format != Pixel::YUV420P
                && let Some(imported) = self.try_import_cuda_video(
                    frame,
                    [width, height],
                    rgba_bytes,
                    (y_pitch, uv_pitch, uv_h),
                    &color,
                    p010,
                )?
            {
                return Ok(imported);
            }
            let (y_buf, uv_buf) = self.video_planes(source, (y_pitch, uv_pitch, uv_h), format)?;
            let output = self.allocate(rgba_bytes)?;
            let mut args = self.arguments("video_420_to_rgba")?;
            args.set_buffer("y_plane", &y_buf)?
                .set_buffer("uv_plane", &uv_buf)?
                .set_val("y_pitch", y_pitch as u32)?
                .set_val("uv_pitch", uv_pitch as u32)?
                .set_val("width", width)?
                .set_val("height", height)?
                .set_buffer("output", &output)?
                .set_val("p010", u32::from(p010))?
                .set_val("planar", u32::from(format == Pixel::YUV420P))?
                .set_val("coefficients", color.coefficients)?
                .set_val("full_range", u32::from(color.full_range))?
                .set_val("chroma_offset", color.chroma_offset)?;
            let submission = self.dispatch(args, [width as usize, height as usize, 1])?;
            return Ok((output, submission));
        }
        let downloaded = source.download()?;
        let frame = downloaded.as_ref().unwrap_or(frame);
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
            // Preserve the original bit depth and matrix through conversion to RGBA.
            _ => {
                let scaler = match &mut self.sw_scaler {
                    Some(scaler) => scaler,
                    empty @ None => empty.insert(ika_video::RgbFrameConverter::new(Pixel::RGBA)?),
                };
                let converted = scaler.convert(frame)?;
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
        #[cfg(target_os = "macos")]
        if self.try_write_macos_video(rgba, destination)? {
            return Ok(());
        }
        let surface = surface_format(destination);
        let sw_format = surface.unwrap_or_else(|| destination.format());
        let is_10bit = matches!(sw_format, Pixel::P010LE | Pixel::P010BE);
        let (y_pitch, uv_pitch, ch) = yuv_layout(width, height, is_10bit);
        let y_len = y_pitch * height as usize;
        let uv_len = uv_pitch * ch;
        let y_copy = y_len as u64;
        let uv_copy = uv_len as u64;
        let total = y_copy + uv_copy;
        #[cfg(any(target_os = "linux", windows))]
        let shared = self
            .cuda_output
            .prepare(&self.device.device, destination, total);
        #[cfg(not(any(target_os = "linux", windows)))]
        let shared: Option<wgpu::Buffer> = None;
        let staging = shared.as_ref().cloned().unwrap_or_else(|| {
            if self
                .export_staging
                .as_ref()
                .is_none_or(|b| b.size() < total)
            {
                self.export_staging = Some(wgpu_util::buffer(
                    &self.device.device,
                    "Ika export readback",
                    total,
                    wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                ));
            }
            self.export_staging.as_ref().unwrap().clone()
        });
        let _ = self.flush_frame_encoder();
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika video export"),
                });
        let (y_buf, uv_buf, _, _, _) =
            self.encode_rgba_to_yuv_planes(&mut encoder, rgba, width, height, is_10bit, 4)?;
        encoder.copy_buffer_to_buffer(y_buf.raw(), 0, &staging, 0, y_copy);
        encoder.copy_buffer_to_buffer(uv_buf.raw(), 0, &staging, y_copy, uv_copy);
        #[cfg(any(target_os = "linux", windows))]
        if shared.is_some() {
            self.cuda_output.submit(&self.device.queue, encoder)?;
            self.reset_uniform_cursor();
            self.cuda_output
                .write_encoder(destination, [y_pitch, uv_pitch])?;
            shrimply_profiling::increment("Video transfer / Vulkan to CUDA");
            return Ok(());
        }
        let submission = self
            .device
            .queue
            .submit(Some(encoder.finish()))
            .ok_or("Video readback submission failed")?;
        self.reset_uniform_cursor();
        if let Err(error) =
            ika::gpu::map_buffer_sync(&self.device.device, &staging, Some(submission))
        {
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
            if surface.is_some() {
                // FFmpeg reads these planes synchronously. Keep the mapped view alive
                // until the transfer returns, without an intermediate CPU copy.
                let mut packed = ffmpeg::frame::Video::empty();
                unsafe {
                    let raw = packed.as_mut_ptr();
                    (*raw).format = sys::AVPixelFormat::from(sw_format) as i32;
                    (*raw).width = width as i32;
                    (*raw).height = height as i32;
                    (*raw).data[0] = y_slice.as_ptr().cast_mut();
                    (*raw).linesize[0] = y_pitch as i32;
                    (*raw).data[1] = uv_slice.as_ptr().cast_mut();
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
