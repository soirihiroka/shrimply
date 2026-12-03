//! Raster baking reuses the ordinary 2D renderer and shared text and media caches.
use crate::Recording;
use ebi_core::{Animation, Color, Element, Fraction, Viewport};
use std::sync::Arc;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::TextureBake;

pub fn install_texture_drawing() {
    ebi_core::math::texture::draw::install(ebi_core::math::texture::draw::Backend {
        rasterize,
        font_epoch: || {
            ebi_data::font::system_font_epoch()
                .map(|epoch| format!("{}:{}", epoch.revision, epoch.serial))
        },
    });
}

pub fn install_texture_shader() {
    #[cfg(not(target_arch = "wasm32"))]
    let backend = crate::gpu::bake_shader;
    #[cfg(target_arch = "wasm32")]
    let backend = browser::bake_shader;
    ebi_core::math::texture::shader::install(backend);
}
#[cfg(not(target_arch = "wasm32"))]
fn rasterize(
    content: &Arc<Element>,
    size: [u32; 2],
    work: usize,
    _: &str,
) -> Result<Vec<u8>, String> {
    Ok(record(content, size, work)?.rasterize(false)?.rgba)
}

#[cfg(target_arch = "wasm32")]
use browser::rasterize;

fn record(content: &Element, size: [u32; 2], work: usize) -> Result<Arc<Recording>, String> {
    let viewport = Viewport {
        width: size[0],
        height: size[1],
        dpi: 96,
        ..Default::default()
    };
    let mut animation = Animation::for_viewport(&viewport);
    animation.background = Color::parse("transparent")?;
    animation.duration = Fraction::from(1);
    animation.add(content.clone(), Fraction::from(0))?;
    let mut renderer = crate::Renderer::default();
    let scene = renderer.prepare(animation)?;
    let mut options = crate::Options::for_animation(scene.animation());
    options.max_pixels = (size[0] as usize)
        .checked_mul(size[1] as usize)
        .ok_or("texture drawing dimensions overflow")?;
    options.max_work = work;
    options.encode_png = false;
    renderer.record(&scene, Fraction::from(0), &options)
}
