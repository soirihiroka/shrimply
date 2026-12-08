//! Reuse frame attachments within a single renderer's ordered queue.

use super::{Cache, DEPTH, RGBA, SAMPLES, texture_2d};
use std::{cell::RefCell, sync::Arc};
use wgpu::{TextureFormat, TextureUsages};

const MAX_RETAINED_BYTES: usize = 128 * 1024 * 1024;
const MAX_RETAINED_TEXTURES: usize = 96;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) enum Kind {
    Readback,
    ResolvedLayer,
    FilteredLayer,
    Multisample,
    TransientMultisample,
    Depth,
    TransientDepth,
    Accumulated,
    Revealage,
    Backdrop,
    BackdropHorizontal,
    BackdropGaussian,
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
}

pub(super) struct Scratch(RefCell<Cache<Key, Target>>);

impl Default for Scratch {
    fn default() -> Self {
        Self(RefCell::new(Cache::new(
            MAX_RETAINED_BYTES,
            MAX_RETAINED_TEXTURES,
        )))
    }
}

impl Scratch {
    pub(super) fn target(
        &self,
        device: &wgpu::Device,
        format: TextureFormat,
        kind: Kind,
        size: [u32; 2],
        slot: usize,
    ) -> Arc<Target> {
        let key = Key { kind, size, slot };
        let mut cache = self.0.borrow_mut();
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
            Kind::Readback => (
                "Ika readback color",
                RGBA,
                1,
                attachment | TextureUsages::COPY_SRC,
            ),
            Kind::ResolvedLayer => ("Ika layer color", format, 1, sampled),
            Kind::FilteredLayer => ("Ika filtered layer color", format, 1, sampled),
            Kind::Multisample => ("Ika layer multisample color", format, SAMPLES, attachment),
            Kind::TransientMultisample => (
                "Ika transient multisample color",
                format,
                SAMPLES,
                transient,
            ),
            Kind::Depth => ("Ika layer depth", DEPTH, SAMPLES, attachment),
            Kind::TransientDepth => ("Ika transient depth", DEPTH, SAMPLES, transient),
            Kind::Accumulated => (
                "Ika transparency accumulation",
                super::transparency::ACCUMULATED,
                SAMPLES,
                sampled,
            ),
            Kind::Revealage => (
                "Ika transparency revealage",
                super::transparency::REVEALAGE,
                SAMPLES,
                sampled,
            ),
            Kind::Backdrop => ("Ika backdrop snapshot", format, 1, sampled),
            Kind::BackdropHorizontal => ("Ika horizontal Gaussian", format, 1, sampled),
            Kind::BackdropGaussian => ("Ika Gaussian backdrop", format, 1, sampled),
        };
        let texture = texture_2d(device, label, size, format, samples, usage);
        let target = Arc::new(Target {
            view: texture.create_view(&Default::default()),
            texture,
        });
        let bytes_per_texel = format.block_copy_size(None).expect("Ika attachment format") as usize;
        let bytes = (size[0] as usize)
            .saturating_mul(size[1] as usize)
            .saturating_mul(samples as usize * bytes_per_texel);
        cache.insert(key, Arc::clone(&target), bytes);
        target
    }
}
