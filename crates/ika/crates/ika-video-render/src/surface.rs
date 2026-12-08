use crate::device::Device;
use ash::vk;
use std::sync::Arc;

mod graphics;
pub use graphics::{Layer, Sampling};

const GPU_TIMEOUT_NS: u64 = 5_000_000_000;
// The Android UI thread can wait for its renderer to acknowledge a hidden window.
#[cfg(target_os = "android")]
const SURFACE_ACQUIRE_TIMEOUT_NS: u64 = 1_000_000_000 / 60;
#[cfg(not(target_os = "android"))]
const SURFACE_ACQUIRE_TIMEOUT_NS: u64 = GPU_TIMEOUT_NS;

#[derive(Default, PartialEq)]
enum Retirement {
    #[default]
    FirstPresent,
    Reacquire(usize),
    Submitted,
}

/// Constructed, used, and dropped exclusively on the native rendering thread.
pub struct Renderer {
    shared: Arc<Device>,
    surface_api: ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
    physical: vk::PhysicalDevice,
    device: ash::Device,
    queue: vk::Queue,
    family: u32,
    swapchain_api: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    images: Vec<vk::Image>,
    rendered: Vec<vk::Semaphore>,
    retired: Vec<(vk::SwapchainKHR, Vec<vk::Semaphore>)>,
    retirement: Retirement,
    acquired: vk::Semaphore,
    fence: vk::Fence,
    graphics: Option<graphics::Graphics>,
    capture: Option<graphics::Capture>,
    upload: Option<crate::Renderer>,
    extent: vk::Extent2D,
    recreate: bool,
    surface_lost: bool,
    format: vk::Format,
}

impl Renderer {
    /// Retain the Android window until this renderer is dropped or rebound.
    #[cfg(target_os = "android")]
    pub fn new(window: &ndk::native_window::NativeWindow, width: u32, height: u32) -> Self {
        Self::try_new(window, width, height).expect("initialize Android surface renderer")
    }

    #[cfg(target_os = "android")]
    pub fn try_new(
        window: &ndk::native_window::NativeWindow,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let shared = Device::get()?;
        let surface = android_surface(&shared, window)?;
        unsafe { Self::try_from_surface(shared, surface, width, height) }
    }

    /// Use an existing native surface with the shared Vulkan device.
    ///
    /// # Safety
    /// The surface must belong to this device's instance. This renderer takes
    /// ownership of it; retain its native window until the renderer is dropped.
    pub unsafe fn from_surface(
        shared: Arc<Device>,
        surface: vk::SurfaceKHR,
        width: u32,
        height: u32,
    ) -> Self {
        unsafe { Self::try_from_surface(shared, surface, width, height) }
            .expect("initialize surface renderer")
    }

