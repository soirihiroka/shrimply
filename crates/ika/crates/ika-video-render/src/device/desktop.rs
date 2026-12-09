use super::*;
use ash::vk::Handle;
use ffmpeg_next::sys;
use std::{ffi::CStr, ptr};
#[cfg(target_os = "linux")]
use std::{ffi::CString, path::PathBuf};

#[cfg(target_os = "linux")]
static SELECTED_ADAPTER: OnceLock<adapters::Adapter> = OnceLock::new();

impl Device {
    /// Return an owned FFmpeg reference on the compositor's physical adapter.
    pub fn encoder_device(
        &self,
    ) -> Result<(ffmpeg_next::format::Pixel, *mut sys::AVBufferRef), String> {
        use ffmpeg_next::format::Pixel;

        if let Some(ika_video::DecoderBackend::Hardware(device)) = &self.nvdec {
            return Ok((Pixel::CUDA, device.ffmpeg_reference()?));
        }
        if self.va.is_null() {
            return Err("This Vulkan adapter has no available hardware encoder".into());
        }
        let reference = unsafe { sys::av_buffer_ref(self.va) };
        if reference.is_null() {
            return Err("Could not reference the VA-API device".into());
        }
        Ok((Pixel::VAAPI, reference))
    }

    #[cfg(target_os = "linux")]
    pub fn presentation_adapter(&self) -> (bool, Option<PathBuf>) {
        let properties = unsafe { self.instance.get_physical_device_properties(self.physical) };
        let nvidia = properties.vendor_id == adapters::NVIDIA;
        let node = self.drm_path.clone().or_else(|| {
            let uuid = self.device_uuid();
            adapters()
                .ok()?
                .into_iter()
                .find(|adapter| adapter.uuid == uuid)?
                .render_node
        });
        (nvidia, node)
    }

    #[cfg(target_os = "linux")]
    pub fn select_adapter(id: &str) -> Result<(), String> {
        if id.is_empty() || std::env::var_os("SHRIMPLY_GPU").is_some() {
            return Ok(());
        }
        let uuid = id.split_once(':').map_or(id, |(_, uuid)| uuid);
        let Some(adapter) = adapters()?
            .into_iter()
            .find(|adapter| adapter.id.strip_prefix("vulkan:") == Some(uuid))
        else {
            tracing::warn!(
                adapter = id,
                "Saved Vulkan adapter is unavailable; selecting automatically"
            );
            return Ok(());
        };
        let uuid = adapter.uuid;
        if SELECTED_ADAPTER.set(adapter).is_err()
            && SELECTED_ADAPTER.get().map(|adapter| adapter.uuid) != Some(uuid)
        {
            return Err("The Vulkan adapter cannot change after startup".into());
        }
        Ok(())
    }
    pub(super) fn new() -> Result<Self, String> {
        ffmpeg_next::init().map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        {
            linux_device()
        }
        #[cfg(windows)]
        {
            let nvdec = || {
                let decoder = ika_video::DecoderBackend::nvdec(None)?;
                Self::from_ffmpeg(
                    ptr::null_mut(),
                    decoder.derive_vulkan_device()?,
                    None,
                    Some(decoder),
                )
            };
            nvdec().or_else(|error| {
                tracing::debug!(%error, "NVDEC unavailable; try Vulkan Video on the selected GPU");
                Self::from_ffmpeg(ptr::null_mut(), create_vulkan_device(None)?, None, None)
            })
        }
    }

