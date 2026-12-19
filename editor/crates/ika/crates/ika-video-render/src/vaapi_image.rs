//! Zero-copy Linux VAAPI (DRM_PRIME_2 DMA-BUF) -> Vulkan wgpu bridge
//! for 8-bit NV12 and 10-bit P010 hardware-decoded video frames.
use crate::{
    Buffer, Renderer, Submission, SubmissionState, device::Device,
    renderer::video_surface::Nv12TextureInput, vk_external,
};
use ash::vk;
use ffmpeg_next::{format::Pixel, sys};
use shrimply_visual_frame::{VideoFrame, math::video_color};
use std::{
    ffi::c_void,
    os::fd::RawFd,
    sync::{Arc, OnceLock},
};
use wgpu::hal::api::Vulkan;

const VA_STATUS_SUCCESS: i32 = 0;
const VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2: u32 = 0x4000_0000;
const VA_EXPORT_SURFACE_READ_ONLY: u32 = 0x0001;
const VA_EXPORT_SURFACE_SEPARATE_LAYERS: u32 = 0x0004;
const DRM_FORMAT_MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

const fn fourcc(bytes: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*bytes)
}

const DRM_FORMAT_R8: u32 = fourcc(b"R8  ");
const DRM_FORMAT_GR88: u32 = fourcc(b"GR88");
const DRM_FORMAT_R16: u32 = fourcc(b"R16 ");
const DRM_FORMAT_GR1616: u32 = fourcc(b"GR32");

#[repr(C)]
#[derive(Clone, Copy)]
struct VaDrmPrimeObject {
    fd: i32,
    size: u32,
    drm_format_modifier: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VaDrmPrimeLayer {
    drm_format: u32,
    num_planes: u32,
    object_index: [u32; 4],
    offset: [u32; 4],
    pitch: [u32; 4],
}

#[repr(C)]
struct VaDrmPrimeSurfaceDescriptor {
    fourcc: u32,
    width: u32,
    height: u32,
    num_objects: u32,
    objects: [VaDrmPrimeObject; 4],
    num_layers: u32,
    layers: [VaDrmPrimeLayer; 4],
}

struct LibVa {
    _library: libloading::Library,
    sync_surface: unsafe extern "C" fn(*mut c_void, u32) -> i32,
    export_surface_handle: unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut c_void) -> i32,
}

fn libva() -> Option<&'static LibVa> {
    static LIB: OnceLock<Option<LibVa>> = OnceLock::new();
    LIB.get_or_init(|| unsafe {
        let library = libloading::Library::new("libva.so.2").ok()?;
        let sync_surface = *library
            .get::<unsafe extern "C" fn(*mut c_void, u32) -> i32>(b"vaSyncSurface\0")
            .ok()?;
        let export_surface_handle = *library
            .get::<unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut c_void) -> i32>(
                b"vaExportSurfaceHandle\0",
            )
            .ok()?;
        Some(LibVa {
            _library: library,
            sync_surface,
            export_surface_handle,
        })
    })
    .as_ref()
}

struct ExportedSurface(VaDrmPrimeSurfaceDescriptor);

impl Drop for ExportedSurface {
    fn drop(&mut self) {
        let count = (self.0.num_objects as usize).min(self.0.objects.len());
        for obj in &self.0.objects[..count] {
            if obj.fd >= 0 {
                unsafe { libc::close(obj.fd) };
            }
        }
    }
}

