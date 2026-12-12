use crate::{
    draw::{self, Rect},
    gpu::{
        canvas::{Canvas, TileSampling, VectorTile},
        scene::{Brush, Command, DrawCommand, Geometry, Region},
    },
};
use panko::{Affine2, Color, Vec2};
use shrimply_resource_pipeline::cache::Cache;
use std::{cell::RefCell, sync::Arc};

const ICON_WORK: usize = 128 * 1024;

/// Symbolic icon geometry together with its opacity layers.
pub enum IconDraw {
    Path(Box<Geometry>),
    Group {
        commands: Vec<IconDraw>,
        opacity: f32,
        region: Region,
    },
}

impl DrawCommand for IconDraw {
    fn draw_command(&self) -> Command<'_, Self> {
        match self {
            Self::Path(geometry) => Command::Draw {
                geometry,
                projection: None,
                image: None,
            },
            Self::Group {
                commands,
                opacity,
                region,
            } => Command::Layer {
                depth: false,
                commands,
                opacity: *opacity,
                region: *region,
                effect: Default::default(),
            },
        }
    }
}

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
    let transform = canvas.local_to_device();
    let axes = transform.matrix2;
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
        let sampling = TileSampling::CachedResolve4x;
        let pixels = extent.round().max(Vec2::ONE);
        let size = pixels.to_array().map(|side| side as u32 * sampling.scale());
        let tile = icon_tile(name, stylesheet, color, size)?;
        canvas.image_tile(bounds, &tile, sampling, color.a);
        return Ok(());
    }

    record_icon(canvas, name, bounds, color, stylesheet)?;
    Ok(())
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct IconKey {
    name: String,
    stylesheet: Option<String>,
    color: [u32; 3],
    size: [u32; 2],
}