    unsafe fn try_from_surface(
        shared: Arc<Device>,
        surface: vk::SurfaceKHR,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let _measure = shrimply_profiling::measure("GPU / Surface context creation");
        unsafe {
            let entry = &shared.entry;
            let instance = shared.instance.clone();
            let device = shared.raw.clone();
            let (physical, family, queue) = (shared.physical, shared.family, shared.queue);
            let surface_api = ash::khr::surface::Instance::new(entry, &instance);
            let swapchain_api = ash::khr::swapchain::Device::new(&instance, &device);
            let mut renderer = Self {
                shared,
                surface_api,
                surface,
                physical,
                device,
                queue,
                family,
                swapchain_api,
                swapchain: vk::SwapchainKHR::null(),
                images: Vec::new(),
                rendered: Vec::new(),
                retired: Vec::new(),
                retirement: Retirement::default(),
                acquired: vk::Semaphore::null(),
                fence: vk::Fence::null(),
                graphics: None,
                capture: None,
                upload: None,
                extent: vk::Extent2D::default(),
                recreate: true,
                surface_lost: false,
                format: vk::Format::UNDEFINED,
            };
            if !renderer
                .surface_api
                .get_physical_device_surface_support(physical, family, surface)
                .map_err(|error| format!("Query Vulkan presentation support: {error}"))?
            {
                return Err("The shared Vulkan queue cannot present to this window".into());
            }
            shrimply_profiling::increment("GPU / Surface contexts created");
            renderer.acquired = renderer
                .device
                .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                .map_err(|error| format!("Create acquire semaphore: {error}"))?;
            renderer.fence = renderer
                .device
                .create_fence(
                    &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )
                .map_err(|error| format!("Create frame fence: {error}"))?;
            renderer.try_resize(width, height)?;
            Ok(renderer)
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.surface_lost {
            self.release_surface();
            return;
        }
        self.try_resize(width, height)
            .expect("resize surface renderer");
    }

    #[cfg(target_os = "android")]
    pub fn size(&self) -> (u32, u32) {
        (self.extent.width, self.extent.height)
    }

    fn try_resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self.surface == vk::SurfaceKHR::null()
            || (!self.recreate && self.extent.width == width && self.extent.height == height)
        {
            return Ok(());
        }
        let _measure = shrimply_profiling::measure("GPU / Surface swapchain rebuild");
        shrimply_profiling::increment("GPU / Surface swapchains rebuilt");
        self.wait_frame()
            .map_err(|error| format!("Wait before swapchain replacement: {error}"))?;
        unsafe {
            let caps = self
                .surface_api
                .get_physical_device_surface_capabilities(self.physical, self.surface)
                .map_err(|error| format!("Query surface capabilities: {error}"))?;
            // Android permits a chosen extent, and its reported current extent
            // can lag a SurfaceView resize. Follow the supplied pixel size so
            // SurfaceFlinger does not stretch a stale buffer into the new view.
            let extent = if cfg!(target_os = "android") || caps.current_extent.width == u32::MAX {
                vk::Extent2D {
                    width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                    height: height
                        .clamp(caps.min_image_extent.height, caps.max_image_extent.height),
                }
            } else {
                caps.current_extent
            };
            if extent.width == 0 || extent.height == 0 {
                return Err("Surface must have a positive extent".into());
            }
            let formats = self
                .surface_api
                .get_physical_device_surface_formats(self.physical, self.surface)
                .map_err(|error| format!("Query surface formats: {error}"))?;
            let format = formats
                .iter()
                .find(|format| {
                    [vk::Format::R8G8B8A8_UNORM, vk::Format::B8G8R8A8_UNORM]
                        .contains(&format.format)
                        && format.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
                .ok_or("An RGBA/BGRA UNORM surface is required")?;
            let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT;
            if !caps.supported_usage_flags.contains(usage) {
                return Err("Surface must support color attachments".into());
            }
            let count = (caps.min_image_count + 1).min(if caps.max_image_count == 0 {
                u32::MAX
            } else {
                caps.max_image_count
            });
            let alpha = [
                vk::CompositeAlphaFlagsKHR::OPAQUE,
                vk::CompositeAlphaFlagsKHR::INHERIT,
            ]
            .into_iter()
            .find(|flag| caps.supported_composite_alpha.contains(*flag))
            .ok_or("Surface must support opaque or inherited alpha")?;
            // Let Android's compositor apply window rotation; rendering and input use
            // the same upright coordinates rather than implementing pre-rotation.
            if !caps
                .supported_transforms
                .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
            {
                return Err("An upright presentation surface is required".into());
            }
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(self.surface)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(usage)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true)
                .old_swapchain(self.swapchain);
            let replacement = self
                .swapchain_api
                .create_swapchain(&info, None)
                .map_err(|error| format!("Create Vulkan swapchain: {error}"))?;
            if let Some(graphics) = &mut self.graphics {
                graphics.clear_targets();
            }
            if self.swapchain != vk::SwapchainKHR::null() {
                self.retired
                    .push((self.swapchain, std::mem::take(&mut self.rendered)));
                self.retirement = Retirement::FirstPresent;
            }
            self.swapchain = replacement;
            self.images = self
                .swapchain_api
                .get_swapchain_images(replacement)
                .map_err(|error| format!("Get swapchain images: {error}"))?;
            if let Some(graphics) = &mut self.graphics {
                graphics
                    .set_targets(&self.images, format.format, extent)
                    .map_err(|error| format!("Prepare native surface target ({error})"))?;
            }
            for _ in &self.images {
                self.rendered.push(
                    self.device
                        .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                        .map_err(|error| format!("Create presentation semaphore: {error}"))?,
                );
            }
            self.extent = extent;
            self.format = format.format;
            self.recreate = false;
        }
        Ok(())
    }

    /// Rebind presentation while retaining this rendering thread's GPU pipeline.
    ///
    /// # Safety
    /// A non-null surface must belong to this renderer's instance. Ownership is transferred;
    /// keep its native window alive until replacement has completed.
    pub unsafe fn replace_surface(&mut self, surface: vk::SurfaceKHR, width: u32, height: u32) {
        if self.surface == surface {
            if surface != vk::SurfaceKHR::null() {
                self.resize(width, height);
            }
            return;
        }
        if surface != vk::SurfaceKHR::null() {
            assert!(
                unsafe {
                    self.surface_api
                        .get_physical_device_surface_support(self.physical, self.family, surface)
                        .expect("query replacement presentation support")
                },
                "the shared Vulkan queue cannot present to this window"
            );
        }
        self.release_surface();
        self.surface = surface;
        if surface != vk::SurfaceKHR::null() {
            shrimply_profiling::increment("GPU / Surface context rebinds");
            self.resize(width, height);
        }
    }

    #[cfg(target_os = "android")]
    pub fn set_window(
        &mut self,
        window: Option<&ndk::native_window::NativeWindow>,
        width: u32,
        height: u32,
    ) {
        let surface = window.map_or(vk::SurfaceKHR::null(), |window| {
            android_surface(&self.shared, window)
                .expect("create replacement Android Vulkan surface")
        });
        unsafe { self.replace_surface(surface, width, height) };
    }

    fn release_surface(&mut self) {
        if self.surface == vk::SurfaceKHR::null() {
            return;
        }
        // Without present fences, device idle is the available teardown fallback.
        if self.swapchain != vk::SwapchainKHR::null()
            && let Err(error) = self.shared.wait_idle()
        {
            tracing::warn!(%error, "Wait for native surface teardown");
        }
        self.clear_retired();
        unsafe {
            for semaphore in self.rendered.drain(..) {
                self.device.destroy_semaphore(semaphore, None);
            }
            if let Some(graphics) = &mut self.graphics {
                graphics.clear_targets();
            }
            self.images.clear();
            self.swapchain_api.destroy_swapchain(self.swapchain, None);
            self.surface_api.destroy_surface(self.surface, None);
            self.swapchain = vk::SwapchainKHR::null();
            self.surface = vk::SurfaceKHR::null();
            self.recreate = true;
            self.surface_lost = false;
        }
    }

    /// Draw already-produced textures and present them without a pixel readback.
    pub fn present(
        &mut self,
        clear: panko::Color,
        layers: &[Layer<'_>],
        timestamp_ns: Option<u64>,
    ) -> Result<bool, String> {
        if self.recreate || self.swapchain == vk::SwapchainKHR::null() {
            return Ok(false);
        }
        if self.graphics.is_none() {
            let mut graphics =
                graphics::Graphics::new(Arc::clone(&self.shared), vk::ImageLayout::PRESENT_SRC_KHR)
                    .map_err(|error| format!("Initialize native surface rendering ({error})"))?;
            graphics
                .set_targets(&self.images, self.format, self.extent)
                .map_err(|error| format!("Prepare native surface target ({error})"))?;
            self.graphics = Some(graphics);
        }
        self.validate_timestamp(timestamp_ns);
        let acquire_timeout = if timestamp_ns.is_some() {
            GPU_TIMEOUT_NS
        } else {
            SURFACE_ACQUIRE_TIMEOUT_NS
        };
        let Some((index, suboptimal)) = self.acquire(acquire_timeout) else {
            return Ok(false);
        };
        let command = self
            .graphics
            .as_mut()
            .expect("native surface graphics")
            .record(index, self.extent, clear, layers, None)
            .expect("record native surface frame");
        let shared = Arc::clone(&self.shared);
        let _queue = shared.queue_lock();
        unsafe {
            self.device
                .reset_fences(&[self.fence])
                .expect("reset native surface fence");
            self.device
                .queue_submit(
                    self.queue,
                    &[vk::SubmitInfo::default()
                        .wait_semaphores(&[self.acquired])
                        .wait_dst_stage_mask(&[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT])
                        .command_buffers(&[command])
                        .signal_semaphores(&[self.rendered[index]])],
                    self.fence,
                )
                .expect("submit native surface frame");
        }
        Ok(self.finish_present(index, suboptimal, timestamp_ns))
    }

    /// Read the native presentation stack when a foreground material needs its backdrop.
    pub fn read_layers(
        &mut self,
        clear: panko::Color,
        layers: &[Layer<'_>],
    ) -> Result<Vec<u8>, String> {
        if self
            .capture
            .as_ref()
            .is_none_or(|capture| capture.size() != self.extent)
        {
            self.capture = Some(graphics::Capture::new(
                Arc::clone(&self.shared),
                self.extent,
            )?);
        }
        self.capture
            .as_mut()
            .expect("native surface capture")
            .read(clear, layers)
    }

    /// Transfer a completed Ika overlay into the native presentation queue.
    pub fn upload_rgba(&mut self, size: [u32; 2], pixels: &[u8]) -> Result<crate::Texture, String> {
        if self.upload.is_none() {
            self.upload = Some(crate::Renderer::new()?);
        }
        let renderer = self.upload.as_ref().expect("native surface uploader");
        let buffer = renderer.upload(pixels)?;
        let (texture, submission) =
            renderer.upload_texture(&buffer, (size[0], size[1]), crate::TextureKind::Local)?;
        submission.wait()?;
        Ok(texture)
    }

    fn wait_frame(&mut self) -> Result<(), vk::Result> {
        let _stage = shrimply_profiling::measure("GPU / Surface fence wait");
        unsafe {
            self.device
                .wait_for_fences(&[self.fence], true, GPU_TIMEOUT_NS)?
        };
        if self.retirement == Retirement::Submitted {
            self.clear_retired();
        }
        Ok(())
    }

    fn clear_retired(&mut self) {
        for (swapchain, semaphores) in self.retired.drain(..) {
            unsafe {
                for semaphore in semaphores {
                    self.device.destroy_semaphore(semaphore, None);
                }
                self.swapchain_api.destroy_swapchain(swapchain, None);
            }
        }
        self.retirement = Retirement::FirstPresent;
    }

    fn acquire(&mut self, timeout_ns: u64) -> Option<(usize, bool)> {
        self.wait_frame().expect("native surface fence timed out");
        unsafe {
            let _stage = shrimply_profiling::measure("GPU / Surface acquire image");
            match self.swapchain_api.acquire_next_image(
                self.swapchain,
                timeout_ns,
                self.acquired,
                vk::Fence::null(),
            ) {
                Ok((index, suboptimal)) => {
                    let index = index as usize;
                    if self.retirement == Retirement::Reacquire(index) {
                        self.retirement = Retirement::Submitted;
                    }
                    Some((index, suboptimal))
                }
                Err(
                    error
                    @ (vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR),
                ) => {
                    self.surface_lost = error == vk::Result::ERROR_SURFACE_LOST_KHR;
                    self.recreate = true;
                    None
                }
                Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => None,
                Err(error) => panic!("acquire native surface image ({error})"),
            }
        }
    }

    fn validate_timestamp(&self, timestamp_ns: Option<u64>) {
        #[cfg(target_os = "android")]
        assert!(
            timestamp_ns.is_none() || self.shared.presentation_timing,
            "timestamped surfaces require VK_GOOGLE_display_timing"
        );
        #[cfg(not(target_os = "android"))]
        assert!(
            timestamp_ns.is_none(),
            "timestamped surface extension was not enabled"
        );
        assert!(
            timestamp_ns.is_none_or(|time| time > 0 && time <= i64::MAX as u64),
            "surface timestamps must be positive signed nanoseconds"
        );
    }

    /// The caller holds the shared native queue lock.
    fn finish_present(
        &mut self,
        index: usize,
        suboptimal: bool,
        timestamp_ns: Option<u64>,
    ) -> bool {
        unsafe {
            let swaps = [self.swapchain];
            let indices = [index as u32];
            let waits = [self.rendered[index]];
            let mut present = vk::PresentInfoKHR::default()
                .wait_semaphores(&waits)
                .swapchains(&swaps)
                .image_indices(&indices);
            let times = [vk::PresentTimeGOOGLE {
                present_id: 0,
                desired_present_time: timestamp_ns.unwrap_or(0),
            }];
            let mut timing = vk::PresentTimesInfoGOOGLE::default().times(&times);
            if timestamp_ns.is_some() {
                present = present.push_next(&mut timing);
            }
            let stage = shrimply_profiling::measure("GPU / Surface queue present");
            let valid = match self.swapchain_api.queue_present(self.queue, &present) {
                Ok(changed) => {
                    // The replacement's first image must be presented, then reacquired
                    // before the presentation engine releases the old swapchains.
                    if !self.retired.is_empty() && self.retirement == Retirement::FirstPresent {
                        self.retirement = Retirement::Reacquire(index);
                    }
                    !changed && !suboptimal
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR) => {
                    false
                }
                Err(error) => panic!("present timeline: {error}"),
            };
            drop(stage);
            self.recreate |= !valid;
            valid
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        shrimply_profiling::increment("GPU / Surface contexts destroyed");
        self.release_surface();
        unsafe {
            self.device.destroy_semaphore(self.acquired, None);
            self.device.destroy_fence(self.fence, None);
        }
    }
}

#[cfg(target_os = "android")]
fn android_surface(
    shared: &Device,
    window: &ndk::native_window::NativeWindow,
) -> Result<vk::SurfaceKHR, String> {
    unsafe {
        ash::khr::android_surface::Instance::new(&shared.entry, &shared.instance)
            .create_android_surface(
                &vk::AndroidSurfaceCreateInfoKHR::default().window(window.ptr().as_ptr().cast()),
                None,
            )
            .map_err(|error| format!("Create Android Vulkan surface: {error}"))
    }
}
