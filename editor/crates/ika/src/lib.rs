//! Shared rendering for Shrimply and Ebi.

#[cfg(feature = "draw")]
pub use ika_2d as draw;
#[cfg(feature = "compositing")]
pub use ika_compositing as compositing;
#[cfg(feature = "fonts")]
pub use ika_fonts as fonts;
#[cfg(feature = "image")]
pub use ika_image as image;
#[cfg(feature = "layout")]
pub use ika_layout as layout;
#[cfg(feature = "gpu")]
pub use ika_wgpu as gpu;

#[cfg(feature = "draw")]
pub mod scene_3d;
#[cfg(feature = "scene-3d-core")]
pub use ika_3d_core as core_3d;

#[cfg(feature = "animation")]
pub use ika_animation as animation;
#[cfg(feature = "asciinema")]
pub mod asciinema;
#[cfg(feature = "icons")]
pub mod icons;
#[cfg(all(feature = "media", not(target_arch = "wasm32")))]
pub mod media;
#[cfg(feature = "overlay")]
pub mod overlay;
#[cfg(feature = "portable-text")]
pub mod portable_text;
#[cfg(feature = "svg")]
pub mod svg;
#[cfg(feature = "svg-paint")]
pub mod svg_brush;
#[cfg(feature = "video")]
pub use ika_video as video;

#[cfg(any(feature = "icon-draw", feature = "portable-text"))]
pub(crate) fn snapped_cache_scale(scale: f32) -> f32 {
    if scale <= 1.0 {
        1.0
    } else if (scale * 4.0).fract() == 0.0 {
        scale
    } else {
        (scale * 2.0).ceil() * 0.5
    }
}

#[cfg(any(
    feature = "overlay",
    feature = "icon-draw",
    feature = "svg",
    feature = "asciinema-render"
))]
pub(crate) fn with_save<T>(canvas: &gpu::canvas::Canvas, draw: impl FnOnce() -> T) -> T {
    canvas.save();
    let out = draw();
    canvas.restore();
    out
}

#[cfg(any(
    feature = "overlay",
    feature = "icon-draw",
    feature = "svg",
    feature = "asciinema-render"
))]
pub(crate) fn with_layer<T>(
    canvas: &gpu::canvas::Canvas,
    opacity: f32,
    effect: gpu::scene::LayerEffect,
    draw: impl FnOnce() -> T,
) -> T {
    canvas.save_layer_with(opacity, effect);
    let out = draw();
    canvas.restore();
    out
}

#[cfg(any(feature = "icon-draw", feature = "svg", feature = "asciinema-render"))]
pub(crate) fn with_opacity<T>(
    canvas: &gpu::canvas::Canvas,
    opacity: f32,
    draw: impl FnOnce() -> T,
) -> T {
    if opacity < 1. {
        with_layer(canvas, opacity, gpu::scene::LayerEffect::Normal, draw)
    } else {
        draw()
    }
}

#[cfg(any(feature = "icon-draw", feature = "svg", feature = "asciinema-render"))]
pub(crate) fn check_bounds(
    bounds: draw::Rect,
    err: &str,
) -> Result<(panko::Vec2, panko::Vec2), String> {
    let (origin, size) = (
        panko::Vec2::new(bounds.min.x, bounds.min.y),
        panko::Vec2::new(bounds.width(), bounds.height()),
    );
    if !size.is_finite() || !origin.is_finite() || size.min_element() <= 0. {
        return Err(err.into());
    }
    Ok((origin, size))
}
