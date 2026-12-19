//! Bridge Android MediaCodec AHardwareBuffer surfaces directly into wgpu
//! textures sampled by Slang-compiled WGSL compute kernels:
//! - Direct `wgpu::TextureFormat::NV12` (`video_nv12_texture_to_rgba`) when
//!   Vulkan maps the buffer to `VK_FORMAT_G8_B8R8_2PLANE_420_UNORM`.
//! - Patched `wgpu` external YCbCr path (`video_external_rgba`) backed by
//!   `VkSamplerYcbcrConversion` + `VkExternalFormatANDROID` + immutable
//!   combined image sampler when the driver uses an opaque external format
//!   (Qualcomm Adreno, ARM Mali, PowerVR).
use crate::{
    Buffer, Renderer, Submission, SubmissionState,
    device::{Device, checked_rgba_bytes},
    renderer::{BindingKind, KERNELS, KernelEntry, video_surface::Nv12TextureInput},
};
use ash::vk;
use ffmpeg_next::{color, frame::Video as FfmpegVideo};
use ika_compositing::wgpu_util;
use ndk::{
    hardware_buffer::{HardwareBuffer, HardwareBufferDesc, HardwareBufferUsage},
    hardware_buffer_format::HardwareBufferFormat,
};
use shrimply_visual_frame::{VideoFrame, android::AndroidFramePool, math::video_color};
use std::{
    collections::{HashMap, VecDeque},
    num::NonZeroU64,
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
    format_features: vk::FormatFeatureFlags,
    components: vk::ComponentMapping,
    suggested_ycbcr_model: vk::SamplerYcbcrModelConversion,
    suggested_ycbcr_range: vk::SamplerYcbcrRange,
    suggested_x_chroma_offset: vk::ChromaLocation,
    suggested_y_chroma_offset: vk::ChromaLocation,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ExternalConversionKey {
    external_format: u64,
    model: i32,
    range: i32,
    x_offset: i32,
    y_offset: i32,
    components: [i32; 4],
    sample_filter: i32,
    chroma_filter: i32,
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
            format_features: format.format_features,
            components: format.sampler_ycbcr_conversion_components,
            suggested_ycbcr_model: format.suggested_ycbcr_model,
            suggested_ycbcr_range: format.suggested_ycbcr_range,
            suggested_x_chroma_offset: format.suggested_x_chroma_offset,
            suggested_y_chroma_offset: format.suggested_y_chroma_offset,
        })
    })
}

fn supports_ycbcr_conversion(device: &Device) -> bool {
    with_vk(device, |hal| Ok(hal.supports_sampler_ycbcr_conversion())).unwrap_or(false)
}