    fn from_ffmpeg(
        mut va: *mut sys::AVBufferRef,
        mut vulkan: *mut sys::AVBufferRef,
        drm_path: Option<std::path::PathBuf>,
        nvdec: Option<ika_video::DecoderBackend>,
    ) -> Result<Self, String> {
        let result = (|| {
            let context = unsafe { &*((*vulkan).data.cast::<sys::AVHWDeviceContext>()) };
            let native = unsafe { &*context.hwctx.cast::<sys::AVVulkanDeviceContext>() };
            let mut next = native.device_features.pNext.cast::<vk::BaseInStructure>();
            let mut shader_features = false;
            let mut timeline_semaphores = false;
            let mut subgroup_size_control = false;
            while let Some(header) = unsafe { next.as_ref() } {
                if header.s_type == vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_2_FEATURES {
                    let features = unsafe { &*next.cast::<vk::PhysicalDeviceVulkan12Features>() };
                    timeline_semaphores = features.timeline_semaphore != 0;
                    shader_features = features.scalar_block_layout != 0
                        && features.buffer_device_address != 0
                        && features.storage_buffer8_bit_access != 0
                        && features.shader_int8 != 0;
                } else if header.s_type == vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_3_FEATURES {
                    let features = unsafe { &*next.cast::<vk::PhysicalDeviceVulkan13Features>() };
                    subgroup_size_control = features.subgroup_size_control != 0;
                }
                next = header.p_next.cast_mut();
            }
            if !shader_features {
                return Err("FFmpeg's Vulkan device lacks required shader features; use FFmpeg 8+ or Shrimply's bundled FFmpeg with Vulkan scalar layout enabled".into());
            }
            let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("load Vulkan: {e}"))?;
            let instance = unsafe {
                ash::Instance::load(
                    entry.static_fn(),
                    vk::Instance::from_raw(native.inst as u64),
                )
            };
            let physical = vk::PhysicalDevice::from_raw(native.phys_dev as u64);
            let raw = unsafe {
                ash::Device::load(
                    instance.fp_v1_0(),
                    vk::Device::from_raw(native.act_dev as u64),
                )
            };
            let properties =
                unsafe { instance.get_physical_device_queue_family_properties(physical) };
            let required = vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
            // FFmpeg records its assigned roles, which can omit other supported queue operations.
            let family = native.qf[..native.nb_qf as usize]
                .iter()
                .filter(|family| family.num > 0)
                .map(|family| family.idx as u32)
                .find(|&index| {
                    properties
                        .get(index as usize)
                        .is_some_and(|family| family.queue_flags.contains(required))
                })
                .ok_or("Vulkan device has no graphics/compute queue")?;
            #[cfg(ffmpeg_vulkan_queue_flags)]
            let flags = vk::DeviceQueueCreateFlags::from_raw(native.queue_flags);
            #[cfg(not(ffmpeg_vulkan_queue_flags))]
            let flags = vk::DeviceQueueCreateFlags::empty();
            let queue = unsafe {
                raw.get_device_queue2(
                    &vk::DeviceQueueInfo2::default()
                        .flags(flags)
                        .queue_family_index(family)
                        .queue_index(0),
                )
            };
            if queue == vk::Queue::null() {
                return Err("FFmpeg's Vulkan queue is unavailable".into());
            }
            let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
            let mut subgroups = vk::PhysicalDeviceSubgroupSizeControlProperties::default();
            let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut subgroups);
            unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
            let properties = properties.properties;
            let compute_subgroup = (subgroup_size_control
                && subgroups
                    .required_subgroup_size_stages
                    .contains(vk::ShaderStageFlags::COMPUTE))
            .then_some((
                subgroups.min_subgroup_size,
                subgroups.max_compute_workgroup_subgroups,
            ));
            tracing::info!(
                device = %unsafe { std::ffi::CStr::from_ptr(properties.device_name.as_ptr()) }.to_string_lossy(),
                compute_subgroup_size = compute_subgroup.map(|(size, _)| size),
                "Vulkan renderer initialized"
            );
            Ok(Self {
                instance,
                raw,
                physical,
                queue,
                family,
                memory,
                limits: properties.limits,
                compute_subgroup,
                portable_indices: false,
                word_storage: false,
                timeline_semaphores,
                api_version: vk::API_VERSION_1_3,
                submission: Mutex::new(()),
                pipeline_cache: Mutex::new(None),
                va,
                drm_path,
                nvdec,
                vulkan,
                entry,
            })
        })();
        if result.is_err() {
            unsafe {
                sys::av_buffer_unref(&mut vulkan);
                sys::av_buffer_unref(&mut va);
            }
        }
        result
    }
}

