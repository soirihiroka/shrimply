//! Cross-platform WebGPU surface configuration and presentation for Ika canvases.
use super::GpuRenderer;
use crate::canvas::Canvas;
use panko::Color;

pub struct SurfacePresenter {
    pending: Option<wgpu::CurrentSurfaceTexture>,
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    configured: bool,
    cache: super::FrameCache,
    supports_copy_src: bool,
    idle_copy_frames: u8,
    snapshot: Option<(wgpu::Origin3d, wgpu::TextureView)>,
}

impl SurfacePresenter {
    pub fn with_alpha_mode(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        preferred_formats: &[wgpu::TextureFormat],
        present_mode: wgpu::PresentMode,
        alpha_mode: Option<wgpu::CompositeAlphaMode>,
    ) -> Result<Self, String> {
        let mut configuration = surface
            .get_default_config(adapter, 1, 1)
            .ok_or("WebGPU cannot present to this native surface")?;
        let capabilities = surface.get_capabilities(adapter);
        let format = preferred_formats
            .iter()
            .copied()
            .find(|format| capabilities.formats.contains(format))
            .ok_or("Native surface does not support a compatible Ika pixel format")?;
        configuration.format = format;
        // Keep COPY_SRC off by default so Metal uses framebufferOnly = YES
        // (lossless compression + direct scanout) and Vulkan/DX12 keep DCC/AFBC.
        // Enable COPY_SRC on demand only while `snapshot_region` is active.
        configuration.usage.remove(wgpu::TextureUsages::COPY_SRC);
        let supports_copy_src = capabilities.usages.contains(wgpu::TextureUsages::COPY_SRC);
        if capabilities.present_modes.contains(&present_mode) {
            configuration.present_mode = present_mode;
        }
        if let Some(mode) = alpha_mode {
            if !capabilities.alpha_modes.contains(&mode) {
                return Err("Native surface does not support the requested Ika alpha mode".into());
            }
            configuration.alpha_mode = mode;
        }
        Ok(Self {
            pending: None,
            surface,
            configuration,
            configured: false,
            cache: Default::default(),
            supports_copy_src,
            idle_copy_frames: 0,
            snapshot: None,
        })
    }

    /// Limit queued frames for interactive surfaces.
    pub fn with_low_latency(mut self) -> Self {
        // With two Metal drawables, acquisition can block for an extra
        // refresh after presentation. Keep FIFO's default queue on macOS.
        if !cfg!(target_os = "macos") {
            self.configuration.desired_maximum_frame_latency = 1;
            self.configured = false;
        }
        self
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.configuration.format
    }

    /// Request a GPU-only crop of the next presented frame for another
    /// surface on this device. The caller can reuse the view across frames.
    pub fn snapshot_region(
        &mut self,
        device: &wgpu::Device,
        origin: [u32; 2],
        size: [u32; 2],
        cached: Option<&wgpu::TextureView>,
    ) -> Option<wgpu::TextureView> {
        if !self.supports_copy_src || size.contains(&0) {
            return None;
        }
        self.idle_copy_frames = 0;
        if !self
            .configuration
            .usage
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            self.configuration.usage |= wgpu::TextureUsages::COPY_SRC;
            self.configured = false;
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let view = cached
            .filter(|v| v.texture().size() == extent && v.texture().format() == self.format())
            .cloned()
            .unwrap_or_else(|| {
                crate::gpu::texture_view_2d(
                    device,
                    "Ika surface crop",
                    size,
                    self.format(),
                    1,
                    wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                )
                .1
            });
        self.snapshot = Some((
            wgpu::Origin3d {
                x: origin[0],
                y: origin[1],
                z: 0,
            },
            view.clone(),
        ));
        Some(view)
    }

    /// Wait for the drawable before sampling animations on a paced surface.
    /// A resize or new snapshot request can invalidate it during recording.
    pub fn begin_frame(&mut self, size: [u32; 2]) {
        // Android arms the next Choreographer callback after recording.
        // Leave acquisition to present_with so it cannot delay that callback.
        if !cfg!(target_os = "android")
            && self.configured
            && self.pending.is_none()
            && [self.configuration.width, self.configuration.height] == size
        {
            self.pending = Some(self.surface.get_current_texture());
        }
    }

