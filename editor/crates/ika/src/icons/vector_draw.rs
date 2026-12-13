use crate::{
    check_bounds,
    draw::{self, Rect},
    gpu::{
        canvas::{Canvas, TileSampling, VectorTile},
        scene::LayerEffect,
    },
    with_layer, with_save,
};
use panko::{Affine2, Color, Vec2};
use shrimply_resource_pipeline::{cache::Cache, fingerprint::digest_bytes};
use std::{cell::RefCell, sync::Arc};

/// Draw bundled symbolic artwork in the canvas's current coordinate space.
pub fn draw(canvas: &Canvas, name: &str, bounds: Rect, color: Color) -> Result<(), String> {
    draw_with_stylesheet(canvas, name, bounds, color, None)
}

/// Draw bundled symbolic artwork with an optional SVG stylesheet override.
pub fn draw_with_stylesheet(
    canvas: &Canvas,
    name: &str,
    bounds: Rect,
    color: Color,
    stylesheet: Option<&str>,
) -> Result<(), String> {
    let axes = canvas.local_to_device().matrix2;
    let density = axes.x_axis.x;
    let extent = Vec2::new(bounds.width(), bounds.height()) * density;
    if density > 0.
        && axes.y_axis.y == density
        && axes.x_axis.y == 0.
        && axes.y_axis.x == 0.
        && extent.is_finite()
        && extent.min_element() > 0.
        && extent.max_element() <= 64.
        && color.is_finite()
    {
        let scale = TileSampling::CachedMask4x.scale();
        let size = extent
            .round()
            .max(Vec2::ONE)
            .to_array()
            .map(|side| side as u32 * scale);
        let tile = icon_tile(name, stylesheet, size)?;
        if canvas.tint_tile(bounds, &tile, color.map(|c| c.clamp(0., 1.))) {
            return Ok(());
        }
    }
    record_icon(canvas, name, bounds, color, stylesheet)
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct IconKey {
    source: usize,
    stylesheet: Option<[u8; 32]>,
    size: [u32; 2],
}

fn icon_tile(
    name: &str,
    stylesheet: Option<&str>,
    size: [u32; 2],
) -> Result<VectorTile, String> {
    thread_local! {
        static ICONS: RefCell<Cache<IconKey, VectorTile, VectorTile>> =
            RefCell::new(Cache::new(8 * 1024 * 1024, 256));
    }
    let source = super::svg(name).ok_or_else(|| format!("unknown symbolic icon: {name}"))?;
    let style_hash = stylesheet.map(|s| digest_bytes(s.as_bytes()));
    let key = IconKey {
        source: source.as_ptr() as usize,
        stylesheet: style_hash,
        size,
    };
    ICONS.with_borrow_mut(|cache| {
        if let Some(tile) = cache.get(&key) {
            return Ok(tile);
        }
        let bounds = draw::rect([0., 0., size[0] as f32, size[1] as f32]);
        let canvas = Canvas::new(size);
        record_icon_with(&canvas, name, source, bounds, Color::WHITE, stylesheet, style_hash)?;
        let tile = canvas.into_tile();
        cache.insert(key, tile.clone(), tile.retained_bytes());
        Ok(tile)
    })
}

fn icon_tree(
    name: &str,
    source: &str,
    stylesheet: Option<&str>,
    style_hash: Option<[u8; 32]>,
) -> Result<Arc<usvg::Tree>, String> {
    thread_local! {
        static TREES: RefCell<Cache<(usize, Option<[u8; 32]>), usvg::Tree>> =
            RefCell::new(Cache::new(2 * 1024 * 1024, 128));
    }
    let key = (source.as_ptr() as usize, style_hash);
    TREES.with_borrow_mut(|cache| {
        if let Some(tree) = cache.get(&key) {
            return Ok(tree);
        }
        let options = usvg::Options {
            style_sheet: stylesheet.map(str::to_owned),
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(source, &options)
            .map(Arc::new)
            .map_err(|error| format!("parse symbolic icon {name}: {error}"))?;
        cache.insert(key, tree.clone(), source.len() * 4);
        Ok(tree)
    })
}

fn record_icon(
    canvas: &Canvas,
    name: &str,
    bounds: Rect,
    color: Color,
    stylesheet: Option<&str>,
) -> Result<(), String> {
    let source = super::svg(name).ok_or_else(|| format!("unknown symbolic icon: {name}"))?;
    let style_hash = stylesheet.map(|s| digest_bytes(s.as_bytes()));
    record_icon_with(canvas, name, source, bounds, color, stylesheet, style_hash)
}

// Cache the final vector tile for both the simple path and the full SVG pipeline.
// Symbolic tint applies to the final coverage, including mask luminance, filter
// results, embedded images and gradient alpha. Never recolor the mask itself.
fn record_icon_with(
    canvas: &Canvas,
    name: &str,
    source: &str,
    bounds: Rect,
    color: Color,
    stylesheet: Option<&str>,
    style_hash: Option<[u8; 32]>,
) -> Result<(), String> {
    let tree = icon_tree(name, source, stylesheet, style_hash)?;
    if !color.is_finite() {
        return Err("icon tint must have finite channels".into());
    }
    let (min, size) = check_bounds(bounds, "icon bounds must have positive finite dimensions")?;
    let art = Vec2::new(tree.size().width(), tree.size().height());
    let scale = (size / art).min_element();
    let inset = (size - art * scale) / 2.;
    let transform = Affine2::from_scale_angle_translation(Vec2::splat(scale), 0., min + inset);
    let fitted = draw::rect([
        min.x + inset.x,
        min.y + inset.y,
        bounds.max.x - inset.x,
        bounds.max.y - inset.y,
    ]);

    if let Err(reason) = check_simple(tree.root(), art) {
        #[cfg(feature = "svg")]
        {
            let _ = reason;
            let svg = crate::svg::Svg::from_tree(tree, usize::MAX)?;
            let mut result = Ok(());
            canvas.mask(
                || canvas.rect(fitted, draw::Corners::Round(0.), color),
                || result = svg.draw(canvas, fitted, 1.),
            );
            return result;
        }
        #[cfg(not(feature = "svg"))]
        return Err(reason.into());
    }

    let color = color.map(|c| c.clamp(0., 1.));
    let root_opacity = color.a * tree.root().opacity().get();
    with_save(canvas, || {
        canvas.clip_rect(fitted, draw::Corners::Round(0.));
        canvas.transform(transform);
        let draw = || draw_group(canvas, tree.root(), art, color);
        if root_opacity < 1. {
            with_layer(canvas, root_opacity, LayerEffect::Normal, draw);
        } else {
            draw();
        }
    });
    Ok(())
}

fn outside_art(node: &usvg::Node, art: Vec2) -> bool {
    node.abs_layer_bounding_box().is_some_and(|b| {
        b.right() <= 0.0 || b.bottom() <= 0.0 || b.left() >= art.x || b.top() >= art.y
    })
}

fn paint_alpha(paint: &usvg::Paint) -> Result<f32, &'static str> {
    let stops = match paint {
        usvg::Paint::Color(_) => return Ok(1.),
        usvg::Paint::LinearGradient(g) => g.stops(),
        usvg::Paint::RadialGradient(g) => g.stops(),
        usvg::Paint::Pattern(_) => return Err("this icon contains a textured paint"),
    };
    match stops {
        [first, rest @ ..] if rest.iter().all(|s| s.opacity() == first.opacity()) => {
            Ok(first.opacity().get())
        }
        _ => Err("this icon contains a gradient with varying opacity"),
    }
}

fn check_simple(group: &usvg::Group, art: Vec2) -> Result<(), &'static str> {
    if group.clip_path().is_some()
        || group.mask().is_some()
        || !group.filters().is_empty()
        || group.blend_mode() != usvg::BlendMode::Normal
    {
        return Err("this icon contains SVG effects that require native SVG painting");
    }
    for node in group.children() {
        if outside_art(node, art) {
            continue;
        }
        match node {
            usvg::Node::Group(child) => check_simple(child, art)?,
            usvg::Node::Path(path) if path.is_visible() => {
                for paint in draw::svg::paints(path) {
                    paint_alpha(paint.paint)?;
                }
            }
            usvg::Node::Path(_) => {}
            _ => return Err("this icon contains artwork that requires native SVG painting"),
        }
    }
    Ok(())
}

fn draw_group(canvas: &Canvas, group: &usvg::Group, art: Vec2, color: Color) {
    let [r, g, b] = color.to_rgb_array();
    for node in group.children() {
        if outside_art(node, art) {
            continue;
        }
        match node {
            usvg::Node::Group(child) => {
                let op = child.opacity().get();
                let draw = || draw_group(canvas, child, art, color);
                if op < 1. {
                    with_layer(canvas, op, LayerEffect::Normal, draw);
                } else {
                    draw();
                }
            }
            usvg::Node::Path(path) if path.is_visible() => {
                with_save(canvas, || {
                    canvas.transform(draw::svg::transform(path.abs_transform()));
                    for paint in draw::svg::paints(path) {
                        let alpha = paint_alpha(paint.paint).expect("checked simple icon paint");
                        canvas.fill(
                            &draw::svg::path(&paint.path),
                            Color::new(r, g, b, paint.opacity * alpha),
                            paint.fill_rule,
                        );
                    }
                });
            }
            _ => {}
        }
    }
}
