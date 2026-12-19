//! Bridge Android MediaCodec AHardwareBuffer surfaces directly into wgpu NV12
//! textures (zero SPIR-V, sampled by the shared WGSL NV12 compute pipeline).
use crate::{
    Buffer, Renderer, Submission, SubmissionState, device::Device,
    renderer::video_surface::Nv12TextureInput,
};
use ash::vk;
use ndk::{
    hardware_buffer::{HardwareBuffer, HardwareBufferDesc, HardwareBufferUsage},
    hardware_buffer_format::HardwareBufferFormat,
};
use shrimply_visual_frame::{VideoFrame, android::AndroidFramePool, math::video_color};
use std::{
    collections::VecDeque,
    sync::{Arc, OnceLock},
};
use wgpu::hal::api::Vulkan;

const MAX_CACHED_IMAGES: usize = 16;
const MAX_CACHED_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy)]
struct AhbProperties {
    allocation_size: u64,
    memory_type_bits: u32,
    format: vk::Format,
    external_format: u64,
}

fn with_vk<T>(
    device: &Device,
    f: impl FnOnce(&wgpu::hal::vulkan::Device) -> Result<T, String>,
) -> Result<T, String> {
    let hal = unsafe { device.device.as_hal::<Vulkan>() }
        .ok_or_else(|| "Renderer is not using Vulkan".to_string())?;
    f(&hal)
}

fn hardware_buffer_properties(
    device: &Device,
    buffer: &HardwareBuffer,
) -> Result<AhbProperties, String> {
    with_vk(device, |hal| {
        let ext = ash::android::external_memory_android_hardware_buffer::Device::new(
            hal.shared_instance().raw_instance(),
            hal.raw_device(),
        );
        let mut format = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
        let mut props =
            vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format);
        unsafe { ext.get_android_hardware_buffer_properties(buffer.as_ptr().cast(), &mut props) }
            .map_err(|e| format!("Query Android hardware buffer properties: {e:?}"))?;
        Ok(AhbProperties {
            allocation_size: props.allocation_size,
            memory_type_bits: props.memory_type_bits,
            format: format.format,
            external_format: format.external_format,
        })
    })
}

fn supports_direct_wgpu_nv12_ahb(device: &Device) -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        if !device
            .device
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_NV12)
        {
            tracing::info!(
                "wgpu adapter does not expose TEXTURE_FORMAT_NV12; \
                 using MediaCodec NV12 with wgpu texture upload"
            );
            return false;
        }
        let has_ext = with_vk(device, |hal| {
            Ok(hal
                .enabled_device_extensions()
                .contains(&ash::android::external_memory_android_hardware_buffer::NAME))
        })
        .unwrap_or(false);
        if !has_ext {
            tracing::info!(
                "Vulkan device lacks VK_ANDROID_external_memory_android_hardware_buffer; \
                 using MediaCodec NV12 with wgpu texture upload"
            );
            return false;
        }
        let probe = HardwareBuffer::allocate(HardwareBufferDesc {
            width: 64,
            height: 64,
            layers: 1,
            format: HardwareBufferFormat::Y8Cb8Cr8_420,
            usage: HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            stride: 0,
        });
        let Ok(probe) = probe else {
            tracing::info!("Could not allocate probe YUV420 AHardwareBuffer");
            return false;
        };
        match hardware_buffer_properties(device, &probe) {
            Ok(props) if props.format == vk::Format::G8_B8R8_2PLANE_420_UNORM => {
                tracing::info!(
                    "Android AHardwareBuffer YUV420 maps directly to wgpu TextureFormat::NV12"
                );
                true
            }
            Ok(props) => {
                tracing::info!(
                    vk_format = ?props.format,
                    external_format = props.external_format,
                    "Android AHardwareBuffer YUV420 uses opaque external format; \
                     using MediaCodec NV12 with wgpu texture sampling"
                );
                false
            }
            Err(error) => {
                tracing::warn!(%error, "Probe AHardwareBuffer properties failed");
                false
            }
        }
    })
}

/// Build an Android MediaCodec surface-backed decoder backend when the Vulkan
/// driver maps AHardwareBuffer YUV420 directly to wgpu's `TextureFormat::NV12`.
pub fn decoder_backend(maximum_images: u32) -> Result<ika_video::DecoderBackend, String> {
    let device = Device::get()?;
    if !supports_direct_wgpu_nv12_ahb(&device) {
        return Ok(ika_video::DecoderBackend::Automatic);
    }
    Ok(ika_video::DecoderBackend::Android(Arc::new(
        move |parameters| {
            let native = unsafe { &*parameters.as_ptr() };
            let width = u32::try_from(native.width).map_err(|_| "Invalid decoder width")?;
            let height = u32::try_from(native.height).map_err(|_| "Invalid decoder height")?;
            let device = device.clone();
            AndroidFramePool::new(width, height, maximum_images, move |buffer| {
                hardware_buffer_properties(&device, buffer).map(|props| props.allocation_size)
            })
        },
    )))
}

