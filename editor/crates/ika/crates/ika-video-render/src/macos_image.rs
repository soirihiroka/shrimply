//! Zero-copy macOS VideoToolbox CVPixelBuffer (IOSurface) <-> Metal wgpu bridge
//! for both 8-bit NV12 and 10-bit P010 hardware decode and export.
use crate::{
    Buffer, Renderer, Submission, SubmissionState, renderer::video_surface::Nv12TextureInput,
};
use ffmpeg_next::{self as ffmpeg, format::Pixel};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeightOfPlane, CVPixelBufferGetIOSurface,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidthOfPlane,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
};
use objc2_io_surface::IOSurfaceRef;
use objc2_metal::{
    MTLDevice, MTLPixelFormat, MTLStorageMode, MTLTextureDescriptor, MTLTextureType,
    MTLTextureUsage,
};
use shrimply_visual_frame::{VideoFrame, math::video_color};
use std::sync::Arc;
use wgpu::hal::api::Metal;

struct PlaneFormats {
    y_mtl: MTLPixelFormat,
    uv_mtl: MTLPixelFormat,
    y_wgpu: wgpu::TextureFormat,
    uv_wgpu: wgpu::TextureFormat,
    p010: bool,
}

fn plane_formats(device: &wgpu::Device, pixel_format: u32) -> Option<PlaneFormats> {
    if pixel_format == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        || pixel_format == kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
    {
        Some(PlaneFormats {
            y_mtl: MTLPixelFormat::R8Unorm,
            uv_mtl: MTLPixelFormat::RG8Unorm,
            y_wgpu: wgpu::TextureFormat::R8Unorm,
            uv_wgpu: wgpu::TextureFormat::Rg8Unorm,
            p010: false,
        })
    } else if (pixel_format == kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
        || pixel_format == kCVPixelFormatType_420YpCbCr10BiPlanarFullRange)
        && device
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
    {
        Some(PlaneFormats {
            y_mtl: MTLPixelFormat::R16Unorm,
            uv_mtl: MTLPixelFormat::RG16Unorm,
            y_wgpu: wgpu::TextureFormat::R16Unorm,
            uv_wgpu: wgpu::TextureFormat::Rg16Unorm,
            p010: true,
        })
    } else {
        None
    }
}

struct IoSurfacePlaneDesc<'a> {
    plane: usize,
    size: [u32; 2],
    mtl_format: MTLPixelFormat,
    wgpu_format: wgpu::TextureFormat,
    mtl_usage: MTLTextureUsage,
    wgpu_usage: wgpu::TextureUsages,
    initial_state: wgpu::TextureUses,
    label: &'a str,
}

fn wrap_iosurface_plane(
    device: &wgpu::Device,
    mtl_device: &objc2::runtime::ProtocolObject<dyn MTLDevice>,
    iosurface: &IOSurfaceRef,
    desc_info: IoSurfacePlaneDesc<'_>,
) -> Option<wgpu::Texture> {
    let IoSurfacePlaneDesc {
        plane,
        size: [width, height],
        mtl_format,
        wgpu_format,
        mtl_usage,
        wgpu_usage,
        initial_state,
        label,
    } = desc_info;
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            mtl_format,
            width as usize,
            height as usize,
            false,
        )
    };
    desc.setStorageMode(MTLStorageMode::Shared);
    desc.setUsage(mtl_usage);
    let mtl_tex = mtl_device.newTextureWithDescriptor_iosurface_plane(&desc, iosurface, plane)?;
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let hal_tex = unsafe {
        wgpu::hal::metal::Device::texture_from_raw(
            mtl_tex,
            wgpu_format,
            MTLTextureType::Type2D,
            1,
            1,
            wgpu::hal::CopyExtent {
                width,
                height,
                depth: 1,
            },
            None,
        )
    };
    let wgpu_desc = wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu_format,
        usage: wgpu_usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    Some(unsafe {
        device.create_texture_from_hal::<Metal>(hal_tex, &wgpu_desc, initial_state, true)
    })
}

