use ash::vk;
use std::{
    ffi::CStr,
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::{Once, OnceLock},
};

pub(super) const NVIDIA: u32 = 0x10de;
static ADAPTERS: OnceLock<Result<Vec<Adapter>, String>> = OnceLock::new();

#[derive(Clone)]
pub struct Adapter {
    pub id: String,
    pub name: String,
    pub(super) uuid: [u8; vk::UUID_SIZE],
    pub(super) vendor: u32,
    pub(super) render_node: Option<PathBuf>,
}

pub fn adapters() -> Result<Vec<Adapter>, String> {
    ADAPTERS.get_or_init(probe).clone()
}

/// Read completed discovery without waiting for the Vulkan loader.
pub fn cached_adapters() -> Option<&'static Result<Vec<Adapter>, String>> {
    ADAPTERS.get()
}

pub fn warm_up_adapters() {
    static START: Once = Once::new();
    if ADAPTERS.get().is_none() {
        START.call_once(|| {
            std::thread::spawn(|| {
                let _ = ADAPTERS.get_or_init(probe);
            });
        });
    }
}

fn probe() -> Result<Vec<Adapter>, String> {
    let entry = unsafe { ash::Entry::load() }.map_err(|error| error.to_string())?;
    let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
    let instance = unsafe {
        entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&application),
            None,
        )
    }
    .map_err(|error| error.to_string())?;
    let result = enumerate(&instance);
    unsafe { instance.destroy_instance(None) };
    result
}

fn enumerate(instance: &ash::Instance) -> Result<Vec<Adapter>, String> {
    let nodes = super::desktop::render_nodes().unwrap_or_default();
    let physical =
        unsafe { instance.enumerate_physical_devices() }.map_err(|error| error.to_string())?;
    let mut adapters = Vec::new();
    for device in physical {
        let extensions = unsafe { instance.enumerate_device_extension_properties(device) }
            .map_err(|error| error.to_string())?;
        let drm_supported = extensions.iter().any(|extension| {
            (unsafe { CStr::from_ptr(extension.extension_name.as_ptr()) })
                == ash::ext::physical_device_drm::NAME
        });
        let mut identity = vk::PhysicalDeviceIDProperties::default();
        let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut identity);
        if drm_supported {
            properties = properties.push_next(&mut drm);
        }
        unsafe { instance.get_physical_device_properties2(device, &mut properties) };
        let properties = properties.properties;
        let render_node = nodes
            .iter()
            .find(|node| {
                drm.has_render != 0
                    && node.metadata().is_ok_and(|metadata| {
                        libc::major(metadata.rdev()) == drm.render_major as u32
                            && libc::minor(metadata.rdev()) == drm.render_minor as u32
                    })
            })
            .cloned();
        if properties.vendor_id != NVIDIA && render_node.is_none() {
            continue;
        }
        let id = format!("vulkan:{}", uuid::Uuid::from_bytes(identity.device_uuid));
        if adapters.iter().any(|adapter: &Adapter| adapter.id == id) {
            continue;
        }
        adapters.push(Adapter {
            id,
            name: unsafe { CStr::from_ptr(properties.device_name.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
            uuid: identity.device_uuid,
            vendor: properties.vendor_id,
            render_node,
        });
    }
    Ok(adapters)
}