fn modifier_supports_sampled(
    hal: &wgpu::hal::vulkan::Device,
    format: vk::Format,
    modifier: u64,
) -> bool {
    let instance = hal.shared_instance().raw_instance();
    let physical = hal.raw_physical_device();
    let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
    let mut props2 = vk::FormatProperties2::default().push_next(&mut list);
    unsafe { instance.get_physical_device_format_properties2(physical, format, &mut props2) };
    if list.drm_format_modifier_count == 0 {
        return false;
    }
    let mut mods = vec![
        vk::DrmFormatModifierPropertiesEXT::default();
        list.drm_format_modifier_count as usize
    ];
    let mut list =
        vk::DrmFormatModifierPropertiesListEXT::default().drm_format_modifier_properties(&mut mods);
    let mut props2 = vk::FormatProperties2::default().push_next(&mut list);
    unsafe { instance.get_physical_device_format_properties2(physical, format, &mut props2) };
    mods.iter().any(|m| {
        m.drm_format_modifier == modifier
            && m.drm_format_modifier_plane_count == 1
            && m.drm_format_modifier_tiling_features
                .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE)
    })
}

struct DmaBufPlaneDesc<'a> {
    fd: RawFd,
    modifier: u64,
    offset: u64,
    row_pitch: u64,
    size: [u32; 2],
    vk_format: vk::Format,
    wgpu_format: wgpu::TextureFormat,
    label: &'a str,
}