fn create_vulkan_device(selector: Option<&CStr>) -> Result<*mut sys::AVBufferRef, String> {
    let mut vulkan = ptr::null_mut();
    let status = unsafe {
        sys::av_hwdevice_ctx_create(
            &mut vulkan,
            sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN,
            selector.map_or(ptr::null(), CStr::as_ptr),
            ptr::null_mut(),
            0,
        )
    };
    if status < 0 {
        return Err(format!(
            "Create Vulkan device: {}",
            ffmpeg_next::Error::from(status)
        ));
    }
    Ok(vulkan)
}

#[cfg(target_os = "linux")]
fn adapter_vulkan_device(adapter: &adapters::Adapter) -> Result<*mut sys::AVBufferRef, String> {
    let selector = CString::new(uuid::Uuid::from_bytes(adapter.uuid).to_string())
        .expect("Vulkan UUID contains no NUL");
    create_vulkan_device(Some(&selector))
}

#[cfg(target_os = "linux")]
fn linux_device() -> Result<Device, String> {
    let render_node = std::env::var_os("SHRIMPLY_GPU_RENDER_NODE")
        .or_else(|| std::env::var_os("SHRIMPLY_INTEL_DEVICE"))
        .map(PathBuf::from);
    let nvdec = |uuid| {
        let (vulkan, decoder) = nvdec_device(uuid)?;
        Device::from_ffmpeg(ptr::null_mut(), vulkan, None, Some(decoder))
    };
    match std::env::var("SHRIMPLY_GPU").as_deref() {
        Ok("nvdec" | "cuda") => nvdec(None),
        Ok("vulkan") => {
            let pinned = render_node.as_deref().map(adapter_for_node).transpose()?;
            let adapter = pinned.as_ref().or_else(|| SELECTED_ADAPTER.get());
            let (device, node) = if let Some(adapter) = adapter {
                (adapter_vulkan_device(adapter)?, adapter.render_node.clone())
            } else {
                (create_vulkan_device(None)?, None)
            };
            Device::from_ffmpeg(ptr::null_mut(), device, node, None)
        }
        Ok("vaapi" | "intel") => match render_node.as_deref() {
            Some(node) => open_vaapi_device(&adapter_for_node(node)?),
            None => vaapi_device(),
        },
        Ok("auto") | Err(std::env::VarError::NotPresent) => {
            let pinned = render_node.as_deref().map(adapter_for_node).transpose()?;
            if let Some(adapter) = pinned.as_ref().or_else(|| SELECTED_ADAPTER.get()) {
                let hardware = if adapter.vendor == adapters::NVIDIA {
                    nvdec(Some(&adapter.uuid))
                } else {
                    open_vaapi_device(adapter)
                };
                return hardware.or_else(|error| {
                    tracing::debug!(%error, "Try Vulkan Video on the selected adapter");
                    Device::from_ffmpeg(
                        ptr::null_mut(),
                        adapter_vulkan_device(adapter)?,
                        adapter.render_node.clone(),
                        None,
                    )
                });
            }
            nvdec(None).or_else(|nvdec_error: String| {
                vaapi_device().or_else(|vaapi_error: String| {
                    tracing::debug!(%nvdec_error, %vaapi_error, "Try Vulkan Video on the selected GPU");
                    let vulkan = create_vulkan_device(None).and_then(|vulkan| {
                        Device::from_ffmpeg(ptr::null_mut(), vulkan, None, None)
                    });
                    vulkan.map_err(|error| format!("{error}. NVDEC: {nvdec_error}. VA-API: {vaapi_error}"))
                })
            })
        }
        _ => Err("SHRIMPLY_GPU must be auto, nvdec, vaapi, or vulkan".into()),
    }
}

