//! Zero-copy Windows D3D11VA / Intel Quick Sync (QSV) -> DX12 & Vulkan wgpu bridge
//! via D3D11 GPU-to-GPU subresource copy + NT shared handle import.
use crate::{
    Buffer, Renderer, Submission, SubmissionState, device::Device,
    renderer::video_surface::Nv12TextureInput, vk_external,
};
use ash::vk;
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use shrimply_visual_frame::{VideoFrame, math::video_color};
use std::{
    collections::{HashSet, VecDeque},
    ffi::c_void,
    sync::Arc,
    time::{Duration, Instant},
};
use wgpu::hal::api::{Dx12, Vulkan};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Graphics::{
            Direct3D11::{
                D3D11_BIND_SHADER_RESOURCE, D3D11_QUERY_DESC, D3D11_QUERY_EVENT,
                D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
                D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11DeviceContext,
                ID3D11Query, ID3D11Texture2D,
            },
            Direct3D12::ID3D12Resource,
            Dxgi::{
                Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC},
                DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE, IDXGIResource1,
            },
        },
    },
    core::{Interface, PCWSTR},
};

const MAX_SHARED_RING: usize = 8;
const D3D11_SYNC_TIMEOUT: Duration = Duration::from_secs(2);

#[repr(C)]
struct AvD3D11VaDeviceContext {
    _device: *mut c_void,
    _device_context: *mut c_void,
    _video_device: *mut c_void,
    _video_context: *mut c_void,
    lock: Option<unsafe extern "C" fn(*mut c_void)>,
    unlock: Option<unsafe extern "C" fn(*mut c_void)>,
    lock_ctx: *mut c_void,
}

struct D3D11LockGuard {
    unlock: Option<unsafe extern "C" fn(*mut c_void)>,
    ctx: *mut c_void,
}

impl Drop for D3D11LockGuard {
    fn drop(&mut self) {
        if let Some(unlock) = self.unlock {
            unsafe { unlock(self.ctx) };
        }
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

struct SharedNv12Surface {
    d3d11_device_key: usize,
    size: [u32; 2],
    d3d11_texture: ID3D11Texture2D,
    d3d11_event: ID3D11Query,
    _wgpu_texture: wgpu::Texture,
    vk_image: Option<vk::Image>,
    y_view: wgpu::TextureView,
    uv_view: wgpu::TextureView,
}

// Shared D3D11/wgpu resources are synchronized via D3D11 context lock + event query + Arc ring ownership.
unsafe impl Send for SharedNv12Surface {}
unsafe impl Sync for SharedNv12Surface {}

#[derive(Default)]
pub(crate) struct Importer {
    ring: VecDeque<Arc<SharedNv12Surface>>,
    unsupported_devices: HashSet<usize>,
}

impl Importer {
    pub(crate) fn clear(&mut self) {
        self.ring.clear();
        self.unsupported_devices.clear();
    }

    fn acquire_shared(
        &mut self,
        device: &Arc<Device>,
        d3d11_device: &ID3D11Device,
        width: u32,
        height: u32,
    ) -> Option<Arc<SharedNv12Surface>> {
        if !device
            .device
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_NV12)
        {
            return None;
        }
        let d3d11_device_key = d3d11_device.as_raw() as usize;
        if self.unsupported_devices.contains(&d3d11_device_key) {
            return None;
        }
        if let Some(index) = self.ring.iter().position(|entry| {
            entry.d3d11_device_key == d3d11_device_key
                && entry.size == [width, height]
                && Arc::strong_count(entry) == 1
        }) {
            let entry = self
                .ring
                .remove(index)
                .expect("cached Windows D3D11 surface");
            let cloned = entry.clone();
            self.ring.push_back(entry);
            return Some(cloned);
        }

        let shared_desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0)
                as u32,
        };
        let mut d3d11_opt: Option<ID3D11Texture2D> = None;
        if unsafe { d3d11_device.CreateTexture2D(&shared_desc, None, Some(&mut d3d11_opt)) }
            .is_err()
        {
            self.unsupported_devices.insert(d3d11_device_key);
            return None;
        }
        let d3d11_texture = d3d11_opt?;

