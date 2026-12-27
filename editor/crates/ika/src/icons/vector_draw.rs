use crate::{
    check_bounds,
    draw::{self, Rect},
    gpu::canvas::{Canvas, TileSampling, VectorTile},
    with_opacity, with_save,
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
    draw_at_scale(
        canvas,
        name,
        bounds,
        color,
        stylesheet,
        canvas.pixel_scale().max_element(),
    )
}

/// Reuse the same mask while the UI animates its local transform.
pub fn draw_at_scale(
    canvas: &Canvas,
    name: &str,
    bounds: Rect,
    color: Color,
    stylesheet: Option<&str>,
    density: f32,
) -> Result<(), String> {
    let logical = Vec2::new(bounds.width(), bounds.height());
    let extent = logical * density;
    if density > 0.
        && logical.is_finite()
        && logical.min_element() > 0.
        && logical.max_element() <= 64.
        && extent.is_finite()
        && extent.max_element() <= 512.
        && color.is_finite()
    {
        let cache_density = crate::snapped_cache_scale(density);
        let sampling = if cache_density >= 2. {
            TileSampling::CachedMask
        } else {
            TileSampling::CachedMask4x
        };
        let scale = sampling.scale();
        let size = (logical * cache_density)
            .round()
            .max(Vec2::ONE)
            .to_array()
            .map(|s| s as u32 * scale);
        let tile = icon_tile(name, stylesheet, size)?;
        if canvas.tint_tile(bounds, &tile, color.map(|c| c.clamp(0., 1.)), sampling) {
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

type TreeKey = (usize, Option<[u8; 32]>);

enum CachedIcon {
    Simple(Arc<usvg::Tree>),
    #[cfg(feature = "svg")]
    Full(Arc<crate::svg::Svg>, Vec2),
}

fn resolve_icon(name: &str, stylesheet: Option<&str>) -> Result<(&'static str, TreeKey), String> {
    let source = super::svg(name).ok_or_else(|| format!("unknown symbolic icon: {name}"))?;
    Ok((
        source,
        (
            source.as_ptr() as usize,
            stylesheet.map(|s| digest_bytes(s.as_bytes())),
        ),
    ))
}

fn icon_tile(name: &str, stylesheet: Option<&str>, size: [u32; 2]) -> Result<VectorTile, String> {
    thread_local! {
        static ICONS: RefCell<Cache<IconKey, VectorTile, VectorTile>> =
            RefCell::new(Cache::new(8 * 1024 * 1024, 256));
    }
    let (source, tree_key) = resolve_icon(name, stylesheet)?;
    let key = IconKey {
        source: tree_key.0,
        stylesheet: tree_key.1,
        size,
    };
    ICONS.with_borrow_mut(|cache| {
        if let Some(tile) = cache.get(&key) {
            return Ok(tile);
        }
        let canvas = Canvas::new(size);
        let bounds = draw::rect_size([size[0] as f32, size[1] as f32]);
        record_resolved(
            &canvas,
            name,
            source,
            tree_key,
            bounds,
            Color::WHITE,
            stylesheet,
        )?;
        let tile = canvas.into_tile();
        cache.insert(key, tile.clone(), tile.retained_bytes());
        Ok(tile)
    })
}

fn cached_icon(
    name: &str,
    source: &str,
    key: TreeKey,
    stylesheet: Option<&str>,
) -> Result<Arc<CachedIcon>, String> {
    thread_local! {
        static TREES: RefCell<Cache<TreeKey, CachedIcon>> =
            RefCell::new(Cache::new(2 * 1024 * 1024, 128));
    }
    TREES.with_borrow_mut(|cache| {
        if let Some(icon) = cache.get(&key) {
            return Ok(icon);
        }
        let options = usvg::Options {
            style_sheet: stylesheet.map(str::to_owned),
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(source, &options)
            .map(Arc::new)
            .map_err(|e| format!("parse symbolic icon {name}: {e}"))?;
        let art = Vec2::new(tree.size().width(), tree.size().height());
        let icon = match check_simple(tree.root(), art) {
            Ok(()) => CachedIcon::Simple(tree),
            Err(reason) => {
                #[cfg(feature = "svg")]
                {
                    let _ = reason;
                    CachedIcon::Full(
                        Arc::new(crate::svg::Svg::from_tree(tree, Default::default())?),
                        art,
                    )
                }
                #[cfg(not(feature = "svg"))]
                return Err(reason.into());
            }
        };
        let bytes = match &icon {
            CachedIcon::Simple(_) => source.len() * 4,
            #[cfg(feature = "svg")]
            CachedIcon::Full(svg, _) => svg.retained_bytes(),
        };
        let icon = Arc::new(icon);
        cache.insert(key, icon.clone(), bytes);
        Ok(icon)
    })
}

// Cache the final vector tile for both the simple path and the full SVG pipeline.
// Symbolic tint applies to the final coverage, including mask luminance, filter
// results, embedded images and gradient alpha. Never recolor the mask itself.
fn record_icon(
    canvas: &Canvas,
    name: &str,
    bounds: Rect,
    color: Color,
    stylesheet: Option<&str>,
) -> Result<(), String> {
    let (source, key) = resolve_icon(name, stylesheet)?;
    record_resolved(canvas, name, source, key, bounds, color, stylesheet)
}

fn record_resolved(
    canvas: &Canvas,
    name: &str,
    source: &str,
    key: TreeKey,
    bounds: Rect,
    color: Color,
    stylesheet: Option<&str>,
) -> Result<(), String> {
    let icon = cached_icon(name, source, key, stylesheet)?;
    if !color.is_finite() {
        return Err("icon tint must have finite channels".into());
    }
    let (min, size) = check_bounds(bounds, "icon bounds must have positive finite dimensions")?;
    let art = match icon.as_ref() {
        CachedIcon::Simple(tree) => Vec2::new(tree.size().width(), tree.size().height()),
        #[cfg(feature = "svg")]
        CachedIcon::Full(_, art) => *art,
    };
    let scale = (size / art).min_element();
    let inset = (size - art * scale) / 2.;
    let transform = Affine2::from_scale_angle_translation(Vec2::splat(scale), 0., min + inset);
    let fitted = draw::rect([
        min.x + inset.x,
        min.y + inset.y,
        bounds.max.x - inset.x,
        bounds.max.y - inset.y,
    ]);

    match icon.as_ref() {
        #[cfg(feature = "svg")]
        CachedIcon::Full(svg, _) => {
            let mut res = Ok(());
            canvas.mask(
                || canvas.rect(fitted, draw::Corners::SQUARE, color),
                || res = svg.draw(canvas, fitted, 1.),
            );
            res
        }
        CachedIcon::Simple(tree) => {
            let color = color.map(|c| c.clamp(0., 1.));
            with_save(canvas, || {
                canvas.clip_rect(fitted, draw::Corners::SQUARE);
                canvas.transform(transform);
                with_opacity(canvas, color.a * tree.root().opacity().get(), || {
                    draw_group(canvas, tree.root(), art, color);
                });
            });
            Ok(())
        }
    }
}

fn outside_art(node: &usvg::Node, art: Vec2) -> bool {
    node.abs_layer_bounding_box().is_some_and(|b| {
        b.right() <= 0. || b.bottom() <= 0. || b.left() >= art.x || b.top() >= art.y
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
    for node in group.children().iter().filter(|n| !outside_art(n, art)) {
        match node {
            usvg::Node::Group(child) => check_simple(child, art)?,
            usvg::Node::Path(p) if p.is_visible() => {
                for paint in draw::svg::path_paints(p) {
                    paint_alpha(paint)?;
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
    for node in group.children().iter().filter(|n| !outside_art(n, art)) {
        match node {
            usvg::Node::Group(child) => with_opacity(canvas, child.opacity().get(), || {
                draw_group(canvas, child, art, color);
            }),
            usvg::Node::Path(path) if path.is_visible() => with_save(canvas, || {
                canvas.transform(draw::svg::transform(path.abs_transform()));
                for paint in draw::svg::paints(path) {
                    let alpha = paint_alpha(paint.paint).expect("checked simple icon paint");
                    canvas.fill(
                        &draw::svg::path(&paint.path),
                        Color::new(r, g, b, paint.opacity * alpha),
                        paint.fill_rule,
                    );
                }
            }),
            _ => {}
        }
    }
}
