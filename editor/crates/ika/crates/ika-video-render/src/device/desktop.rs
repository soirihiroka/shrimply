use super::*;
use ash::vk::Handle;
use ffmpeg_next::sys;
use std::{ffi::CStr, ptr};
#[cfg(target_os = "linux")]
use std::{ffi::CString, os::unix::fs::MetadataExt, path::PathBuf};

#[cfg(target_os = "linux")]
const NVIDIA: u32 = 0x10de;

#[cfg(target_os = "linux")]
#[derive(Clone)]
struct Adapter {
    uuid: [u8; vk::UUID_SIZE],
    vendor: u32,
    render_node: Option<PathBuf>,
}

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
            let (mut shader_features, mut timeline_semaphores, mut subgroup_size_control) =
                (false, false, false);
            while let Some(header) = unsafe { next.as_ref() } {
                if header.s_type == vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_2_FEATURES {
                    let f = unsafe { &*next.cast::<vk::PhysicalDeviceVulkan12Features>() };
                    timeline_semaphores = f.timeline_semaphore != 0;
                    shader_features = f.scalar_block_layout != 0
                        && f.buffer_device_address != 0
                        && f.storage_buffer8_bit_access != 0
                        && f.shader_int8 != 0;
                } else if header.s_type == vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_3_FEATURES {
                    subgroup_size_control =
                        unsafe { &*next.cast::<vk::PhysicalDeviceVulkan13Features>() }
                            .subgroup_size_control
                            != 0;
                }
                next = header.p_next.cast_mut();
            }
            if !shader_features {
                return Err("FFmpeg's Vulkan device lacks required shader features; use FFmpeg 8+ or Shrimply's bundled FFmpeg with Vulkan scalar layout enabled".into());
            }
            let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("load Vulkan: {e}"))?;
            let instance = unsafe {
                ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(native.inst as u64))
            };
            let physical = vk::PhysicalDevice::from_raw(native.phys_dev as u64);
            let raw = unsafe {
                ash::Device::load(instance.fp_v1_0(), vk::Device::from_raw(native.act_dev as u64))
            };
            let queue_props =
                unsafe { instance.get_physical_device_queue_family_properties(physical) };
            let required = vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
            let family = native.qf[..native.nb_qf as usize]
                .iter()
                .filter(|f| f.num > 0)
                .map(|f| f.idx as u32)
                .find(|&i| queue_props.get(i as usize).is_some_and(|f| f.queue_flags.contains(required)))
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
            let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut subgroups);
            unsafe { instance.get_physical_device_properties2(physical, &mut props) };
            let compute_subgroup = (subgroup_size_control
                && subgroups
                    .required_subgroup_size_stages
                    .contains(vk::ShaderStageFlags::COMPUTE))
            .then_some((
                subgroups.min_subgroup_size,
                subgroups.max_compute_workgroup_subgroups,
            ));
            tracing::info!(
                device = %unsafe { CStr::from_ptr(props.properties.device_name.as_ptr()) }.to_string_lossy(),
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
                limits: props.properties.limits,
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

fn create_hwdevice(
    kind: sys::AVHWDeviceType,
    selector: Option<&CStr>,
    label: &str,
) -> Result<*mut sys::AVBufferRef, String> {
    let mut device = ptr::null_mut();
    let status = unsafe {
        sys::av_hwdevice_ctx_create(
            &mut device,
            kind,
            selector.map_or(ptr::null(), CStr::as_ptr),
            ptr::null_mut(),
            0,
        )
    };
    if status < 0 {
        return Err(format!("{label}: {}", ffmpeg_next::Error::from(status)));
    }
    Ok(device)
}

fn create_vulkan_device(selector: Option<&CStr>) -> Result<*mut sys::AVBufferRef, String> {
    create_hwdevice(
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN,
        selector,
        "Create Vulkan device",
    )
}

#[cfg(target_os = "linux")]
fn adapter_vulkan_device(adapter: &Adapter) -> Result<*mut sys::AVBufferRef, String> {
    let selector = CString::new(uuid::Uuid::from_bytes(adapter.uuid).to_string())
        .expect("Vulkan UUID contains no NUL");
    create_vulkan_device(Some(&selector))
}

#[cfg(target_os = "linux")]
fn adapters() -> Result<Vec<Adapter>, String> {
    static ADAPTERS: OnceLock<Result<Vec<Adapter>, String>> = OnceLock::new();
    ADAPTERS
        .get_or_init(|| {
            let entry = unsafe { ash::Entry::load() }.map_err(|e| e.to_string())?;
            let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
            let instance = unsafe {
                entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None)
            }
            .map_err(|e| e.to_string())?;
            let result = enumerate_adapters(&instance);
            unsafe { instance.destroy_instance(None) };
            result
        })
        .clone()
}