fn supports_android_hardware_surface(device: &Device) -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let has_ahb = with_vk(device, |hal| {
            Ok(hal
                .enabled_device_extensions()
                .contains(&ash::android::external_memory_android_hardware_buffer::NAME))
        })
        .unwrap_or(false);
        if !has_ahb {
            tracing::info!(
                "Vulkan device lacks VK_ANDROID_external_memory_android_hardware_buffer; \
                 using MediaCodec NV12 with wgpu texture upload"
            );
            return false;
        }
        if supports_ycbcr_conversion(device) {
            tracing::info!(
                "Android wgpu Vulkan YCbCr external-format bridge enabled for MediaCodec surfaces"
            );
            return true;
        }
        if !device
            .device
            .features()
            .contains(wgpu::Features::TEXTURE_FORMAT_NV12)
        {
            tracing::info!(
                "Vulkan device lacks YCbCr conversion and TEXTURE_FORMAT_NV12; \
                 using MediaCodec NV12 with wgpu texture upload"
            );
            return false;
        }
        let Ok(probe) = HardwareBuffer::allocate(HardwareBufferDesc {
            width: 64,
            height: 64,
            layers: 1,
            format: HardwareBufferFormat::Y8Cb8Cr8_420,
            usage: HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            stride: 0,
        }) else {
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
                    "Android AHardwareBuffer uses opaque external format without YCbCr conversion; \
                     using MediaCodec NV12 with wgpu texture upload"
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

/// Build an Android MediaCodec surface-backed decoder backend when wgpu's
/// Vulkan backend can sample HardwareBuffer surfaces directly.
pub fn decoder_backend(maximum_images: u32) -> Result<ika_video::DecoderBackend, String> {
    let device = Device::get()?;
    if !supports_android_hardware_surface(&device) {
        return Ok(ika_video::DecoderBackend::Automatic);
    }
    let private_format = supports_ycbcr_conversion(&device);
    Ok(ika_video::DecoderBackend::Android(Arc::new(
        move |parameters| {
            let native = unsafe { &*parameters.as_ptr() };
            let width = u32::try_from(native.width).map_err(|_| "Invalid decoder width")?;
            let height = u32::try_from(native.height).map_err(|_| "Invalid decoder height")?;
            let device = device.clone();
            AndroidFramePool::new(
                width,
                height,
                maximum_images,
                private_format,
                move |buffer| {
                    hardware_buffer_properties(&device, buffer).map(|props| props.allocation_size)
                },
            )
        },
    )))
}

fn select_ycbcr_model(
    frame: &FfmpegVideo,
    props: &AhbProperties,
) -> vk::SamplerYcbcrModelConversion {
    if props.suggested_ycbcr_model == vk::SamplerYcbcrModelConversion::RGB_IDENTITY {
        return vk::SamplerYcbcrModelConversion::RGB_IDENTITY;
    }
    match frame.color_space() {
        color::Space::BT709 => vk::SamplerYcbcrModelConversion::YCBCR_709,
        color::Space::BT470BG | color::Space::SMPTE170M => {
            vk::SamplerYcbcrModelConversion::YCBCR_601
        }
        color::Space::BT2020NCL | color::Space::BT2020CL => {
            vk::SamplerYcbcrModelConversion::YCBCR_2020
        }
        _ => match props.suggested_ycbcr_model {
            vk::SamplerYcbcrModelConversion::YCBCR_601
            | vk::SamplerYcbcrModelConversion::YCBCR_709
            | vk::SamplerYcbcrModelConversion::YCBCR_2020 => props.suggested_ycbcr_model,
            _ if frame.width() >= 1280 || frame.height() >= 720 => {
                vk::SamplerYcbcrModelConversion::YCBCR_709
            }
            _ => vk::SamplerYcbcrModelConversion::YCBCR_601,
        },
    }
}

fn select_ycbcr_range(frame: &FfmpegVideo, props: &AhbProperties) -> vk::SamplerYcbcrRange {
    match frame.color_range() {
        color::Range::JPEG => vk::SamplerYcbcrRange::ITU_FULL,
        color::Range::MPEG => vk::SamplerYcbcrRange::ITU_NARROW,
        _ => props.suggested_ycbcr_range,
    }
}

fn external_conversion_key(
    frame: &FfmpegVideo,
    props: &AhbProperties,
) -> (
    ExternalConversionKey,
    vk::SamplerYcbcrModelConversion,
    vk::SamplerYcbcrRange,
    vk::Filter,
    vk::Filter,
) {
    let model = select_ycbcr_model(frame, props);
    let range = select_ycbcr_range(frame, props);
    let chroma_filter = if props
        .format_features
        .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_YCBCR_CONVERSION_LINEAR_FILTER)
    {
        vk::Filter::LINEAR
    } else {
        vk::Filter::NEAREST
    };
    let sample_filter = if !props.format_features.contains(
        vk::FormatFeatureFlags::SAMPLED_IMAGE_YCBCR_CONVERSION_SEPARATE_RECONSTRUCTION_FILTER,
    ) {
        // VUID-VkSamplerCreateInfo-minFilter-01645: without separate reconstruction
        // filter support, minFilter and magFilter must equal chromaFilter.
        chroma_filter
    } else if props
        .format_features
        .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR)
    {
        vk::Filter::LINEAR
    } else {
        vk::Filter::NEAREST
    };
    let key = ExternalConversionKey {
        external_format: props.external_format,
        model: model.as_raw(),
        range: range.as_raw(),
        x_offset: props.suggested_x_chroma_offset.as_raw(),
        y_offset: props.suggested_y_chroma_offset.as_raw(),
        components: [
            props.components.r.as_raw(),
            props.components.g.as_raw(),
            props.components.b.as_raw(),
            props.components.a.as_raw(),
        ],
        sample_filter: sample_filter.as_raw(),
        chroma_filter: chroma_filter.as_raw(),
    };
    (key, model, range, sample_filter, chroma_filter)
}