fn icon_tile(
    name: &str,
    stylesheet: Option<&str>,
    color: Color,
    size: [u32; 2],
) -> Result<VectorTile, String> {
    thread_local! {
        static ICONS: RefCell<Cache<IconKey, VectorTile, VectorTile>> =
            RefCell::new(Cache::new(8 * 1024 * 1024, 256));
    }
    let color = color.with_alpha(1.);
    let key = IconKey {
        name: name.into(),
        stylesheet: stylesheet.map(str::to_owned),
        color: color.to_rgb_array().map(f32::to_bits),
        size,
    };
    ICONS.with_borrow_mut(|cache| {
        if let Some(tile) = cache.get(&key) {
            return Ok(tile);
        }
        let bounds = draw::rect([0., 0., size[0] as f32, size[1] as f32]);
        let canvas = Canvas::new(size);
        record_icon(&canvas, name, bounds, color, stylesheet)?;
        let tile = canvas.into_tile();
        cache.insert(key, tile.clone(), tile.retained_bytes());
        Ok(tile)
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
    let tree = icon_tree(name, stylesheet)?;
    let (transform, fitted) = fit(&tree, bounds, color)?;
    match prepare_commands(&tree, transform, color, Region::full(canvas.size())) {
        Ok(commands) => {
            canvas.save();
            canvas.clip_rect(fitted, draw::Corners::Round(0.));
            record(canvas, commands);
            canvas.restore();
            Ok(())
        }
        #[cfg(feature = "svg")]
        Err(IconError::Complex(_)) => {
            let svg = crate::svg::Svg::from_tree(Arc::new(tree), usize::MAX)?;
            let mut result = Ok(());
            canvas.mask(
                || canvas.rect(fitted, draw::Corners::Round(0.), color),
                || {
                    result = svg.draw(canvas, fitted, 1.);
                },
            );
            result
        }
        Err(e) => Err(e.message()),
    }
}

enum IconError {
    Complex(&'static str),
    Invalid(String),
}
impl IconError {
    fn message(self) -> String {
        match self {
            Self::Complex(reason) => reason.into(),
            Self::Invalid(reason) => reason,
        }
    }
}

fn record(canvas: &Canvas, commands: Vec<IconDraw>) {
    for command in commands {
        match command {
            IconDraw::Path(path) => {
                let Geometry {
                    transform,
                    mesh,
                    mut brush,
                    opacity,
                    ..
                } = *path;
                for stop in &mut brush.stops {
                    stop[3] *= opacity;
                }
                canvas.save();
                canvas.transform(transform);
                canvas.mesh(mesh, brush, None);
                canvas.restore();
            }
            IconDraw::Group {
                commands, opacity, ..
            } if opacity < 1. => {
                canvas.save_layer(opacity);
                record(canvas, commands);
                canvas.restore();
            }
            IconDraw::Group { commands, .. } => record(canvas, commands),
        }
    }
}

/// Prepare bundled symbolic vector paths for Ika. Native hosts can load the
/// original SVG with `svg` when artwork needs filters or embedded images.
pub fn draw_commands(
    name: &str,
    bounds: Rect,
    color: Color,
    target: [u32; 2],
) -> Result<Vec<IconDraw>, String> {
    let tree = icon_tree(name, None)?;
    let (transform, _) = fit(&tree, bounds, color)?;
    prepare_commands(&tree, transform, color, {
        let first = [bounds.min.x, bounds.min.y];
        let last = [bounds.max.x, bounds.max.y];
        let origin = std::array::from_fn(|axis| (first[axis].floor() as u32).min(target[axis]));
        let end =
            std::array::from_fn::<_, 2, _>(|axis| (last[axis].ceil() as u32).min(target[axis]));
        Region {
            origin,
            size: std::array::from_fn(|axis| end[axis].saturating_sub(origin[axis])),
        }
    })
    .map_err(IconError::message)
}

fn icon_tree(name: &str, stylesheet: Option<&str>) -> Result<usvg::Tree, String> {
    let source = super::svg(name).ok_or_else(|| format!("unknown symbolic icon: {name}"))?;
    let options = usvg::Options {
        style_sheet: stylesheet.map(str::to_owned),
        ..Default::default()
    };
    usvg::Tree::from_str(source, &options)
        .map_err(|error| format!("parse symbolic icon {name}: {error}"))
}

fn fit(tree: &usvg::Tree, bounds: Rect, color: Color) -> Result<(Affine2, Rect), String> {
    if !color.is_finite() {
        return Err("icon tint must have finite channels".into());
    }
    let art = Vec2::new(tree.size().width(), tree.size().height());
    let size = Vec2::new(bounds.width(), bounds.height());
    let min = Vec2::new(bounds.min.x, bounds.min.y);
    if !size.is_finite() || !min.is_finite() || size.min_element() <= 0. {
        return Err("icon bounds must have positive finite dimensions".into());
    }
    let scale = (size / art).min_element();
    let inset = (size - art * scale) / 2.;
    let transform = Affine2::from_scale_angle_translation(Vec2::splat(scale), 0., min + inset);
    let fitted = draw::rect([
        min.x + inset.x,
        min.y + inset.y,
        bounds.max.x - inset.x,
        bounds.max.y - inset.y,
    ]);
    Ok((transform, fitted))
}

fn prepare_commands(
    tree: &usvg::Tree,
    transform: Affine2,
    color: Color,
    region: Region,
) -> Result<Vec<IconDraw>, IconError> {
    let color = color.map(|channel| channel.clamp(0., 1.));
    let art = Vec2::new(tree.size().width(), tree.size().height());
    if region.size.contains(&0) {
        return Ok(Vec::new());
    }

    let mut work = ICON_WORK;
    let commands = group(tree.root(), art, transform, color, region, &mut work)?;
    Ok(vec![IconDraw::Group {
        commands,
        opacity: color.a * tree.root().opacity().get(),
        region,
    }])
}

fn group(
    group: &usvg::Group,
    art: Vec2,
    transform: Affine2,
    color: Color,
    region: Region,
    work: &mut usize,
) -> Result<Vec<IconDraw>, IconError> {
    if group.clip_path().is_some()
        || group.mask().is_some()
        || !group.filters().is_empty()
        || group.blend_mode() != usvg::BlendMode::Normal
    {
        return Err(IconError::Complex(
            "this icon contains SVG effects that require native SVG painting",
        ));
    }
    let mut commands = Vec::new();
    for node in group.children() {
        // Icon sheets may leave masked groups outside this symbol’s viewport.
        if node.abs_layer_bounding_box().is_some_and(|b| {
            b.right() <= 0.0 || b.bottom() <= 0.0 || b.left() >= art.x || b.top() >= art.y
        }) {
            continue;
        }
        match node {
            usvg::Node::Group(child) => {
                let paths = self::group(child, art, transform, color, region, work)?;
                if child.opacity().get() < 1. {
                    commands.push(IconDraw::Group {
                        commands: paths,
                        opacity: child.opacity().get(),
                        region,
                    });
                } else {
                    commands.extend(paths);
                }
            }
            usvg::Node::Path(path) if path.is_visible() => {
                paths(&mut commands, path, transform, color, work)?;
            }
            usvg::Node::Path(_) => {}
            _ => {
                return Err(IconError::Complex(
                    "this icon contains artwork that requires native SVG painting",
                ));
            }
        }
    }
    Ok(commands)
}

fn paths(
    commands: &mut Vec<IconDraw>,
    path: &usvg::Path,
    transform: Affine2,
    color: Color,
    work: &mut usize,
) -> Result<(), IconError> {
    let transform = transform * draw::svg::transform(path.abs_transform());
    let tolerance = (0.25
        / transform
            .matrix2
            .x_axis
            .length()
            .max(transform.matrix2.y_axis.length()))
    .clamp(0.001, 0.25);
    let [r, g, b] = color.to_rgb_array();
    for paint in draw::svg::paints(path) {
        let stops = match paint.paint {
            usvg::Paint::Color(_) => None,
            usvg::Paint::LinearGradient(gradient) => Some(gradient.stops()),
            usvg::Paint::RadialGradient(gradient) => Some(gradient.stops()),
            usvg::Paint::Pattern(_) => {
                return Err(IconError::Complex("this icon contains a textured paint"));
            }
        };
        let paint_alpha = match stops {
            None => 1.,
            Some([first, rest @ ..])
                if rest.iter().all(|stop| stop.opacity() == first.opacity()) =>
            {
                first.opacity().get()
            }
            Some(_) => {
                return Err(IconError::Complex(
                    "this icon contains a gradient with varying opacity",
                ));
            }
        };
        let mesh = draw::tessellate(
            &draw::svg::path(&paint.path),
            None,
            paint.fill_rule,
            tolerance,
            work,
        )
        .map_err(IconError::Invalid)?;
        if !mesh.indices.is_empty() {
            let bounds = paint.path.bounds();
            commands.push(IconDraw::Path(Box::new(Geometry {
                mesh: mesh.into(),
                depth: None,
                normal: None,
                transform,
                clips: Arc::default(),
                brush: Brush::solid(Color::from_rgb(r, g, b)),
                opacity: paint.opacity * paint_alpha,
                bounds: draw::rect([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]),
            })));
        }
    }
    Ok(())
}
