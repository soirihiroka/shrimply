use ika::gpu::{canvas::Canvas, scene::GpuRenderer, wgpu};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::{
    MTLCreateSystemDefaultDevice, MTLDevice, MTLPixelFormat, MTLResource, MTLTexture,
    MTLTextureType, MTLTextureUsage,
};
use objc2_quartz_core::CAMetalLayer;
use std::cell::RefCell;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: GpuRenderer,
}

thread_local! {
    static GPU: RefCell<Option<Gpu>> = const { RefCell::new(None) };
}

pub struct CanvasRenderer {
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    configured: bool,
    layer: Retained<CAMetalLayer>,
}

impl CanvasRenderer {
    pub fn new() -> Result<Self, String> {
        let layer = CAMetalLayer::new();
        GPU.with_borrow_mut(|shared| {
            if let Some(gpu) = shared {
                return Self::for_layer(gpu, layer);
            }
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::METAL,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let surface = make_surface(&instance, &layer)?;
            let native = MTLCreateSystemDefaultDevice().ok_or("Metal device unavailable")?;
            let registry_id = native.registryID();
            let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::METAL))
                .into_iter()
                .find(|adapter| {
                    adapter.is_surface_supported(&surface)
                        // Only inspect the borrowed native device identity.
                        && unsafe { adapter.as_hal::<wgpu::hal::metal::Api>() }
                            .is_some_and(|adapter| adapter.raw_device().registryID() == registry_id)
                })
                .ok_or("WebGPU cannot present from the compositor’s Metal device")?;
            let (device, queue) =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    label: Some("Ika AppKit UI"),
                    ..Default::default()
                }))
                .map_err(|error| format!("create Ika Metal device: {error}"))?;
            let renderer = GpuRenderer::new(device.clone(), queue.clone(), FORMAT);
            let window = Self::with_surface(surface, &adapter, layer)?;
            *shared = Some(Gpu {
                instance,
                adapter,
                device,
                queue,
                renderer,
            });
            Ok(window)
        })
    }

    fn for_layer(gpu: &Gpu, layer: Retained<CAMetalLayer>) -> Result<Self, String> {
        let surface = make_surface(&gpu.instance, &layer)?;
        Self::with_surface(surface, &gpu.adapter, layer)
    }

    fn with_surface(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        layer: Retained<CAMetalLayer>,
    ) -> Result<Self, String> {
        let mut configuration = surface
            .get_default_config(adapter, 1, 1)
            .ok_or("WebGPU cannot present to this Metal layer")?;
        let capabilities = surface.get_capabilities(adapter);
        if !capabilities.formats.contains(&FORMAT) {
            return Err("Ika Metal UI requires BGRA8 render attachments".into());
        }
        configuration.format = FORMAT;
        Ok(Self {
            surface,
            configuration,
            configured: false,
            layer,
        })
    }

    pub fn layer(&self) -> &CAMetalLayer {
        &self.layer
    }

    /// Wrap a completed RGBA8 texture without copying its texels or mip levels.
    ///
    /// # Safety
    /// The caller must wait for all writes before importing and must never
    /// write to the texture again. The texture view retains the native resource.
    pub unsafe fn import_rgba_texture(
        &self,
        texture: &Retained<ProtocolObject<dyn MTLTexture>>,
    ) -> Result<wgpu::TextureView, String> {
        GPU.with_borrow(|shared| {
            let gpu = shared.as_ref().expect("registered Ika Metal surface");
            // The guard is released before creating any assets on the WGPU device.
            let registry_id = unsafe { gpu.device.as_hal::<wgpu::hal::metal::Api>() }
                .ok_or("Ika presentation device is not Metal")?
                .raw_device()
                .registryID();
            if texture.device().registryID() != registry_id {
                return Err("preview texture belongs to a different Metal device".into());
            }
            if texture.pixelFormat() != MTLPixelFormat::RGBA8Unorm
                || texture.textureType() != MTLTextureType::Type2D
                || texture.sampleCount() != 1
                || !texture.usage().contains(MTLTextureUsage::ShaderRead)
            {
                return Err("preview texture must be single-sampled shader-readable RGBA8".into());
            }
            let width = u32::try_from(texture.width()).map_err(|error| error.to_string())?;
            let height = u32::try_from(texture.height()).map_err(|error| error.to_string())?;
            let mip_level_count =
                u32::try_from(texture.mipmapLevelCount()).map_err(|error| error.to_string())?;
            let limits = gpu.device.limits();
            if width == 0
                || height == 0
                || width.max(height) > limits.max_texture_dimension_2d
                || !(1..=width.max(height).ilog2() + 1).contains(&mip_level_count)
            {
                return Err("preview texture dimensions or mip count exceed WebGPU limits".into());
            }
            let description = wgpu::TextureDescriptor {
                label: Some("Metal playback frame"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            };
            // Metal commands have finished writing every mip. The HAL owns a
            // retained reference and needs no initial clear or backing allocation.
            let texture = unsafe {
                let native = wgpu::hal::metal::Device::texture_from_raw(
                    texture.clone(),
                    description.format,
                    MTLTextureType::Type2D,
                    1,
                    mip_level_count,
                    description.size.into(),
                    None,
                );
                gpu.device.create_texture_from_hal::<wgpu::hal::metal::Api>(
                    native,
                    &description,
                    wgpu::TextureUses::RESOURCE,
                    true,
                )
            };
            Ok(texture.create_view(&Default::default()))
        })
    }

    pub fn present(&mut self, canvas: &Canvas) -> Result<bool, String> {
        let [width, height] = canvas.size();
        if width == 0 || height == 0 {
            return Ok(false);
        }
        GPU.with_borrow_mut(|shared| {
            let gpu = shared.as_mut().expect("registered Ika Metal surface");
            if !self.configured
                || [self.configuration.width, self.configuration.height] != [width, height]
            {
                self.configuration.width = width;
                self.configuration.height = height;
                self.surface.configure(&gpu.device, &self.configuration);
                self.configured = true;
            }
            let surface_texture = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(texture) => texture,
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    self.configured = false;
                    texture
                }
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                    self.configured = false;
                    return Ok(false);
                }
                wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                    return Ok(false);
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err("Ika Metal surface texture failed validation".into());
                }
            };
            let target = surface_texture.texture.create_view(&Default::default());
            canvas.render(&mut gpu.renderer, &target, Default::default())?;
            gpu.queue.present(surface_texture);
            Ok(true)
        })
    }
}

fn make_surface(
    instance: &wgpu::Instance,
    layer: &CAMetalLayer,
) -> Result<wgpu::Surface<'static>, String> {
    // The owning CanvasRenderer drops the surface before releasing its CAMetalLayer.
    let raw = std::ptr::from_ref(layer).cast_mut().cast();
    unsafe { instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(raw)) }
        .map_err(|error| format!("create Ika Metal UI surface: {error}"))
}