fn allocate_and_bind_ahb_memory(
    hal: &wgpu::hal::vulkan::Device,
    image: vk::Image,
    buffer: &HardwareBuffer,
    properties: &AhbProperties,
) -> Result<vk::DeviceMemory, String> {
    let instance = hal.shared_instance().raw_instance();
    let physical = hal.raw_physical_device();
    let raw = hal.raw_device();
    let mem_props = unsafe { instance.get_physical_device_memory_properties(physical) };
    let memory_type = (0..mem_props.memory_type_count)
        .find(|&i| properties.memory_type_bits & (1 << i) != 0)
        .ok_or_else(|| "Decoder image has no compatible Vulkan memory type".to_string())?;
    let mut hardware =
        vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(buffer.as_ptr().cast());
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let alloc = vk::MemoryAllocateInfo::default()
        .allocation_size(properties.allocation_size)
        .memory_type_index(memory_type)
        .push_next(&mut hardware)
        .push_next(&mut dedicated);
    let memory = unsafe { raw.allocate_memory(&alloc, None) }
        .map_err(|e| format!("Bind Android HardwareBuffer memory: {e:?}"))?;
    if let Err(e) = unsafe { raw.bind_image_memory(image, memory, 0) } {
        unsafe { raw.free_memory(memory, None) };
        return Err(format!("Bind Android HardwareBuffer image memory: {e:?}"));
    }
    Ok(memory)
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
                vk::ImageLayout::UNDEFINED,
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
                    .ok_or("Missing Vulkan command buffer for Android AHB ownership barrier")?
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

// Field drop order is significant: `pipeline` and `bind_group_layout` must drop
// before `sampler` (which owns the immutable `VkSampler` + `VkSamplerYcbcrConversion`).
struct ExternalPipeline {
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    conversion: vk::SamplerYcbcrConversion,
    kernel: &'static KernelEntry,
    source_binding: u32,
    sampler_binding: u32,
    output_binding: u32,
}

impl ExternalPipeline {
    fn new(
        device: &Device,
        props: &AhbProperties,
        model: vk::SamplerYcbcrModelConversion,
        range: vk::SamplerYcbcrRange,
        sample_filter: vk::Filter,
        chroma_filter: vk::Filter,
    ) -> Result<Self, String> {
        let kernel = KERNELS
            .iter()
            .find(|k| k.name == "video_external_rgba")
            .ok_or("Missing Slang compute kernel video_external_rgba")?;

        let filter_mode = if sample_filter == vk::Filter::LINEAR {
            wgpu::FilterMode::Linear
        } else {
            wgpu::FilterMode::Nearest
        };
        let sampler_desc = wgpu::SamplerDescriptor {
            label: Some("Ika Android AHB YCbCr sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: filter_mode,
            min_filter: filter_mode,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        };
        let (hal_sampler, conversion) = with_vk(device, |hal| {
            let s = unsafe {
                hal.create_external_ycbcr_sampler(
                    props.external_format,
                    model,
                    range,
                    props.components,
                    props.suggested_x_chroma_offset,
                    props.suggested_y_chroma_offset,
                    sample_filter,
                    chroma_filter,
                )
            }
            .map_err(|e| format!("Create wgpu external YCbCr sampler: {e:?}"))?;
            let conversion = s
                .ycbcr_conversion()
                .ok_or("External YCbCr sampler missing conversion handle")?;
            Ok((s, conversion))
        })?;
        let sampler = unsafe {
            device
                .device
                .create_sampler_from_hal::<Vulkan>(hal_sampler, &sampler_desc)
        };

        let mut entries = Vec::with_capacity(kernel.bindings.len() + 1);
        let mut source_binding = None;
        let mut sampler_binding = None;
        let mut output_binding = None;
        if let Some(u_binding) = kernel.uniform_binding {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: u_binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(kernel.uniform_size as u64),
                },
                count: None,
            });
        }
        let filterable = sample_filter == vk::Filter::LINEAR;
        for spec in kernel.bindings {
            let ty = match spec.kind {
                BindingKind::Texture2d => {
                    if spec.name == "source" {
                        source_binding = Some(spec.binding);
                    }
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    }
                }
                BindingKind::Sampler => {
                    if spec.name == "source_sampler" {
                        sampler_binding = Some(spec.binding);
                    }
                    wgpu::BindingType::Sampler(if filterable {
                        wgpu::SamplerBindingType::Filtering
                    } else {
                        wgpu::SamplerBindingType::NonFiltering
                    })
                }
                BindingKind::StorageBuffer { read_only } => {
                    if spec.name == "output" {
                        output_binding = Some(spec.binding);
                    }
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    }
                }
                _ => {
                    return Err(format!(
                        "Unsupported binding kind {:?} in video_external_rgba",
                        spec.kind
                    ));
                }
            };
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: spec.binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty,
                count: None,
            });
        }
        entries.sort_by_key(|e| e.binding);
        let source_binding = source_binding.ok_or("Missing source binding")?;
        let sampler_binding = sampler_binding.ok_or("Missing source_sampler binding")?;
        let output_binding = output_binding.ok_or("Missing output binding")?;

        let bgl_desc = wgpu::BindGroupLayoutDescriptor {
            label: Some("Ika Android AHB YCbCr BGL"),
            entries: &entries,
        };
        let hal_bgl = with_vk(device, |hal| {
            let hal_sampler_ref = unsafe { sampler.as_hal::<Vulkan>() }
                .ok_or("External YCbCr sampler is not backed by Vulkan")?;
            let hal_desc = wgpu::hal::BindGroupLayoutDescriptor {
                label: bgl_desc.label,
                flags: wgpu::hal::BindGroupLayoutFlags::empty(),
                entries: &entries,
            };
            unsafe {
                hal.create_bind_group_layout_with_immutable_samplers(
                    &hal_desc,
                    &[(source_binding, sampler_binding, hal_sampler_ref)],
                )
            }
            .map_err(|e| format!("Create wgpu immutable YCbCr bind group layout: {e:?}"))
        })?;
        let bind_group_layout = unsafe {
            device
                .device
                .create_bind_group_layout_from_hal::<Vulkan>(hal_bgl, &bgl_desc)
        };

        let pipeline_layout =
            device
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("Ika Android AHB YCbCr PL"),
                    bind_group_layouts: &[Some(&bind_group_layout)],
                    immediate_size: 0,
                });
        let module = wgpu_util::wgsl_module(&device.device, kernel.name, kernel.wgsl);
        let pipeline = device
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Ika Android AHB YCbCr pipeline"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(kernel.name),
                compilation_options: Default::default(),
                cache: wgpu_util::pipeline_cache(&device.device).as_ref(),
            });

        Ok(Self {
            pipeline,
            bind_group_layout,
            sampler,
            conversion,
            kernel,
            source_binding,
            sampler_binding,
            output_binding,
        })
    }
}