        let query_desc = D3D11_QUERY_DESC {
            Query: D3D11_QUERY_EVENT,
            MiscFlags: 0,
        };
        let mut query_opt: Option<ID3D11Query> = None;
        if unsafe { d3d11_device.CreateQuery(&query_desc, Some(&mut query_opt)) }.is_err() {
            self.unsupported_devices.insert(d3d11_device_key);
            return None;
        }
        let d3d11_event = query_opt?;

        let Ok(dxgi_res): Result<IDXGIResource1, _> = d3d11_texture.cast() else {
            self.unsupported_devices.insert(d3d11_device_key);
            return None;
        };
        let access = DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0;
        let Ok(raw_handle) = (unsafe { dxgi_res.CreateSharedHandle(None, access, PCWSTR::null()) })
        else {
            self.unsupported_devices.insert(d3d11_device_key);
            return None;
        };
        let nt_handle = OwnedHandle(raw_handle);

        let Some((wgpu_texture, vk_image)) =
            import_shared_nv12_wgpu(device, nt_handle.0, width, height)
        else {
            self.unsupported_devices.insert(d3d11_device_key);
            return None;
        };
        let y_view = wgpu_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Ika Windows D3D11 NV12 Y"),
            format: Some(wgpu::TextureFormat::R8Unorm),
            aspect: wgpu::TextureAspect::Plane0,
            ..Default::default()
        });
        let uv_view = wgpu_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Ika Windows D3D11 NV12 UV"),
            format: Some(wgpu::TextureFormat::Rg8Unorm),
            aspect: wgpu::TextureAspect::Plane1,
            ..Default::default()
        });

        let entry = Arc::new(SharedNv12Surface {
            d3d11_device_key,
            size: [width, height],
            d3d11_texture,
            d3d11_event,
            _wgpu_texture: wgpu_texture,
            vk_image,
            y_view,
            uv_view,
        });
        while self.ring.len() >= MAX_SHARED_RING {
            if let Some(evict) = self.ring.iter().position(|e| Arc::strong_count(e) == 1) {
                self.ring.remove(evict);
            } else {
                break;
            }
        }
        if self.ring.len() < MAX_SHARED_RING {
            self.ring.push_back(entry.clone());
        }
        Some(entry)
    }
}