#[cfg(target_os = "linux")]
fn nvdec_device(
    uuid: Option<&[u8; vk::UUID_SIZE]>,
) -> Result<(*mut sys::AVBufferRef, ika_video::DecoderBackend), String> {
    let Some(uuid) = uuid else {
        let decoder = ika_video::DecoderBackend::nvdec(None)?;
        return Ok((decoder.derive_vulkan_device()?, decoder));
    };
    let count = adapters()?
        .into_iter()
        .filter(|adapter| adapter.vendor == adapters::NVIDIA)
        .count();
    let entry = unsafe { ash::Entry::load() }.map_err(|error| error.to_string())?;
    for index in 0..count {
        let Ok(decoder) = ika_video::DecoderBackend::nvdec(Some(index)) else {
            continue;
        };
        let Ok(mut vulkan) = decoder.derive_vulkan_device() else {
            continue;
        };
        let context = unsafe { &*((*vulkan).data.cast::<sys::AVHWDeviceContext>()) };
        let native = unsafe { &*context.hwctx.cast::<sys::AVVulkanDeviceContext>() };
        let instance = unsafe {
            ash::Instance::load(
                entry.static_fn(),
                vk::Instance::from_raw(native.inst as u64),
            )
        };
        let mut identity = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut identity);
        unsafe {
            instance.get_physical_device_properties2(
                vk::PhysicalDevice::from_raw(native.phys_dev as u64),
                &mut properties,
            )
        };
        if &identity.device_uuid == uuid {
            return Ok((vulkan, decoder));
        }
        unsafe { sys::av_buffer_unref(&mut vulkan) };
    }
    Err("NVDEC cannot open the saved Vulkan adapter".into())
}

#[cfg(target_os = "linux")]
pub(super) fn render_nodes() -> Result<Vec<PathBuf>, String> {
    let mut nodes: Vec<_> = std::fs::read_dir("/dev/dri")
        .map_err(|error| format!("Find DRM render nodes: {error}"))?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
        .map(|entry| entry.path())
        .collect();
    nodes.sort();
    Ok(nodes)
}

#[cfg(target_os = "linux")]
fn adapter_for_node(node: &std::path::Path) -> Result<adapters::Adapter, String> {
    let node = node
        .canonicalize()
        .map_err(|error| format!("Open DRM render node {}: {error}", node.display()))?;
    adapters()?
        .into_iter()
        .find(|adapter| {
            adapter
                .render_node
                .as_ref()
                .and_then(|path| path.canonicalize().ok())
                .as_deref()
                == Some(node.as_path())
        })
        .ok_or_else(|| format!("No Vulkan adapter for {}", node.display()))
}

#[cfg(target_os = "linux")]
fn vaapi_device() -> Result<Device, String> {
    let mut errors = Vec::new();
    for adapter in adapters()?
        .iter()
        .filter(|adapter| adapter.render_node.is_some())
    {
        match open_vaapi_device(adapter) {
            Ok(device) => return Ok(device),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        return Err("No DRM render node is available".into());
    }
    Err(errors.join("\n"))
}

#[cfg(target_os = "linux")]
fn open_vaapi_device(adapter: &adapters::Adapter) -> Result<Device, String> {
    let drm_path = adapter
        .render_node
        .as_ref()
        .ok_or("Vulkan adapter has no DRM render node")?;
    let path = CString::new(drm_path.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
    let mut va = ptr::null_mut();
    let result = unsafe {
        sys::av_hwdevice_ctx_create(
            &mut va,
            sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
            path.as_ptr(),
            ptr::null_mut(),
            0,
        )
    };
    if result < 0 {
        return Err(format!(
            "create VA-API device on {}: {}",
            drm_path.display(),
            ffmpeg_next::Error::from(result)
        ));
    }
    match adapter_vulkan_device(adapter) {
        Ok(vulkan) => Device::from_ffmpeg(va, vulkan, Some(drm_path.clone()), None),
        Err(error) => {
            unsafe { sys::av_buffer_unref(&mut va) };
            Err(error)
        }
    }
}