// Field drop order is significant: `view` and `_texture` drop before `_pipeline`
// (which owns `VkSamplerYcbcrConversion`).
struct ImportedExternalTexture {
    view: wgpu::TextureView,
    _texture: wgpu::Texture,
    _pipeline: Arc<ExternalPipeline>,
    raw_image: vk::Image,
    size: [u32; 2],
    bytes: u64,
}

struct ImportedNv12Texture {
    y_view: wgpu::TextureView,
    uv_view: wgpu::TextureView,
    _texture: wgpu::Texture,
    raw_image: vk::Image,
    size: [u32; 2],
    bytes: u64,
}

#[derive(Default)]
pub(crate) struct Importer {
    nv12_images: VecDeque<(u64, Arc<ImportedNv12Texture>)>,
    external_images: VecDeque<((u64, ExternalConversionKey), Arc<ImportedExternalTexture>)>,
    pipelines: HashMap<ExternalConversionKey, Arc<ExternalPipeline>>,
}

fn lru_get<K: Eq, V>(cache: &mut VecDeque<(K, Arc<V>)>, key: &K) -> Option<Arc<V>> {
    let index = cache.iter().position(|(cached, _)| cached == key)?;
    let entry = cache.remove(index).expect("cached Android texture");
    let value = entry.1.clone();
    cache.push_back(entry);
    shrimply_profiling::increment("Vulkan rendering / Hardware allocations reused");
    Some(value)
}