struct ImportedTexture {
    _texture: wgpu::Texture,
    y_view: wgpu::TextureView,
    uv_view: wgpu::TextureView,
    raw_image: vk::Image,
    size: [u32; 2],
    bytes: u64,
}

#[derive(Default)]
pub(crate) struct Importer {
    images: VecDeque<(u64, Arc<ImportedTexture>)>,
}

impl Importer {
    pub(crate) fn clear(&mut self) {
        self.images.clear();
    }

    fn import_nv12(
        &mut self,
        device: &Arc<Device>,
        buffer: &HardwareBuffer,
    ) -> Result<Arc<ImportedTexture>, String> {
        let id = buffer
            .id()
            .map_err(|e| format!("Identify decoder allocation: {e}"))?;
        if let Some(index) = self.images.iter().position(|(key, _)| *key == id) {
            let entry = self.images.remove(index).expect("cached Android texture");
            let imported = entry.1.clone();
            self.images.push_back(entry);
            shrimply_profiling::increment("Vulkan rendering / Hardware allocations reused");
            return Ok(imported);
        }
        let _measurement =
            shrimply_profiling::measure("Vulkan rendering / Import hardware allocation");
        let description = buffer.describe();
        let properties = hardware_buffer_properties(device, buffer)?;
        if properties.format != vk::Format::G8_B8R8_2PLANE_420_UNORM {
            return Err(format!(
                "Android hardware buffer format {:?} (external {:#x}) is not directly importable as wgpu NV12",
                properties.format, properties.external_format
            ));
        }

        let extent = wgpu::Extent3d {
            width: description.width,
            height: description.height,
            depth_or_array_layers: 1,
        };
        let wgpu_desc = wgpu::TextureDescriptor {
            label: Some("Ika Android AHB NV12"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::NV12,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let hal_desc = wgpu::hal::TextureDescriptor {
            label: wgpu_desc.label,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::NV12,
            usage: wgpu::TextureUses::RESOURCE,
            memory_flags: wgpu::hal::MemoryFlags::empty(),
            view_formats: Vec::new(),
            texture_binding_view_dimension: None,
        };

        let (raw_image, hal_texture) = with_vk(device, |hal| {
            let instance = hal.shared_instance().raw_instance();
            let physical = hal.raw_physical_device();
            let raw = hal.raw_device();
            let mut external = vk::ExternalMemoryImageCreateInfo::default()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
            let info = vk::ImageCreateInfo::default()
                .flags(vk::ImageCreateFlags::MUTABLE_FORMAT | vk::ImageCreateFlags::EXTENDED_USAGE)
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk::Format::G8_B8R8_2PLANE_420_UNORM)
                .extent(vk::Extent3D {
                    width: description.width,
                    height: description.height,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::SAMPLED)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .push_next(&mut external);
            let image = unsafe { raw.create_image(&info, None) }
                .map_err(|e| format!("Import Android NV12 image: {e:?}"))?;

            let mem_props = unsafe { instance.get_physical_device_memory_properties(physical) };
            let memory_type = (0..mem_props.memory_type_count)
                .find(|&i| properties.memory_type_bits & (1 << i) != 0)
                .ok_or_else(|| {
                    unsafe { raw.destroy_image(image, None) };
                    "Decoder image has no compatible Vulkan memory type".to_string()
                })?;
            let mut hardware = vk::ImportAndroidHardwareBufferInfoANDROID::default()
                .buffer(buffer.as_ptr().cast());
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(properties.allocation_size)
                .memory_type_index(memory_type)
                .push_next(&mut hardware)
                .push_next(&mut dedicated);
            let memory = unsafe { raw.allocate_memory(&alloc, None) }.map_err(|e| {
                unsafe { raw.destroy_image(image, None) };
                format!("Bind Android NV12 memory: {e:?}")
            })?;
            if let Err(e) = unsafe { raw.bind_image_memory(image, memory, 0) } {
                unsafe {
                    raw.free_memory(memory, None);
                    raw.destroy_image(image, None);
                }
                return Err(format!("Bind Android NV12 image memory: {e:?}"));
            }

            let drop_device = device.clone();
            let drop_cb: wgpu::hal::DropCallback = Box::new(move || {
                let _ = with_vk(&drop_device, |hal| {
                    let raw = hal.raw_device();
                    unsafe {
                        raw.destroy_image(image, None);
                        raw.free_memory(memory, None);
                    }
                    Ok(())
                });
            });
            let hal_tex = unsafe {
                hal.texture_from_raw(
                    image,
                    &hal_desc,
                    Some(drop_cb),
                    wgpu::hal::vulkan::TextureMemory::External,
                )
            };
            Ok((image, hal_tex))
        })?;

        let texture = unsafe {
            device.device.create_texture_from_hal::<Vulkan>(
                hal_texture,
                &wgpu_desc,
                wgpu::TextureUses::RESOURCE,
                true,
            )
        };
        let y_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Ika Android NV12 Y"),
            format: Some(wgpu::TextureFormat::R8Unorm),
            aspect: wgpu::TextureAspect::Plane0,
            ..Default::default()
        });
        let uv_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Ika Android NV12 UV"),
            format: Some(wgpu::TextureFormat::Rg8Unorm),
            aspect: wgpu::TextureAspect::Plane1,
            ..Default::default()
        });

        shrimply_profiling::increment("Vulkan rendering / Hardware allocations imported");
        let imported = Arc::new(ImportedTexture {
            _texture: texture,
            y_view,
            uv_view,
            raw_image,
            size: [description.width, description.height],
            bytes: properties.allocation_size,
        });
        let mut retained: u64 = self.images.iter().map(|(_, img)| img.bytes).sum();
        while !self.images.is_empty()
            && (self.images.len() >= MAX_CACHED_IMAGES
                || retained.saturating_add(imported.bytes) > MAX_CACHED_BYTES)
        {
            retained -= self.images.pop_front().expect("cached image").1.bytes;
        }
        if imported.bytes <= MAX_CACHED_BYTES {
            self.images.push_back((id, imported.clone()));
        }
        Ok(imported)
    }
}