fn iosurface_planes(
    device: &wgpu::Device,
    frame: &ffmpeg::frame::Video,
    mtl_usage: MTLTextureUsage,
    wgpu_usage: wgpu::TextureUsages,
    initial_state: wgpu::TextureUses,
) -> Option<(wgpu::Texture, wgpu::Texture, [u32; 2], bool)> {
    let pb_ptr = unsafe { (*frame.as_ptr()).data[3] };
    if pb_ptr.is_null() {
        return None;
    }
    let pb = unsafe { &*(pb_ptr.cast::<CVPixelBuffer>()) };
    let formats = plane_formats(device, CVPixelBufferGetPixelFormatType(pb))?;
    let iosurface = CVPixelBufferGetIOSurface(Some(pb))?;
    let y_w = u32::try_from(CVPixelBufferGetWidthOfPlane(pb, 0)).ok()?;
    let y_h = u32::try_from(CVPixelBufferGetHeightOfPlane(pb, 0)).ok()?;
    let uv_w = u32::try_from(CVPixelBufferGetWidthOfPlane(pb, 1)).ok()?;
    let uv_h = u32::try_from(CVPixelBufferGetHeightOfPlane(pb, 1)).ok()?;
    if y_w < frame.width()
        || y_h < frame.height()
        || uv_w < frame.width().div_ceil(2)
        || uv_h < frame.height().div_ceil(2)
    {
        return None;
    }

    let hal_metal = unsafe { device.as_hal::<Metal>() }?;
    let mtl_device = hal_metal.raw_device();
    let y_tex = wrap_iosurface_plane(
        device,
        mtl_device,
        &iosurface,
        IoSurfacePlaneDesc {
            plane: 0,
            size: [y_w, y_h],
            mtl_format: formats.y_mtl,
            wgpu_format: formats.y_wgpu,
            mtl_usage,
            wgpu_usage,
            initial_state,
            label: "Ika VideoToolbox IOSurface Y",
        },
    )?;
    let uv_tex = wrap_iosurface_plane(
        device,
        mtl_device,
        &iosurface,
        IoSurfacePlaneDesc {
            plane: 1,
            size: [uv_w, uv_h],
            mtl_format: formats.uv_mtl,
            wgpu_format: formats.uv_wgpu,
            mtl_usage,
            wgpu_usage,
            initial_state,
            label: "Ika VideoToolbox IOSurface UV",
        },
    )?;
    Some((y_tex, uv_tex, [uv_w, uv_h], formats.p010))
}

impl Renderer {
    pub(crate) fn try_import_macos_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<Option<(Buffer, Submission)>, String> {
        let frame = source.native();
        if frame.format() != Pixel::VIDEOTOOLBOX {
            return Ok(None);
        }
        let Ok(color) = video_color(frame) else {
            return Ok(None);
        };
        let Some((y_tex, uv_tex, uv_size, p010)) = iosurface_planes(
            &self.device.device,
            frame,
            MTLTextureUsage::ShaderRead,
            wgpu::TextureUsages::TEXTURE_BINDING,
            wgpu::TextureUses::RESOURCE,
        ) else {
            return Ok(None);
        };
        let y_view = y_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let uv_view = uv_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let _ = self.flush_frame_encoder();
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika VideoToolbox IOSurface -> RGBA"),
                });
        let output = self.encode_nv12_texture_to_rgba(
            &mut encoder,
            Nv12TextureInput {
                y_view: &y_view,
                uv_view: &uv_view,
                uv_size,
                crop_origin: [0, 0],
                width: frame.width(),
                height: frame.height(),
                color,
                p010,
            },
        )?;
        let state = SubmissionState::pending();
        state.attach_submit(
            &self.device,
            Some(encoder.finish()),
            (output.clone(), source.clone(), y_tex, uv_tex),
        );
        self.reset_uniform_cursor();
        shrimply_profiling::increment("Video transfer / VideoToolbox IOSurface to Metal");
        Ok(Some((
            output,
            Submission::from_state(self.device.clone(), state),
        )))
    }

    pub(crate) fn try_write_macos_video(
        &mut self,
        rgba: &Buffer,
        destination: &mut ffmpeg::frame::Video,
    ) -> Result<bool, String> {
        if destination.format() != Pixel::VIDEOTOOLBOX {
            return Ok(false);
        }
        let Some((y_tex, uv_tex, _, p010)) = iosurface_planes(
            &self.device.device,
            destination,
            MTLTextureUsage::Unknown,
            wgpu::TextureUsages::COPY_DST,
            wgpu::TextureUses::COPY_DST,
        ) else {
            return Ok(false);
        };

        let width = destination.width();
        let height = destination.height();
        let uv_w = width.div_ceil(2);
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;

        let _ = self.flush_frame_encoder();
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika RGBA -> VideoToolbox IOSurface"),
                });
        let (y_buf, uv_buf, y_pitch, uv_pitch, uv_h) =
            self.encode_rgba_to_yuv_planes(&mut encoder, rgba, width, height, p010, align)?;
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: y_buf.raw(),
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(y_pitch as u32),
                    rows_per_image: Some(height),
                },
            },
            y_tex.as_image_copy(),
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: uv_buf.raw(),
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(uv_pitch as u32),
                    rows_per_image: Some(uv_h as u32),
                },
            },
            uv_tex.as_image_copy(),
            wgpu::Extent3d {
                width: uv_w,
                height: uv_h as u32,
                depth_or_array_layers: 1,
            },
        );
        let submission = self
            .device
            .queue
            .submit(Some(encoder.finish()))
            .ok_or("Metal IOSurface export submission failed")?;
        self.reset_uniform_cursor();
        self.device
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .map_err(|e| format!("Wait for Metal IOSurface export: {e}"))?;
        shrimply_profiling::increment("Video transfer / Metal to VideoToolbox IOSurface");
        Ok(true)
    }
}