fn lru_insert<K, V>(
    cache: &mut VecDeque<(K, Arc<V>)>,
    key: K,
    value: Arc<V>,
    incoming_bytes: u64,
    bytes: impl Fn(&V) -> u64,
) {
    let mut retained: u64 = cache.iter().map(|(_, v)| bytes(v)).sum();
    while !cache.is_empty()
        && (cache.len() >= MAX_CACHED_IMAGES
            || retained.saturating_add(incoming_bytes) > MAX_CACHED_BYTES)
    {
        retained -= bytes(&cache.pop_front().expect("cached image").1);
    }
    if incoming_bytes <= MAX_CACHED_BYTES {
        cache.push_back((key, value));
    }
}

fn import_ahb_texture(
    device: &Arc<Device>,
    buffer: &HardwareBuffer,
    properties: &AhbProperties,
    label: &str,
    wgpu_format: wgpu::TextureFormat,
    vk_format: vk::Format,
    vk_flags: vk::ImageCreateFlags,
    external_ycbcr: Option<(u64, vk::SamplerYcbcrConversion)>,
) -> Result<(vk::Image, wgpu::Texture, [u32; 2]), String> {
    let _measurement = shrimply_profiling::measure("Vulkan rendering / Import hardware allocation");
    let description = buffer.describe();
    let extent = wgpu::Extent3d {
        width: description.width,
        height: description.height,
        depth_or_array_layers: 1,
    };
    let wgpu_desc = wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu_format,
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
        format: wgpu_format,
        usage: wgpu::TextureUses::RESOURCE,
        memory_flags: wgpu::hal::MemoryFlags::empty(),
        view_formats: Vec::new(),
        texture_binding_view_dimension: None,
    };

    let (raw_image, hal_texture) = with_vk(device, |hal| {
        let raw = hal.raw_device();
        let mut ext_mem = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let mut ext_fmt = external_ycbcr
            .map(|(fmt, _)| vk::ExternalFormatANDROID::default().external_format(fmt));
        let mut img_info = vk::ImageCreateInfo::default()
            .flags(vk_flags)
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk_format)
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
            .push_next(&mut ext_mem);
        if let Some(ref mut ext_fmt) = ext_fmt {
            img_info = img_info.push_next(ext_fmt);
        }
        let image = unsafe { raw.create_image(&img_info, None) }
            .map_err(|e| format!("Import {label} image: {e:?}"))?;
        let memory = match allocate_and_bind_ahb_memory(hal, image, buffer, properties) {
            Ok(m) => m,
            Err(e) => {
                unsafe { raw.destroy_image(image, None) };
                return Err(e);
            }
        };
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
            if let Some((_, conversion)) = external_ycbcr {
                hal.texture_from_raw_external_ycbcr(
                    image,
                    &hal_desc,
                    conversion,
                    Some(drop_cb),
                    wgpu::hal::vulkan::TextureMemory::External,
                )
            } else {
                hal.texture_from_raw(
                    image,
                    &hal_desc,
                    Some(drop_cb),
                    wgpu::hal::vulkan::TextureMemory::External,
                )
            }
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
    shrimply_profiling::increment("Vulkan rendering / Hardware allocations imported");
    Ok((raw_image, texture, [description.width, description.height]))
}

impl Importer {
    pub(crate) fn clear(&mut self) {
        self.nv12_images.clear();
        self.external_images.clear();
        self.pipelines.clear();
    }