    /// Notify the window system only once the frame is ready to present.
    pub fn present_with(
        &mut self,
        renderer: &mut GpuRenderer,
        canvas: &Canvas,
        clear: Color,
        before_present: impl FnOnce(),
    ) -> Result<bool, String> {
        let snapshot = self.snapshot.take();
        if snapshot.is_some() {
            self.idle_copy_frames = 0;
        } else if self
            .configuration
            .usage
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            self.idle_copy_frames = self.idle_copy_frames.saturating_add(1);
            if self.idle_copy_frames >= 60 {
                self.configuration
                    .usage
                    .remove(wgpu::TextureUsages::COPY_SRC);
                self.configured = false;
                self.idle_copy_frames = 0;
            }
        }
        let [width, height] = canvas.size();
        let mut pending = self.pending.take();
        if width == 0 || height == 0 {
            return Ok(false);
        }
        if !self.configured
            || [self.configuration.width, self.configuration.height] != [width, height]
        {
            pending = None;
            self.configuration.width = width;
            self.configuration.height = height;
            self.surface
                .configure(renderer.device(), &self.configuration);
            self.configured = true;
        }
        #[cfg(target_os = "android")]
        let start = Some(std::time::Instant::now());
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        let start = tracing::enabled!(tracing::Level::TRACE).then(std::time::Instant::now);
        let mut retried = false;
        let surface_texture = loop {
            match pending
                .take()
                .unwrap_or_else(|| self.surface.get_current_texture())
            {
                wgpu::CurrentSurfaceTexture::Success(texture) => break texture,
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    self.configured = false;
                    break texture;
                }
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated
                    if !retried =>
                {
                    retried = true;
                    self.surface
                        .configure(renderer.device(), &self.configuration);
                    self.configured = true;
                }
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                    self.configured = false;
                    return Ok(false);
                }
                wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                    return Ok(false);
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err("Ika surface texture failed validation".into());
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let acquired = start.map(|t| t.elapsed()).unwrap_or_default();
        let target = surface_texture.texture.create_view(&Default::default());
        let copy = snapshot
            .map(|(origin, view)| {
                let extent = view.texture().size();
                if extent.width > width.saturating_sub(origin.x)
                    || extent.height > height.saturating_sub(origin.y)
                {
                    return Err("Ika surface crop exceeds target bounds".to_string());
                }
                Ok((origin, view, extent))
            })
            .transpose()?;
        // Compositing a video or scope between presents must not evict the
        // window's geometry and texture bindings on every playback frame.
        std::mem::swap(&mut renderer.cache, &mut self.cache);
        let result = canvas.render_with_copy(
            renderer,
            &target,
            clear,
            copy.as_ref().map(|(origin, view, extent)| {
                let mut source = surface_texture.texture.as_image_copy();
                source.origin = *origin;
                (source, view.texture().as_image_copy(), *extent)
            }),
        );
        std::mem::swap(&mut renderer.cache, &mut self.cache);
        result?;
        #[cfg(target_os = "android")]
        let t0 = std::time::Instant::now();
        #[cfg(not(target_arch = "wasm32"))]
        let submitted = start.map(|t| t.elapsed()).unwrap_or_default();
        before_present();
        renderer.queue().present(surface_texture);
        #[cfg(target_os = "android")]
        {
            static PCNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = PCNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n % 10 == 0 {
                unsafe extern "C" {
                    fn __android_log_write(prio: i32, tag: *const u8, text: *const u8) -> i32;
                }
                let total_us = start.map(|t| t.elapsed().as_micros()).unwrap_or(0); let msg = format!("surface f={} acq_us={} enc_us={} pres_us={} tot_us={}", n, acquired.as_micros(), (submitted - acquired).as_micros(), t0.elapsed().as_micros(), total_us);
                if let Ok(c) = std::ffi::CString::new(msg) {
                    unsafe { __android_log_write(4, b"NoriPerf\0".as_ptr(), c.as_ptr().cast()); }
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(start) = start {
            // Host wall times, including any compositor backpressure. GPU
            // execution is asynchronous and is never waited on for tracing.
            tracing::trace!(
                acquire_us = acquired.as_micros() as u64,
                encode_submit_us = (submitted - acquired).as_micros() as u64,
                present_us = (start.elapsed() - submitted).as_micros() as u64,
                "Ika surface"
            );
        }
        Ok(true)
    }
}