#[cfg(target_os = "linux")]
fn enumerate_adapters(instance: &ash::Instance) -> Result<Vec<Adapter>, String> {
    let mut nodes: Vec<_> = std::fs::read_dir("/dev/dri")
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        .map(|e| e.path())
        .collect();
    nodes.sort();
    let mut adapters: Vec<Adapter> = Vec::new();
    for device in unsafe { instance.enumerate_physical_devices() }.map_err(|e| e.to_string())? {
        let extensions =
            unsafe { instance.enumerate_device_extension_properties(device) }.map_err(|e| e.to_string())?;
        let has_drm = extensions.iter().any(|e| {
            unsafe { CStr::from_ptr(e.extension_name.as_ptr()) }
                == ash::ext::physical_device_drm::NAME
        });
        let mut identity = vk::PhysicalDeviceIDProperties::default();
        let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut identity);
        if has_drm {
            props = props.push_next(&mut drm);
        }
        unsafe { instance.get_physical_device_properties2(device, &mut props) };
        let render_node = nodes
            .iter()
            .find(|node| {
                drm.has_render != 0
                    && node.metadata().is_ok_and(|m| {
                        libc::major(m.rdev()) == drm.render_major as u32
                            && libc::minor(m.rdev()) == drm.render_minor as u32
                    })
            })
            .cloned();
        let vendor = props.properties.vendor_id;
        if (vendor != NVIDIA && render_node.is_none())
            || adapters.iter().any(|a| a.uuid == identity.device_uuid)
        {
            continue;
        }
        adapters.push(Adapter {
            uuid: identity.device_uuid,
            vendor,
            render_node,
        });
    }
    Ok(adapters)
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
            let adapter = render_node.as_deref().map(adapter_for_node).transpose()?;
            let (device, node) = match &adapter {
                Some(a) => (adapter_vulkan_device(a)?, a.render_node.clone()),
                None => (create_vulkan_device(None)?, None),
            };
            Device::from_ffmpeg(ptr::null_mut(), device, node, None)
        }
        Ok("vaapi" | "intel") => match render_node.as_deref() {
            Some(node) => open_vaapi_device(&adapter_for_node(node)?),
            None => vaapi_device(),
        },
        Ok("auto") | Err(std::env::VarError::NotPresent) => {
            if let Some(adapter) = render_node.as_deref().map(adapter_for_node).transpose()? {
                let hardware = if adapter.vendor == NVIDIA {
                    nvdec(Some(&adapter.uuid))
                } else {
                    open_vaapi_device(&adapter)
                };
                return hardware.or_else(|error| {
                    tracing::debug!(%error, "Try Vulkan Video on the selected adapter");
                    Device::from_ffmpeg(
                        ptr::null_mut(),
                        adapter_vulkan_device(&adapter)?,
                        adapter.render_node.clone(),
                        None,
                    )
                });
            }
            nvdec(None).or_else(|nvdec_error| {
                vaapi_device().or_else(|vaapi_error| {
                    tracing::debug!(%nvdec_error, %vaapi_error, "Try Vulkan Video on the selected GPU");
                    create_vulkan_device(None)
                        .and_then(|vk| Device::from_ffmpeg(ptr::null_mut(), vk, None, None))
                        .map_err(|e| format!("{e}. NVDEC: {nvdec_error}. VA-API: {vaapi_error}"))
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
    let count = adapters()?.into_iter().filter(|a| a.vendor == NVIDIA).count();
    let entry = unsafe { ash::Entry::load() }.map_err(|e| e.to_string())?;
    for index in 0..count {
        let Ok(decoder) = ika_video::DecoderBackend::nvdec(Some(index)) else {
            continue;
        };
        let Ok(mut vulkan) = decoder.derive_vulkan_device() else {
            continue;
        };
        let native = unsafe {
            &*(*((*vulkan).data.cast::<sys::AVHWDeviceContext>()))
                .hwctx
                .cast::<sys::AVVulkanDeviceContext>()
        };
        let instance = unsafe {
            ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(native.inst as u64))
        };
        let device_uuid =
            physical_device_uuid(&instance, vk::PhysicalDevice::from_raw(native.phys_dev as u64));
        if &device_uuid == uuid {
            return Ok((vulkan, decoder));
        }
        unsafe { sys::av_buffer_unref(&mut vulkan) };
    }
    Err("NVDEC cannot open the saved Vulkan adapter".into())
}

#[cfg(target_os = "linux")]
fn adapter_for_node(node: &std::path::Path) -> Result<Adapter, String> {
    let node = node
        .canonicalize()
        .map_err(|e| format!("Open DRM render node {}: {e}", node.display()))?;
    adapters()?
        .into_iter()
        .find(|a| {
            a.render_node
                .as_ref()
                .and_then(|p| p.canonicalize().ok())
                .as_deref()
                == Some(node.as_path())
        })
        .ok_or_else(|| format!("No Vulkan adapter for {}", node.display()))
}

#[cfg(target_os = "linux")]
fn vaapi_device() -> Result<Device, String> {
    let mut errors = Vec::new();
    for adapter in adapters()?.iter().filter(|a| a.render_node.is_some()) {
        match open_vaapi_device(adapter) {
            Ok(device) => return Ok(device),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Err("No DRM render node is available".into())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(target_os = "linux")]
fn open_vaapi_device(adapter: &Adapter) -> Result<Device, String> {
    let drm_path = adapter
        .render_node
        .as_ref()
        .ok_or("Vulkan adapter has no DRM render node")?;
    let path = CString::new(drm_path.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
    let mut va = create_hwdevice(
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
        Some(&path),
        &format!("create VA-API device on {}", drm_path.display()),
    )?;
    match adapter_vulkan_device(adapter) {
        Ok(vulkan) => Device::from_ffmpeg(va, vulkan, Some(drm_path.clone()), None),
        Err(error) => {
            unsafe { sys::av_buffer_unref(&mut va) };
            Err(error)
        }
    }
}