fn encode_queue_ownership_barrier(
    device: &Device,
    image: vk::Image,
    acquire: bool,
) -> Result<wgpu::CommandBuffer, String> {
    let mut encoder = device
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some(if acquire {
                "Ika Android AHB acquire"
            } else {
                "Ika Android AHB release"
            }),
        });
    with_vk(device, |hal| {
        let family = hal.queue_family_index();
        let producer = if hal
            .enabled_device_extensions()
            .contains(&ash::ext::queue_family_foreign::NAME)
        {
            vk::QUEUE_FAMILY_FOREIGN_EXT
        } else {
            vk::QUEUE_FAMILY_EXTERNAL
        };
        let (
            old_layout,
            new_layout,
            src_family,
            dst_family,
            src_stage,
            dst_stage,
            src_access,
            dst_access,
        ) = if acquire {
            (
                vk::ImageLayout::GENERAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                producer,
                family,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::AccessFlags::empty(),
                vk::AccessFlags::SHADER_READ,
            )
        } else {
            (
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageLayout::GENERAL,
                family,
                producer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::empty(),
            )
        };
        let barrier = [vk::ImageMemoryBarrier::default()
            .old_layout(old_layout)
            .new_layout(new_layout)
            .src_queue_family_index(src_family)
            .dst_queue_family_index(dst_family)
            .image(image)
            .subresource_range(
                vk::ImageSubresourceRange::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .level_count(1)
                    .layer_count(1),
            )
            .src_access_mask(src_access)
            .dst_access_mask(dst_access)];
        unsafe {
            encoder.as_hal_mut::<Vulkan, _, _>(|cmd| {
                let cmd = cmd
                    .ok_or("Missing Vulkan command buffer for Android NV12 ownership barrier")?
                    .raw_handle();
                hal.raw_device().cmd_pipeline_barrier(
                    cmd,
                    src_stage,
                    dst_stage,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barrier,
                );
                Ok::<_, String>(())
            })
        }
    })?;
    Ok(encoder.finish())
}

impl Renderer {
    pub(crate) fn import_android_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<(Buffer, Submission), String> {
        let native = source
            .android()
            .ok_or("Video frame is not an acquired Android hardware image")?;
        native.wait_ready()?;
        let frame = source.native();
        let width = frame.width();
        let height = frame.height();
        let color = video_color(frame)?;
        let crop = native
            .crop_rect()
            .unwrap_or([0, 0, width as i32, height as i32]);
        let device = self.device.clone();
        let imported = self.android_images.import_nv12(&device, native.buffer())?;
        let crop_origin = if crop[0] >= 0
            && crop[1] >= 0
            && crop[2] > crop[0]
            && crop[3] > crop[1]
            && (crop[2] as u32) <= imported.size[0]
            && (crop[3] as u32) <= imported.size[1]
            && (crop[0] as u32)
                .checked_add(width)
                .is_some_and(|end| end <= imported.size[0])
            && (crop[1] as u32)
                .checked_add(height)
                .is_some_and(|end| end <= imported.size[1])
        {
            [crop[0] as u32, crop[1] as u32]
        } else {
            return Err("Hardware image crop lies outside its hardware buffer".into());
        };

        let _ = self.flush_frame_encoder();
        let acquire = encode_queue_ownership_barrier(&device, imported.raw_image, true)?;
        let mut compute =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika Android AHB NV12 -> RGBA"),
                });
        let output = self.encode_nv12_texture_to_rgba(
            &mut compute,
            Nv12TextureInput {
                y_view: &imported.y_view,
                uv_view: &imported.uv_view,
                uv_size: [imported.size[0].div_ceil(2), imported.size[1].div_ceil(2)],
                crop_origin,
                width,
                height,
                color,
            },
        )?;
        let release = encode_queue_ownership_barrier(&device, imported.raw_image, false)?;

        let state = SubmissionState::pending();
        state.attach_submit(
            &self.device,
            [acquire, compute.finish(), release],
            (output.clone(), source.clone(), imported),
        );
        self.reset_uniform_cursor();
        shrimply_profiling::increment("Video transfer / Android HardwareBuffer to wgpu NV12");
        Ok((output, Submission::from_state(self.device.clone(), state)))
    }
}
