//! Reuse frame attachments within a single renderer's ordered queue.

use super::{Cache, DEPTH, RGBA, SPATIAL_SAMPLES};
use std::{
    cell::RefCell,
    sync::{Arc, OnceLock},
};
use wgpu::{TextureFormat, TextureUsages};

use std::cell::Cell;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) enum Kind {
    Readback,
    #[cfg(ika_webgl)]
    PixelShader,
    ResolvedLayer,
    FilteredLayer,
    Multisample,
    TransientMultisample,
    Depth,
    TransientDepth,
    Accumulated,
    Revealage,
    Backdrop,
    BackdropDownsample,
    BackdropHorizontal,
    BackdropGaussian,
    BackdropPyramid(u32),
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Key {
    kind: Kind,
    size: [u32; 2],
    slot: usize,
}

pub(super) struct Target {
    pub(super) texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
    pub(super) mips: Box<[wgpu::TextureView]>,
    image_bind: OnceLock<Arc<wgpu::BindGroup>>,
    #[cfg(target_arch = "wasm32")]
    retired: Retired,
}

impl Target {
    pub(super) fn image_bind(
        &self,
        init: impl FnOnce() -> wgpu::BindGroup,
    ) -> Arc<wgpu::BindGroup> {
        Arc::clone(self.image_bind.get_or_init(|| Arc::new(init())))
    }
}

// WebGPU can retain dropped textures until JavaScript GC. Evictions can
// happen while earlier passes in the same command buffer still refer to a
// view, so defer explicit destruction until the queue has taken ownership.
#[cfg(target_arch = "wasm32")]
type Retired = std::rc::Rc<RefCell<Vec<wgpu::Texture>>>;

#[cfg(target_arch = "wasm32")]
impl Drop for Target {
    fn drop(&mut self) {
        self.retired.borrow_mut().push(self.texture.clone());
    }
}

pub(super) struct Scratch {
    cache: RefCell<Cache<Key, Target>>,
    budget_gen: Cell<u64>,
    #[cfg(target_arch = "wasm32")]
    retired: Retired,
}

impl Default for Scratch {
    fn default() -> Self {
        let budget = crate::memory::gpu_cache_budget();
        Self {
            cache: RefCell::new(Cache::new(budget.scratch_bytes, budget.scratch_textures)),
            budget_gen: Cell::new(crate::memory::gpu_cache_budget_generation()),
            #[cfg(target_arch = "wasm32")]
            retired: Default::default(),
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for Scratch {
    fn drop(&mut self) {
        self.cache.get_mut().clear();
        self.release_retired();
    }
}

impl Scratch {
    pub(super) fn usage(&self) -> (usize, usize) {
        self.cache.borrow().usage()
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn release_retired(&self) {
        for texture in self.retired.borrow_mut().drain(..) {
            texture.destroy();
        }
    }

    pub(super) fn target(
        &self,
        device: &wgpu::Device,
        format: TextureFormat,
        kind: Kind,
        size: [u32; 2],
        slot: usize,
    ) -> Arc<Target> {
        // WebGPU uses identical attachment descriptors for both lifetimes.
        // The slot still separates nested passes that need both views alive.
        #[cfg(target_arch = "wasm32")]
        let kind = match kind {
            Kind::TransientMultisample => Kind::Multisample,
            Kind::TransientDepth => Kind::Depth,
            other => other,
        };
        let key = Key { kind, size, slot };
        let mut cache = self.cache.borrow_mut();
        let generation = crate::memory::gpu_cache_budget_generation();
        if self.budget_gen.get() != generation {
            let budget = crate::memory::gpu_cache_budget();
            cache.configure(budget.scratch_bytes, budget.scratch_textures);
            self.budget_gen.set(generation);
        }
        if let Some(target) = cache.get(&key) {
            return target;
        }

        let attachment = TextureUsages::RENDER_ATTACHMENT;
        #[cfg(not(target_arch = "wasm32"))]
        let transient = attachment | TextureUsages::TRANSIENT_ATTACHMENT;
        #[cfg(target_arch = "wasm32")]
        let transient = attachment;
        let sampled = attachment | TextureUsages::TEXTURE_BINDING;
        let (label, format, samples, usage) = match kind {
            #[cfg(ika_webgl)]
            Kind::PixelShader => (
                "Ika shader texture",
                RGBA,
                1,
                sampled | TextureUsages::COPY_SRC,
            ),
            Kind::Readback => (
                "Ika readback color",
                RGBA,
                1,
                attachment | TextureUsages::COPY_SRC,
            ),
            Kind::ResolvedLayer => (
                "Ika layer color",
                format,
                1,
                sampled | TextureUsages::COPY_SRC,
            ),
            Kind::FilteredLayer => ("Ika filtered layer color", format, 1, sampled),
            Kind::Multisample => (
                "Ika layer multisample color",
                format,
                SPATIAL_SAMPLES,
                attachment,
            ),
            Kind::TransientMultisample => (
                "Ika transient multisample color",
                format,
                SPATIAL_SAMPLES,
                transient,
            ),
            Kind::Depth => ("Ika layer depth", DEPTH, SPATIAL_SAMPLES, attachment),
            Kind::TransientDepth => ("Ika transient depth", DEPTH, SPATIAL_SAMPLES, transient),
            Kind::Accumulated => (
                "Ika transparency accumulation",
                super::transparency::ACCUMULATED,
                SPATIAL_SAMPLES,
                sampled,
            ),
            Kind::Revealage => (
                "Ika transparency revealage",
                super::transparency::REVEALAGE,
                SPATIAL_SAMPLES,
                sampled,
            ),
            Kind::Backdrop => (
                "Ika backdrop snapshot",
                format,
                1,
                sampled | TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
            ),
            Kind::BackdropDownsample => ("Ika Gaussian downsample", format, 1, sampled),
            Kind::BackdropHorizontal => ("Ika horizontal Gaussian", format, 1, sampled),
            Kind::BackdropGaussian => ("Ika Gaussian backdrop", format, 1, sampled),
            Kind::BackdropPyramid(_) => ("Ika glass backdrop", format, 1, sampled),
        };
        let levels = match kind {
            Kind::BackdropPyramid(n) => n,
            _ => 1,
        };
        let texture =
            crate::texture_2d_with_mips(device, label, size, levels, samples, format, usage);
        let view = texture.create_view(&Default::default());
        let mips = if levels > 1 {
            (0..levels)
                .map(|level| crate::wgpu_util::mip_view(&texture, level))
                .collect()
        } else {
            Box::default()
        };
        let target = Arc::new(Target {
            mips,
            #[cfg(target_arch = "wasm32")]
            retired: self.retired.clone(),
            image_bind: OnceLock::new(),
            view,
            texture,
        });
        // Transient attachments are memoryless on TBDR GPUs (mobile / Apple Silicon),
        // but allocate real VRAM on desktop Vulkan/DX12 GPUs and must count against budget.
        let memoryless = cfg!(any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos"
        )) && usage.contains(TextureUsages::TRANSIENT_ATTACHMENT);
        let charged_samples = if memoryless { 0 } else { samples as usize };
        let bytes_per_texel = format.block_copy_size(None).expect("Ika attachment format") as usize;
        let bytes = (0..levels)
            .map(|level| {
                ((size[0] >> level).max(1) as usize)
                    .saturating_mul((size[1] >> level).max(1) as usize)
                    .saturating_mul(charged_samples * bytes_per_texel)
            })
            .sum();
        cache.insert(key, Arc::clone(&target), bytes);
        target
    }
}