    fn import_nv12(
        &mut self,
        device: &Arc<Device>,
        buffer: &HardwareBuffer,
        id: u64,
        properties: &AhbProperties,
    ) -> Result<Arc<ImportedNv12Texture>, String> {
        if let Some(imported) = lru_get(&mut self.nv12_images, &id) {
            return Ok(imported);
        }
        let (raw_image, texture, size) = import_ahb_texture(
            device,
            buffer,
            properties,
            "Ika Android AHB NV12",
            wgpu::TextureFormat::NV12,
            vk::Format::G8_B8R8_2PLANE_420_UNORM,
            vk::ImageCreateFlags::MUTABLE_FORMAT | vk::ImageCreateFlags::EXTENDED_USAGE,
            None,
        )?;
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
        let imported = Arc::new(ImportedNv12Texture {
            y_view,
            uv_view,
            _texture: texture,
            raw_image,
            size,
            bytes: properties.allocation_size,
        });
        lru_insert(
            &mut self.nv12_images,
            id,
            imported.clone(),
            imported.bytes,
            |i| i.bytes,
        );
        Ok(imported)
    }

    fn import_external(
        &mut self,
        device: &Arc<Device>,
        buffer: &HardwareBuffer,
        frame: &FfmpegVideo,
        id: u64,
        properties: &AhbProperties,
    ) -> Result<(Arc<ExternalPipeline>, Arc<ImportedExternalTexture>), String> {
        let (conv_key, model, range, sample_filter, chroma_filter) =
            external_conversion_key(frame, properties);
        let pipeline = if let Some(existing) = self.pipelines.get(&conv_key) {
            existing.clone()
        } else {
            let created = Arc::new(ExternalPipeline::new(
                device,
                properties,
                model,
                range,
                sample_filter,
                chroma_filter,
            )?);
            self.pipelines.insert(conv_key, created.clone());
            created
        };

        let cache_key = (id, conv_key);
        if let Some(imported) = lru_get(&mut self.external_images, &cache_key) {
            return Ok((pipeline, imported));
        }
        let (raw_image, texture, size) = import_ahb_texture(
            device,
            buffer,
            properties,
            "Ika Android AHB YCbCr",
            wgpu::TextureFormat::Rgba8Unorm,
            vk::Format::UNDEFINED,
            vk::ImageCreateFlags::empty(),
            Some((properties.external_format, pipeline.conversion)),
        )?;
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Ika Android AHB YCbCr view"),
            ..Default::default()
        });
        let imported = Arc::new(ImportedExternalTexture {
            view,
            _texture: texture,
            _pipeline: pipeline.clone(),
            raw_image,
            size,
            bytes: properties.allocation_size,
        });
        lru_insert(
            &mut self.external_images,
            cache_key,
            imported.clone(),
            imported.bytes,
            |i| i.bytes,
        );
        Ok((pipeline, imported))
    }
}

fn validate_crop(
    crop: [i32; 4],
    width: u32,
    height: u32,
    buffer_size: [u32; 2],
) -> Result<[u32; 2], String> {
    if crop[0] >= 0
        && crop[1] >= 0
        && crop[2] > crop[0]
        && crop[3] > crop[1]
        && (crop[2] as u32) <= buffer_size[0]
        && (crop[3] as u32) <= buffer_size[1]
        && (crop[0] as u32)
            .checked_add(width)
            .is_some_and(|end| end <= buffer_size[0])
        && (crop[1] as u32)
            .checked_add(height)
            .is_some_and(|end| end <= buffer_size[1])
    {
        Ok([crop[0] as u32, crop[1] as u32])
    } else {
        Err("Hardware image crop lies outside its hardware buffer".into())
    }
}