fn import_shared_nv12_wgpu(
    device: &Arc<Device>,
    nt_handle: HANDLE,
    width: u32,
    height: u32,
) -> Option<(wgpu::Texture, Option<vk::Image>)> {
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let wgpu_desc = wgpu::TextureDescriptor {
        label: Some("Ika Windows D3D11 Shared NV12"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::NV12,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };

    if let Some(hal_dx12) = unsafe { device.device.as_hal::<Dx12>() } {
        let mut resource: Option<ID3D12Resource> = None;
        unsafe {
            hal_dx12
                .raw_device()
                .OpenSharedHandle(nt_handle, &mut resource)
        }
        .ok()?;
        let resource = resource?;
        let hal_tex = unsafe {
            wgpu::hal::dx12::Device::texture_from_raw(
                resource,
                wgpu::TextureFormat::NV12,
                wgpu::TextureDimension::D2,
                extent,
                1,
                1,
                None,
            )
        };
        let tex = unsafe {
            device.device.create_texture_from_hal::<Dx12>(
                hal_tex,
                &wgpu_desc,
                wgpu::TextureUses::UNINITIALIZED,
                true,
            )
        };
        return Some((tex, None));
    }

    if let Some(hal_vk) = unsafe { device.device.as_hal::<Vulkan>() } {
        if !hal_vk
            .enabled_device_extensions()
            .contains(&ash::khr::external_memory_win32::NAME)
        {
            return None;
        }
        let raw = hal_vk.raw_device();
        let instance = hal_vk.shared_instance().raw_instance();
        let physical = hal_vk.raw_physical_device();
        let ext_win32 = ash::khr::external_memory_win32::Device::new(instance, raw);

        let mut ext_mem = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE);
        let img_info = vk::ImageCreateInfo::default()
            .flags(vk::ImageCreateFlags::MUTABLE_FORMAT | vk::ImageCreateFlags::EXTENDED_USAGE)
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::G8_B8R8_2PLANE_420_UNORM)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut ext_mem);
        let image = unsafe { raw.create_image(&img_info, None) }.ok()?;
        let reqs = unsafe { raw.get_image_memory_requirements(image) };
        let vk_handle = nt_handle.0 as vk::HANDLE;
        let mut handle_props = vk::MemoryWin32HandlePropertiesKHR::default();
        if unsafe {
            ext_win32.get_memory_win32_handle_properties(
                vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE,
                vk_handle,
                &mut handle_props,
            )
        }
        .is_err()
        {
            unsafe { raw.destroy_image(image, None) };
            return None;
        }
        let mem_props = unsafe { instance.get_physical_device_memory_properties(physical) };
        let mask = reqs.memory_type_bits & handle_props.memory_type_bits;
        let Some(memory_type) = (0..mem_props.memory_type_count).find(|&i| (mask & (1 << i)) != 0)
        else {
            unsafe { raw.destroy_image(image, None) };
            return None;
        };
        let mut import_info = vk::ImportMemoryWin32HandleInfoKHR::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE)
            .handle(vk_handle);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(reqs.size)
            .memory_type_index(memory_type)
            .push_next(&mut import_info)
            .push_next(&mut dedicated);
        let Ok(memory) = (unsafe { raw.allocate_memory(&alloc_info, None) }) else {
            unsafe { raw.destroy_image(image, None) };
            return None;
        };
        if unsafe { raw.bind_image_memory(image, memory, 0) }.is_err() {
            unsafe {
                raw.free_memory(memory, None);
                raw.destroy_image(image, None);
            }
            return None;
        }
        let tex = vk_external::wrap_external_texture(
            device,
            &hal_vk,
            image,
            memory,
            vk_external::ExternalTextureDesc {
                extent,
                format: wgpu::TextureFormat::NV12,
                label: "Ika Windows D3D11 Shared NV12",
                ycbcr_conversion: None,
            },
        );
        return Some((tex, Some(image)));
    }

    None
}

fn lock_d3d11_device_ctx(frame: &ffmpeg::frame::Video) -> Option<D3D11LockGuard> {
    unsafe {
        let hw_frames = (*frame.as_ptr()).hw_frames_ctx;
        if hw_frames.is_null() {
            return None;
        }
        let frames_ctx = &*(*hw_frames).data.cast::<sys::AVHWFramesContext>();
        if frames_ctx.device_ctx.is_null() {
            return None;
        }
        let dev_ctx = &*frames_ctx.device_ctx;
        if dev_ctx.type_ != sys::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA || dev_ctx.hwctx.is_null()
        {
            return None;
        }
        let d3d11_ctx = &*dev_ctx.hwctx.cast::<AvD3D11VaDeviceContext>();
        if let Some(lock) = d3d11_ctx.lock {
            lock(d3d11_ctx.lock_ctx);
        }
        Some(D3D11LockGuard {
            unlock: d3d11_ctx.unlock,
            ctx: d3d11_ctx.lock_ctx,
        })
    }
}

fn map_to_d3d11(frame: &ffmpeg::frame::Video) -> Option<ffmpeg::frame::Video> {
    if frame.format() != Pixel::QSV {
        return None;
    }
    let mut mapped = ffmpeg::frame::Video::empty();
    unsafe {
        (*mapped.as_mut_ptr()).format = sys::AVPixelFormat::AV_PIX_FMT_D3D11 as i32;
        if sys::av_hwframe_map(
            mapped.as_mut_ptr(),
            frame.as_ptr(),
            sys::AV_HWFRAME_MAP_READ as i32,
        ) < 0
        {
            return None;
        }
    }
    Some(mapped)
}

