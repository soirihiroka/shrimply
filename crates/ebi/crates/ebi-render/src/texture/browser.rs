//! A browser host retries evaluation after GPU readback resolves.
use super::*;
use crate::{GpuRenderer, wgpu};
use ebi_core::cache::Cache;
use std::cell::RefCell;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    proof: String,
    size: [u32; 2],
    epoch: Option<ebi_data::font::FontEpoch>,
}

pub struct TextureBake {
    key: Key,
    content: Arc<Element>,
    work: usize,
}

thread_local! {
    static PENDING: RefCell<Option<Option<TextureBake>>> = const { RefCell::new(None) };
    static PIXELS: RefCell<Cache<Key, Vec<u8>>> = RefCell::new(
        Cache::new(ebi_data::Limits::default().max_bytes, 128),
    );
}

impl TextureBake {
    pub fn capture<T>(attempt: impl FnOnce() -> T) -> (T, Option<Self>) {
        PENDING.with_borrow_mut(|pending| {
            assert!(
                pending.replace(None).is_none(),
                "nested Ebi texture bake capture"
            );
        });
        let result = attempt();
        let bake = PENDING.with_borrow_mut(Option::take).flatten();
        (result, bake)
    }

    pub async fn run(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &mut Option<GpuRenderer>,
    ) -> Result<(), String> {
        let recording = record(&self.content, self.key.size, self.work)?;
        let gpu = renderer.get_or_insert_with(|| {
            GpuRenderer::new(
                device.clone(),
                queue.clone(),
                wgpu::TextureFormat::Rgba8Unorm,
            )
        });
        let pixels = gpu.read_rgba(&recording).await?;
        let bytes = pixels.len();
        PIXELS.with_borrow_mut(|cache| cache.insert(self.key, Arc::new(pixels), bytes));
        Ok(())
    }
}

pub(super) fn rasterize(
    content: &Arc<Element>,
    size: [u32; 2],
    work: usize,
    proof: &str,
) -> Result<Vec<u8>, String> {
    let key = Key {
        proof: proof.to_owned(),
        size,
        epoch: ebi_data::font::system_font_epoch(),
    };
    if let Some(pixels) = PIXELS.with_borrow_mut(|cache| cache.get(&key)) {
        return Ok(pixels.as_ref().clone());
    }
    PENDING.with_borrow_mut(|pending| {
        let Some(pending) = pending.as_mut() else {
            return Err("Texture.draw requires asynchronous WebGPU playback in the browser".into());
        };
        pending.get_or_insert_with(|| TextureBake {
            key,
            content: content.clone(),
            work,
        });
        Err("Texture.draw is waiting for WebGPU readback".into())
    })
}