impl Renderer {
    fn submit_android_import<K: Send + Sync + 'static>(
        &mut self,
        device: &Device,
        raw_image: vk::Image,
        label: &str,
        keepalive: K,
        encode: impl FnOnce(&mut Self, &mut wgpu::CommandEncoder) -> Result<Buffer, String>,
    ) -> Result<(Buffer, Submission), String> {
        let _ = self.flush_frame_encoder();
        let acquire = encode_queue_ownership_barrier(device, raw_image, true)?;
        let mut compute = self
            .device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        let output = encode(self, &mut compute)?;
        let release = encode_queue_ownership_barrier(device, raw_image, false)?;
        let state = SubmissionState::pending();
        state.attach_submit(
            &self.device,
            [acquire, compute.finish(), release],
            (output.clone(), keepalive),
        );
        self.reset_uniform_cursor();
        Ok((output, Submission::from_state(self.device.clone(), state)))
    }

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
        let crop = native
            .crop_rect()
            .unwrap_or([0, 0, width as i32, height as i32]);
        let buffer = native.buffer();
        let id = buffer
            .id()
            .map_err(|e| format!("Identify decoder allocation: {e}"))?;
        let device = self.device.clone();
        let properties = hardware_buffer_properties(&device, buffer)?;

        if properties.format == vk::Format::G8_B8R8_2PLANE_420_UNORM
            && device
                .device
                .features()
                .contains(wgpu::Features::TEXTURE_FORMAT_NV12)
        {
            let color = video_color(frame)?;
            let imported = self
                .android_images
                .import_nv12(&device, buffer, id, &properties)?;
            let crop_origin = validate_crop(crop, width, height, imported.size)?;
            let result = self.submit_android_import(
                &device,
                imported.raw_image,
                "Ika Android AHB NV12 -> RGBA",
                (source.clone(), imported.clone()),
                |renderer, compute| {
                    renderer.encode_nv12_texture_to_rgba(
                        compute,
                        Nv12TextureInput {
                            y_view: &imported.y_view,
                            uv_view: &imported.uv_view,
                            uv_size: [imported.size[0].div_ceil(2), imported.size[1].div_ceil(2)],
                            crop_origin,
                            width,
                            height,
                            color,
                        },
                    )
                },
            )?;
            shrimply_profiling::increment("Video transfer / Android HardwareBuffer to wgpu NV12");
            return Ok(result);
        }

        if properties.format != vk::Format::UNDEFINED
            || properties.external_format == 0
            || !supports_ycbcr_conversion(&device)
        {
            return Err(format!(
                "Unsupported Android hardware buffer format {:?} (external {:#x})",
                properties.format, properties.external_format
            ));
        }

        let (pipeline, imported) =
            self.android_images
                .import_external(&device, buffer, frame, id, &properties)?;
        let crop_origin = validate_crop(crop, width, height, imported.size)?;
        let mut args = self.arguments("video_external_rgba")?;
        args.set_val("crop_origin", crop_origin)?
            .set_val(
                "buffer_size",
                [imported.size[0] as f32, imported.size[1] as f32],
            )?
            .set_val("width", width)?
            .set_val("height", height)?;
        let result = self.submit_android_import(
            &device,
            imported.raw_image,
            "Ika Android AHB YCbCr -> RGBA",
            (source.clone(), imported.clone()),
            |renderer, compute| {
                let output =
                    renderer.allocate(checked_rgba_bytes(width, height, "Video frame")?)?;
                let (uniform_buf, _, uniform_offset) = renderer.upload_uniform(&args.uniform_bytes);
                let mut bg_entries = Vec::with_capacity(4);
                if let Some(u_binding) = pipeline.kernel.uniform_binding {
                    bg_entries.push(wgpu_util::bg_entry(
                        u_binding,
                        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &uniform_buf,
                            offset: uniform_offset,
                            size: NonZeroU64::new(pipeline.kernel.uniform_size as u64),
                        }),
                    ));
                }
                bg_entries.push(wgpu_util::bg_tex(pipeline.source_binding, &imported.view));
                bg_entries.push(wgpu_util::bg_sampler(
                    pipeline.sampler_binding,
                    &pipeline.sampler,
                ));
                bg_entries.push(wgpu_util::bg_buf(pipeline.output_binding, output.raw()));
                let bind_group = wgpu_util::bind_group(
                    &renderer.device.device,
                    "Ika Android AHB YCbCr BG",
                    &pipeline.bind_group_layout,
                    &bg_entries,
                );
                let mut pass = compute.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Ika Android AHB YCbCr -> RGBA"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pipeline.pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups(
                    width.div_ceil(pipeline.kernel.workgroup[0]),
                    height.div_ceil(pipeline.kernel.workgroup[1]),
                    1,
                );
                Ok(output)
            },
        )?;
        shrimply_profiling::increment("Video transfer / Android HardwareBuffer YCbCr to wgpu");
        Ok(result)
    }
}