fn import_dmabuf_plane(
    device: &Arc<Device>,
    hal: &wgpu::hal::vulkan::Device,
    plane: DmaBufPlaneDesc<'_>,
) -> Result<(vk::Image, wgpu::Texture), String> {
    let DmaBufPlaneDesc {
        fd,
        modifier,
        offset,
        row_pitch,
        size: [width, height],
        vk_format,
        wgpu_format,
        label,
    } = plane;
    if !modifier_supports_sampled(hal, vk_format, modifier) {
        return Err(format!(
            "DRM modifier {modifier:#x} lacks sampled support for {vk_format:?}"
        ));
    }
    let raw = hal.raw_device();
    let instance = hal.shared_instance().raw_instance();
    let physical = hal.raw_physical_device();
    let ext_fd = ash::khr::external_memory_fd::Device::new(instance, raw);

    let plane_layout = [vk::SubresourceLayout {
        offset,
        size: 0,
        row_pitch,
        array_pitch: 0,
        depth_pitch: 0,
    }];
    let mut drm_info = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
        .drm_format_modifier(modifier)
        .plane_layouts(&plane_layout);
    let mut ext_mem = vk::ExternalMemoryImageCreateInfo::default()
        .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let img_info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk_format)
        .extent(vk::Extent3D {
            width,
            height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(vk::ImageUsageFlags::SAMPLED)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .push_next(&mut ext_mem)
        .push_next(&mut drm_info);
    let image = unsafe { raw.create_image(&img_info, None) }
        .map_err(|e| format!("Create VAAPI DMA-BUF image: {e:?}"))?;

    let dup_fd = unsafe { libc::dup(fd) };
    if dup_fd < 0 {
        unsafe { raw.destroy_image(image, None) };
        return Err("Duplicate DMA-BUF file descriptor failed".into());
    }

    let reqs = unsafe { raw.get_image_memory_requirements(image) };
    let mut fd_props = vk::MemoryFdPropertiesKHR::default();
    if let Err(e) = unsafe {
        ext_fd.get_memory_fd_properties(
            vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
            dup_fd,
            &mut fd_props,
        )
    } {
        unsafe {
            libc::close(dup_fd);
            raw.destroy_image(image, None);
        }
        return Err(format!("Query DMA-BUF fd properties: {e:?}"));
    }
    let mem_props = unsafe { instance.get_physical_device_memory_properties(physical) };
    let mask = reqs.memory_type_bits & fd_props.memory_type_bits;
    let Some(memory_type) = (0..mem_props.memory_type_count).find(|&i| (mask & (1 << i)) != 0)
    else {
        unsafe {
            libc::close(dup_fd);
            raw.destroy_image(image, None);
        }
        return Err("No compatible Vulkan memory type for VAAPI DMA-BUF".into());
    };

    let mut import_fd = vk::ImportMemoryFdInfoKHR::default()
        .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
        .fd(dup_fd);
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(reqs.size)
        .memory_type_index(memory_type)
        .push_next(&mut import_fd)
        .push_next(&mut dedicated);
    let memory = match unsafe { raw.allocate_memory(&alloc_info, None) } {
        Ok(mem) => mem,
        Err(e) => {
            unsafe {
                libc::close(dup_fd);
                raw.destroy_image(image, None);
            }
            return Err(format!("Import VAAPI DMA-BUF memory: {e:?}"));
        }
    };
    if let Err(e) = unsafe { raw.bind_image_memory(image, memory, 0) } {
        unsafe {
            raw.free_memory(memory, None);
            raw.destroy_image(image, None);
        }
        return Err(format!("Bind VAAPI DMA-BUF image memory: {e:?}"));
    }

    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = vk_external::wrap_external_texture(
        device,
        hal,
        image,
        memory,
        vk_external::ExternalTextureDesc {
            extent,
            format: wgpu_format,
            label,
            ycbcr_conversion: None,
        },
    );
    Ok((image, texture))
}

impl Renderer {
    pub(crate) fn try_import_vaapi_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<Option<(Buffer, Submission)>, String> {
        let frame = source.native();
        if frame.format() != Pixel::VAAPI {
            return Ok(None);
        }
        let Ok(color) = video_color(frame) else {
            return Ok(None);
        };
        let Some(va) = libva() else {
            return Ok(None);
        };
        let device = self.device.clone();
        let Some(hal) = (unsafe { device.device.as_hal::<Vulkan>() }) else {
            return Ok(None);
        };
        let exts = hal.enabled_device_extensions();
        if !exts.contains(&ash::khr::external_memory_fd::NAME)
            || !exts.contains(&ash::ext::external_memory_dma_buf::NAME)
            || !exts.contains(&ash::ext::image_drm_format_modifier::NAME)
        {
            return Ok(None);
        }

        let (display, surface_id) = unsafe {
            let raw = frame.as_ptr();
            let hw_frames = (*raw).hw_frames_ctx;
            if hw_frames.is_null() {
                return Ok(None);
            }
            let frames_ctx = &*(*hw_frames).data.cast::<sys::AVHWFramesContext>();
            if frames_ctx.device_ctx.is_null() {
                return Ok(None);
            }
            let dev_ctx = &*frames_ctx.device_ctx;
            if dev_ctx.type_ != sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI
                || dev_ctx.hwctx.is_null()
            {
                return Ok(None);
            }
            let va_ctx = &*dev_ctx.hwctx.cast::<sys::AVVAAPIDeviceContext>();
            if va_ctx.display.is_null() {
                return Ok(None);
            }
            (va_ctx.display, (*raw).data[3] as usize as u32)
        };

        if unsafe { (va.sync_surface)(display, surface_id) } != VA_STATUS_SUCCESS {
            return Ok(None);
        }
        let mut desc = unsafe { std::mem::zeroed::<VaDrmPrimeSurfaceDescriptor>() };
        for obj in &mut desc.objects {
            obj.fd = -1;
        }
        let status = unsafe {
            (va.export_surface_handle)(
                display,
                surface_id,
                VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                VA_EXPORT_SURFACE_READ_ONLY | VA_EXPORT_SURFACE_SEPARATE_LAYERS,
                (&mut desc as *mut VaDrmPrimeSurfaceDescriptor).cast(),
            )
        };
        let exported = ExportedSurface(desc);
        if status != VA_STATUS_SUCCESS || exported.0.num_layers != 2 {
            return Ok(None);
        }
        let l0 = exported.0.layers[0];
        let l1 = exported.0.layers[1];
        if l0.num_planes != 1 || l1.num_planes != 1 {
            return Ok(None);
        }
        let (p010, y_vk, y_wgpu, uv_vk, uv_wgpu) = match (l0.drm_format, l1.drm_format) {
            (DRM_FORMAT_R8, DRM_FORMAT_GR88) => (
                false,
                vk::Format::R8_UNORM,
                wgpu::TextureFormat::R8Unorm,
                vk::Format::R8G8_UNORM,
                wgpu::TextureFormat::Rg8Unorm,
            ),
            (DRM_FORMAT_R16, DRM_FORMAT_GR1616)
                if device
                    .device
                    .features()
                    .contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM) =>
            {
                (
                    true,
                    vk::Format::R16_UNORM,
                    wgpu::TextureFormat::R16Unorm,
                    vk::Format::R16G16_UNORM,
                    wgpu::TextureFormat::Rg16Unorm,
                )
            }
            _ => return Ok(None),
        };
        let o0_idx = l0.object_index[0] as usize;
        let o1_idx = l1.object_index[0] as usize;
        if o0_idx >= exported.0.num_objects as usize || o1_idx >= exported.0.num_objects as usize {
            return Ok(None);
        }
        let o0 = exported.0.objects[o0_idx];
        let o1 = exported.0.objects[o1_idx];
        if o0.fd < 0
            || o1.fd < 0
            || o0.drm_format_modifier == DRM_FORMAT_MOD_INVALID
            || o1.drm_format_modifier == DRM_FORMAT_MOD_INVALID
        {
            return Ok(None);
        }

        let surf_w = exported.0.width;
        let surf_h = exported.0.height;
        let uv_w = surf_w.div_ceil(2);
        let uv_h = surf_h.div_ceil(2);
        if surf_w < frame.width() || surf_h < frame.height() {
            return Ok(None);
        }

        let Ok((y_img, y_tex)) = import_dmabuf_plane(
            &device,
            &hal,
            DmaBufPlaneDesc {
                fd: o0.fd,
                modifier: o0.drm_format_modifier,
                offset: u64::from(l0.offset[0]),
                row_pitch: u64::from(l0.pitch[0]),
                size: [surf_w, surf_h],
                vk_format: y_vk,
                wgpu_format: y_wgpu,
                label: "Ika VAAPI DMA-BUF Y",
            },
        ) else {
            return Ok(None);
        };
        let Ok((uv_img, uv_tex)) = import_dmabuf_plane(
            &device,
            &hal,
            DmaBufPlaneDesc {
                fd: o1.fd,
                modifier: o1.drm_format_modifier,
                offset: u64::from(l1.offset[0]),
                row_pitch: u64::from(l1.pitch[0]),
                size: [uv_w, uv_h],
                vk_format: uv_vk,
                wgpu_format: uv_wgpu,
                label: "Ika VAAPI DMA-BUF UV",
            },
        ) else {
            return Ok(None);
        };
        drop(hal);

        let y_view = y_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let uv_view = uv_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let _ = self.flush_frame_encoder();
        let acquire = vk_external::encode_external_barriers(
            &device,
            &[y_img, uv_img],
            true,
            vk::ImageLayout::GENERAL,
            "Ika VAAPI DMA-BUF acquire",
        )?;
        let mut compute =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika VAAPI DMA-BUF -> RGBA"),
                });
        let output = self.encode_nv12_texture_to_rgba(
            &mut compute,
            Nv12TextureInput {
                y_view: &y_view,
                uv_view: &uv_view,
                uv_size: [uv_w, uv_h],
                crop_origin: [0, 0],
                width: frame.width(),
                height: frame.height(),
                color,
                p010,
            },
        )?;
        let release = vk_external::encode_external_barriers(
            &device,
            &[y_img, uv_img],
            false,
            vk::ImageLayout::GENERAL,
            "Ika VAAPI DMA-BUF release",
        )?;
        let state = SubmissionState::pending();
        state.attach_submit(
            &self.device,
            [acquire, compute.finish(), release],
            (output.clone(), source.clone(), y_tex, uv_tex),
        );
        self.reset_uniform_cursor();
        shrimply_profiling::increment("Video transfer / VAAPI DMA-BUF to Vulkan");
        Ok(Some((
            output,
            Submission::from_state(self.device.clone(), state),
        )))
    }
}
