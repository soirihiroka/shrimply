use super::*;
use ash::vk::Handle;
use ffmpeg_next::sys;
use std::ptr;
#[cfg(target_os = "linux")]
use std::{ffi::CString, path::PathBuf};

#[cfg(target_os = "linux")]
static SELECTED_DEVICE: OnceLock<PathBuf> = OnceLock::new();
#[cfg(target_os = "linux")]
static SELECTED_NVDEC: OnceLock<[u8; vk::UUID_SIZE]> = OnceLock::new();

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
        if adapter.vendor == adapters::NVIDIA {
            if SELECTED_NVDEC.set(adapter.uuid).is_err()
                && SELECTED_NVDEC.get() != Some(&adapter.uuid)
            {
                return Err("The Vulkan adapter cannot change after startup".into());
            }
        } else if let Some(path) = adapter.render_node
            && SELECTED_DEVICE.set(path.clone()).is_err()
            && SELECTED_DEVICE.get() != Some(&path)
        {
            return Err("The Vulkan render node cannot change after startup".into());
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
                tracing::debug!(%error, "Using software video decoding with Vulkan composition");
                Self::standalone()
            })
        }
    }

    fn standalone() -> Result<Self, String> {
        let mut vulkan = ptr::null_mut();
        let status = unsafe {
            sys::av_hwdevice_ctx_create(
                &mut vulkan,
                sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN,
                ptr::null(),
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
        Self::from_ffmpeg(ptr::null_mut(), vulkan, None, None)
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
            let family = native.qf[..native.nb_qf as usize]
                .iter()
                .find(|family| {
                    family.num > 0
                        && family.flags
                            & (vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS).as_raw()
                            == (vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS).as_raw()
                })
                .ok_or("Vulkan device has no graphics/compute queue")?;
            let family = family.idx as u32;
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

#[cfg(target_os = "linux")]
fn linux_device() -> Result<Device, String> {
    let render_node = SELECTED_DEVICE.get().cloned().or_else(|| {
        std::env::var_os("SHRIMPLY_GPU_RENDER_NODE")
            .or_else(|| std::env::var_os("SHRIMPLY_INTEL_DEVICE"))
            .map(PathBuf::from)
    });
    let nvdec = || {
        let (vulkan, decoder) = nvdec_device(SELECTED_NVDEC.get())?;
        Device::from_ffmpeg(ptr::null_mut(), vulkan, None, Some(decoder))
    };
    let vaapi = || {
        let (va, vulkan, node) = vaapi_device(render_node.as_deref())?;
        Device::from_ffmpeg(va, vulkan, Some(node), None)
    };
    match std::env::var("SHRIMPLY_GPU").as_deref() {
        Ok("nvdec" | "cuda") => nvdec(),
        Ok("vaapi" | "intel") => vaapi(),
        Err(std::env::VarError::NotPresent) if SELECTED_NVDEC.get().is_some() => nvdec(),
        Ok("auto" | "vulkan") | Err(std::env::VarError::NotPresent) if render_node.is_some() => {
            vaapi()
        }
        Ok("auto" | "vulkan") | Err(std::env::VarError::NotPresent) => {
            nvdec().or_else(|nvdec_error: String| {
                vaapi().or_else(|vaapi_error: String| {
                    tracing::debug!(%nvdec_error, %vaapi_error, "Using software video decoding with Vulkan composition");
                    Device::standalone()
                        .map_err(|error| format!("{error}. NVDEC: {nvdec_error}. VA-API: {vaapi_error}"))
                })
            })
        }
        _ => Err("SHRIMPLY_GPU must be auto, nvdec, or vaapi".into()),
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
fn vaapi_device(
    node: Option<&std::path::Path>,
) -> Result<
    (
        *mut sys::AVBufferRef,
        *mut sys::AVBufferRef,
        std::path::PathBuf,
    ),
    String,
> {
    if let Some(node) = node {
        return open_vaapi_device(node.to_path_buf());
    }
    let mut errors = Vec::new();
    for node in render_nodes()? {
        match open_vaapi_device(node) {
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
fn open_vaapi_device(
    drm_path: PathBuf,
) -> Result<(*mut sys::AVBufferRef, *mut sys::AVBufferRef, PathBuf), String> {
    let selected = drm_path.canonicalize().ok().and_then(|node| {
        adapters().ok()?.into_iter().find(|adapter| {
            adapter
                .render_node
                .as_ref()
                .and_then(|path| path.canonicalize().ok())
                .as_deref()
                == Some(node.as_path())
        })
    });
    let selector = selected
        .as_ref()
        .and_then(|adapter| adapter.id.strip_prefix("vulkan:"))
        .map(CString::new)
        .transpose()
        .map_err(|error| error.to_string())?;
    let path = drm_path.to_str().ok_or("DRM path is not UTF-8")?;
    let path = CString::new(path).map_err(|e| e.to_string())?;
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
    let mut vulkan = ptr::null_mut();
    let result = unsafe {
        if let Some(selector) = selector.as_ref() {
            sys::av_hwdevice_ctx_create(
                &mut vulkan,
                sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN,
                selector.as_ptr(),
                ptr::null_mut(),
                0,
            )
        } else {
            sys::av_hwdevice_ctx_create_derived(
                &mut vulkan,
                sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN,
                va,
                0,
            )
        }
    };
    if result < 0 {
        unsafe {
            sys::av_buffer_unref(&mut va);
        }
        return Err(format!(
            "Create Vulkan device for VA-API: {}",
            ffmpeg_next::Error::from(result)
        ));
    }
    Ok((va, vulkan, drm_path))
}