fn wait_d3d11_event(ctx: &ID3D11DeviceContext, query: &ID3D11Query) -> bool {
    let deadline = Instant::now() + D3D11_SYNC_TIMEOUT;
    let mut done: i32 = 0;
    loop {
        if unsafe { ctx.GetData(query, Some((&mut done as *mut i32).cast()), 4, 0) }.is_err() {
            return false;
        }
        if done != 0 {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::yield_now();
    }
}

impl Renderer {
    pub(crate) fn try_import_windows_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<Option<(Buffer, Submission)>, String> {
        let orig = source.native();
        let mapped = if orig.format() == Pixel::QSV {
            match map_to_d3d11(orig) {
                Some(m) => Some(m),
                None => return Ok(None),
            }
        } else if orig.format() == Pixel::D3D11 {
            None
        } else {
            return Ok(None);
        };
        let frame = mapped.as_ref().unwrap_or(orig);
        let Ok(color) = video_color(orig) else {
            return Ok(None);
        };
        let (src_ptr, subresource) = unsafe {
            let raw = frame.as_ptr();
            (
                (*raw).data[0].cast::<c_void>(),
                (*raw).data[1] as usize as u32,
            )
        };
        if src_ptr.is_null() {
            return Ok(None);
        }
        let Some(src_tex) = (unsafe { ID3D11Texture2D::from_raw_borrowed(&src_ptr) }) else {
            return Ok(None);
        };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { src_tex.GetDesc(&mut desc) };
        if desc.Format != DXGI_FORMAT_NV12
            || desc.Width < orig.width()
            || desc.Height < orig.height()
        {
            return Ok(None);
        }
        let Ok(d3d11_device) = (unsafe { src_tex.GetDevice() }) else {
            return Ok(None);
        };
        let Ok(d3d11_ctx): Result<ID3D11DeviceContext, _> =
            (unsafe { d3d11_device.GetImmediateContext() })
        else {
            return Ok(None);
        };

        let device = self.device.clone();
        let Some(shared) =
            self.windows_images
                .acquire_shared(&device, &d3d11_device, desc.Width, desc.Height)
        else {
            return Ok(None);
        };
        let synced = {
            let _lock = lock_d3d11_device_ctx(frame);
            unsafe {
                d3d11_ctx.CopySubresourceRegion(
                    &shared.d3d11_texture,
                    0,
                    0,
                    0,
                    0,
                    src_tex,
                    subresource,
                    None,
                );
                d3d11_ctx.End(&shared.d3d11_event);
                d3d11_ctx.Flush();
            }
            wait_d3d11_event(&d3d11_ctx, &shared.d3d11_event)
        };
        drop(mapped);
        if !synced {
            return Ok(None);
        }

        let _ = self.flush_frame_encoder();
        let mut compute =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika Windows D3D11 NV12 -> RGBA"),
                });
        let output = self.encode_nv12_texture_to_rgba(
            &mut compute,
            Nv12TextureInput {
                y_view: &shared.y_view,
                uv_view: &shared.uv_view,
                uv_size: [shared.size[0].div_ceil(2), shared.size[1].div_ceil(2)],
                crop_origin: [0, 0],
                width: orig.width(),
                height: orig.height(),
                color,
                p010: false,
            },
        )?;
        let state = SubmissionState::pending();
        if let Some(vk_image) = shared.vk_image {
            let acquire = vk_external::encode_external_barriers(
                &device,
                &[vk_image],
                true,
                vk::ImageLayout::GENERAL,
                "Ika Windows D3D11 Vulkan acquire",
            )?;
            let release = vk_external::encode_external_barriers(
                &device,
                &[vk_image],
                false,
                vk::ImageLayout::GENERAL,
                "Ika Windows D3D11 Vulkan release",
            )?;
            state.attach_submit(
                &self.device,
                [acquire, compute.finish(), release],
                (output.clone(), source.clone(), shared),
            );
        } else {
            state.attach_submit(
                &self.device,
                Some(compute.finish()),
                (output.clone(), source.clone(), shared),
            );
        }
        self.reset_uniform_cursor();
        shrimply_profiling::increment("Video transfer / D3D11 shared handle to wgpu");
        Ok(Some((
            output,
            Submission::from_state(self.device.clone(), state),
        )))
    }
}
