use super::*;
use std::ffi::CStr;

/// Vulkan 1.1 devices can use the same GPU kernels through promoted extensions
/// and word-backed sub-byte storage. Capabilities are queried independently.
pub const API_VERSION: u32 = vk::API_VERSION_1_1;

pub struct HardwareBufferProperties {
    pub allocation_size: u64,
    pub memory_type_bits: u32,
    pub format: vk::AndroidHardwareBufferFormatPropertiesANDROID<'static>,
}

impl Device {
    pub fn hardware_buffer_properties(
        &self,
        buffer: &ndk::hardware_buffer::HardwareBuffer,
    ) -> Result<HardwareBufferProperties, String> {
        let loader = ash::android::external_memory_android_hardware_buffer::Device::new(
            &self.instance,
            &self.raw,
        );
        let mut format = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
        let mut properties =
            vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format);
        unsafe {
            loader.get_android_hardware_buffer_properties(buffer.as_ptr().cast(), &mut properties)
        }
        .map_err(|e| format!("Query decoder hardware allocation: {e:?}"))?;
        Ok(HardwareBufferProperties {
            allocation_size: properties.allocation_size,
            memory_type_bits: properties.memory_type_bits,
            format,
        })
    }

    pub(super) fn new() -> Result<Self, String> {
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("load Vulkan: {e}"))?;
        let version = unsafe { entry.try_enumerate_instance_version() }
            .map_err(|e| format!("query Vulkan loader: {e:?}"))?
            .unwrap_or(vk::API_VERSION_1_0);
        if version < API_VERSION {
            return Err("The shared GPU renderer requires Vulkan 1.1".into());
        }
        let extensions = [
            ash::khr::surface::NAME.as_ptr(),
            ash::khr::android_surface::NAME.as_ptr(),
        ];
        let app = vk::ApplicationInfo::default()
            .application_name(c"Shrimply")
            .api_version(version.min(vk::API_VERSION_1_2));
        let instance = unsafe {
            entry.create_instance(
                &vk::InstanceCreateInfo::default()
                    .application_info(&app)
                    .enabled_extension_names(&extensions),
                None,
            )
        }
        .map_err(|e| format!("create Vulkan instance: {e:?}"))?;
        let result = (|| {
            let required = [
                ash::khr::swapchain::NAME,
                ash::android::external_memory_android_hardware_buffer::NAME,
                ash::khr::external_semaphore_fd::NAME,
                ash::ext::queue_family_foreign::NAME,
            ];
            for physical in unsafe { instance.enumerate_physical_devices() }
                .map_err(|e| format!("enumerate Vulkan devices: {e:?}"))?
            {
                let props = unsafe { instance.get_physical_device_properties(physical) };
                if props.api_version < API_VERSION
                    || props.device_type == vk::PhysicalDeviceType::CPU
                {
                    continue;
                }
                let exts = unsafe { instance.enumerate_device_extension_properties(physical) }
                    .map_err(|e| format!("query Vulkan extensions: {e:?}"))?;
                let has_ext = |name: &CStr| {
                    exts.iter()
                        .any(|e| unsafe { CStr::from_ptr(e.extension_name.as_ptr()) } == name)
                };
                let api_version = props.api_version.min(version).min(vk::API_VERSION_1_2);
                let promoted = api_version >= vk::API_VERSION_1_2;
                if required.iter().any(|r| !has_ext(r))
                    || (!promoted
                        && (!has_ext(ash::khr::buffer_device_address::NAME)
                            || !has_ext(ash::ext::scalar_block_layout::NAME)))
                {
                    continue;
                }
                let mut address = vk::PhysicalDeviceBufferDeviceAddressFeatures::default();
                let mut scalar = vk::PhysicalDeviceScalarBlockLayoutFeatures::default();
                let mut ycbcr = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default();
                let mut storage16 = vk::PhysicalDevice16BitStorageFeatures::default();
                let mut storage8 = vk::PhysicalDevice8BitStorageFeatures::default();
                let mut int8 = vk::PhysicalDeviceShaderFloat16Int8Features::default();
                let mut timeline = vk::PhysicalDeviceTimelineSemaphoreFeatures::default();
                let mut features = vk::PhysicalDeviceFeatures2::default()
                    .push_next(&mut address)
                    .push_next(&mut scalar)
                    .push_next(&mut ycbcr)
                    .push_next(&mut storage16);
                if promoted {
                    features = features
                        .push_next(&mut storage8)
                        .push_next(&mut int8)
                        .push_next(&mut timeline);
                }
                unsafe { instance.get_physical_device_features2(physical, &mut features) };
                let core = features.features;
                if address.buffer_device_address == 0
                    || scalar.scalar_block_layout == 0
                    || ycbcr.sampler_ycbcr_conversion == 0
                {
                    continue;
                }
                let word_storage = !promoted
                    || storage8.storage_buffer8_bit_access == 0
                    || storage16.storage_buffer16_bit_access == 0
                    || int8.shader_int8 == 0
                    || core.shader_int16 == 0;
                let Some(family) = unsafe { instance.get_physical_device_queue_family_properties(physical) }
                    .iter()
                    .position(|f| {
                        f.queue_count > 0
                            && f.queue_flags
                                .contains(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE)
                    })
                    .map(|i| i as u32)
                else {
                    continue;
                };
                let mut ext_names = required.map(CStr::as_ptr).to_vec();
                let presentation_timing = has_ext(ash::google::display_timing::NAME);
                if presentation_timing {
                    ext_names.push(ash::google::display_timing::NAME.as_ptr());
                }
                if !promoted {
                    ext_names.extend([
                        ash::khr::buffer_device_address::NAME.as_ptr(),
                        ash::ext::scalar_block_layout::NAME.as_ptr(),
                    ]);
                }
                let priorities = [1.0];
                let queues = [vk::DeviceQueueCreateInfo::default()
                    .queue_family_index(family)
                    .queue_priorities(&priorities)];
                let mut enabled_address =
                    vk::PhysicalDeviceBufferDeviceAddressFeatures::default().buffer_device_address(true);
                let mut enabled_scalar =
                    vk::PhysicalDeviceScalarBlockLayoutFeatures::default().scalar_block_layout(true);
                let mut enabled_ycbcr =
                    vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default().sampler_ycbcr_conversion(true);
                let mut enabled_storage16 = vk::PhysicalDevice16BitStorageFeatures::default()
                    .storage_buffer16_bit_access(!word_storage);
                let mut enabled_storage8 = vk::PhysicalDevice8BitStorageFeatures::default()
                    .storage_buffer8_bit_access(!word_storage)
                    .storage_push_constant8(!word_storage && storage8.storage_push_constant8 != 0);
                let mut enabled_int8 =
                    vk::PhysicalDeviceShaderFloat16Int8Features::default().shader_int8(!word_storage);
                let mut enabled_timeline = vk::PhysicalDeviceTimelineSemaphoreFeatures::default()
                    .timeline_semaphore(timeline.timeline_semaphore != 0);
                let enabled_core = vk::PhysicalDeviceFeatures::default()
                    .shader_int64(core.shader_int64 != 0)
                    .shader_int16(!word_storage);
                let mut create = vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&ext_names)
                    .enabled_features(&enabled_core)
                    .push_next(&mut enabled_address)
                    .push_next(&mut enabled_scalar)
                    .push_next(&mut enabled_ycbcr)
                    .push_next(&mut enabled_storage16);
                if promoted {
                    create = create
                        .push_next(&mut enabled_storage8)
                        .push_next(&mut enabled_int8)
                        .push_next(&mut enabled_timeline);
                }
                let raw = unsafe { instance.create_device(physical, &create, None) }
                    .map_err(|e| format!("create shared Vulkan device: {e:?}"))?;
                let queue = unsafe { raw.get_device_queue(family, 0) };
                let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
                return Ok(Self {
                    instance: instance.clone(),
                    raw,
                    physical,
                    queue,
                    family,
                    memory,
                    limits: props.limits,
                    compute_subgroup: None,
                    api_version,
                    presentation_timing,
                    portable_indices: word_storage
                        || core.shader_int64 == 0
                        || storage8.storage_push_constant8 == 0,
                    word_storage,
                    timeline_semaphores: promoted && timeline.timeline_semaphore != 0,
                    submission: Mutex::new(()),
                    pipeline_cache: Mutex::new(None),
                    entry: entry.clone(),
                });
            }
            Err("No GPU supports the shared renderer's device addresses, scalar layout and Android hardware-buffer interop".into())
        })();
        if result.is_err() {
            unsafe { instance.destroy_instance(None) };
        }
        result
    }
}
