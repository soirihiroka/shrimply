//! Normalize SVG into reusable WebGPU paths, isolated layers, and image uploads.

use crate::{
    check_bounds,
    draw::{self, Corners, FillRule, Path, Rect},
    gpu::{
        canvas::{Bitmap, Canvas, VectorTile},
        scene::{Brush, Composite, LayerEffect},
    },
    image::codecs,
    svg_brush::{brush, svg_color},
    with_layer, with_save,
};
use panko::{Affine2, Color, LayerBlendMode, Vec2};
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::{Arc, Mutex, OnceLock},
};

mod filter;
#[cfg(feature = "svg-native-text")]
mod text;

pub(super) const DEFAULT_VIEWPORT: Vec2 = Vec2::new(300., 150.);
pub(super) const NAMESPACE: &str = "http://www.w3.org/2000/svg";
pub(super) const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 65_536;
const MAX_IMAGE_PIXELS: usize = 16_777_216;
const MAX_TILE_EDGE: f32 = 4_096.;

#[derive(Clone, Copy)]
struct Viewport {
    size: Vec2,
    aspect: svgtypes::AspectRatio,
}

impl Viewport {
    fn fit(self, size: Vec2) -> (Vec2, Vec2) {
        use svgtypes::Align as A;
        let align = match self.aspect.align {
            A::None => return (size, Vec2::ZERO),
            a => Vec2::new(
                match a {
                    A::XMinYMin | A::XMinYMid | A::XMinYMax => 0.,
                    A::XMidYMin | A::XMidYMid | A::XMidYMax => 0.5,
                    _ => 1.,
                },
                match a {
                    A::XMinYMin | A::XMidYMin | A::XMaxYMin => 0.,
                    A::XMinYMid | A::XMidYMid | A::XMaxYMid => 0.5,
                    _ => 1.,
                },
            ),
        };
        let scale = size / self.size;
        let frame = self.size
            * if self.aspect.slice {
                scale.max_element()
            } else {
                scale.min_element()
            };
        (frame, (size - frame) * align)
    }
}

enum PaintSource {
    Solid(Color),
    Brush(Brush),
    Pattern(usize),
}

struct BakedPaint {
    path: Path,
    rule: FillRule,
    opacity: f32,
    source: PaintSource,
}

struct PatternTile {
    pattern: Arc<usvg::Pattern>,
    extent: Vec2,
    transform: Affine2,
    uv: Affine2,
    recorded: Mutex<Option<([u32; 2], VectorTile)>>,
}

impl PatternTile {
    fn new(pattern: &Arc<usvg::Pattern>) -> Result<Self, String> {
        let transform = draw::svg::transform(pattern.transform());
        let rect = pattern.rect();
        let extent = Vec2::new(rect.width(), rect.height());
        let uv = Affine2::from_scale(Vec2::ONE / extent)
            * Affine2::from_translation(-Vec2::new(rect.x(), rect.y()))
            * transform.inverse();
        if !uv.is_finite() {
            return Err("SVG pattern has invalid dimensions or transform".into());
        }
        Ok(Self {
            pattern: Arc::clone(pattern),
            extent,
            transform,
            uv,
            recorded: Mutex::default(),
        })
    }

    fn draw(
        &self,
        canvas: &Canvas,
        path: &Path,
        rule: FillRule,
        opacity: f32,
        draw: impl FnOnce(&Canvas),
    ) {
        let device = (canvas.local_to_device() * self.transform).matrix2;
        let scale = Vec2::new(device.x_axis.length(), device.y_axis.length());
        let pixels = (self.extent * scale)
            .ceil()
            .clamp(Vec2::ONE, Vec2::splat(MAX_TILE_EDGE));
        let size = pixels.to_array().map(|v| v as u32);
        let tile = {
            let mut recorded = self.recorded.lock().expect("SVG pattern recording cache");
            if let Some((prev, tile)) = recorded.as_ref()
                && *prev == size
            {
                tile.clone()
            } else {
                let tile = Canvas::for_scene(
                    size,
                    Affine2::from_scale(pixels / self.extent),
                    Default::default(),
                    canvas.remaining_work().unwrap_or(usize::MAX),
                );
                draw(&tile);
                let tile = tile.into_tile();
                if tile.is_valid() {
                    *recorded = Some((size, tile.clone()));
                }
                tile
            }
        };
        canvas.fill_tile(path, rule, &tile, self.uv, opacity);
    }
}

pub struct Svg {
    tree: Arc<usvg::Tree>,
    viewport: Option<Viewport>,
    natural_size: Vec2,
    images: HashMap<usize, Bitmap>,
    filters: HashMap<usize, filter::Plan>,
    patterns: HashMap<usize, PatternTile>,
    paths: HashMap<usize, Vec<BakedPaint>>,
}

#[derive(Default)]
struct Prepared {
    images: HashMap<usize, Bitmap>,
    filters: HashMap<usize, filter::Plan>,
    patterns: HashMap<usize, PatternTile>,
    paths: HashMap<usize, Vec<BakedPaint>>,
    nodes: usize,
    pixels: usize,
}

impl Svg {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let (tree, viewport, natural_size) = tree(bytes, 0)?;
        Self::prepare(Arc::new(tree), viewport, natural_size, MAX_IMAGE_PIXELS)
    }

    /// Prepare a validated SVG tree for Ika drawing, stretching it to the supplied bounds.
    pub fn from_tree(tree: Arc<usvg::Tree>, max_image_pixels: usize) -> Result<Self, String> {
        let size = Vec2::new(tree.size().width(), tree.size().height());
        Self::prepare(tree, None, size, max_image_pixels.min(MAX_IMAGE_PIXELS))
    }

    fn prepare(
        tree: Arc<usvg::Tree>,
        viewport: Option<Viewport>,
        natural_size: Vec2,
        max_image_pixels: usize,
    ) -> Result<Self, String> {
        let mut prepared = Prepared {
            nodes: MAX_NODES,
            pixels: max_image_pixels,
            ..Default::default()
        };
        prepared.inspect(tree.root(), 0)?;
        Ok(Self {
            tree,
            viewport,
            natural_size,
            images: prepared.images,
            filters: prepared.filters,
            patterns: prepared.patterns,
            paths: prepared.paths,
        })
    }

    pub fn size(&self) -> [f32; 2] {
        [self.tree.size().width(), self.tree.size().height()]
    }

    /// Natural file size inferred from authored lengths and the view box.
    pub fn natural_size(&self) -> [f32; 2] {
        self.natural_size.to_array()
    }

    pub fn decoded_image_bytes(&self) -> usize {
        self.images.values().map(|image| image.pixels().len()).sum()
    }

    fn destination(&self, bounds: Rect) -> Result<Affine2, String> {
        let (origin, size) =
            check_bounds(bounds, "SVG destination must have finite positive dimensions")?;
        let source = Vec2::from_array(self.size());
        let (scale, offset) = if let Some(viewport) = self.viewport {
            let (before, before_offset) = viewport.fit(source);
            let (after, after_offset) = viewport.fit(size);
            let scale = after / before;
            (scale, after_offset - before_offset * scale)
        } else {
            (size / source, Vec2::ZERO)
        };
        let transform = Affine2::from_scale_angle_translation(scale, 0., origin + offset);
        if !transform.is_finite() {
            return Err("SVG viewport transform exceeds rendering range".into());
        }
        Ok(transform)
    }

    pub fn draw(&self, canvas: &Canvas, bounds: Rect, opacity: f32) -> Result<(), String> {
        self.draw_with_brush(canvas, bounds, opacity, None)
    }

    /// Replace path paints with a shared brush defined in SVG coordinates.
    pub fn draw_with_brush(
        &self,
        canvas: &Canvas,
        bounds: Rect,
        opacity: f32,
        brush: Option<&Brush>,
    ) -> Result<(), String> {
        let transform = self.destination(bounds)?;
        if !opacity.is_finite() {
            return Err("SVG opacity must be finite".into());
        }
        with_save(canvas, || {
            canvas.clip_rect(bounds, Corners::Round(0.));
            canvas.transform(transform);
            let draw = || {
                let paint = brush.map(|b| (b, canvas.local_to_device().inverse()));
                self.group_with_brush(canvas, self.tree.root(), paint);
            };
            if opacity < 1. {
                with_layer(canvas, opacity, LayerEffect::Normal, draw);
            } else {
                draw();
            }
        });
        Ok(())
    }

    /// Flatten the path geometry in document order for authoring transitions.
    pub fn vector_paths(&self, bounds: Rect) -> Result<Vec<VectorPath>, String> {
        let mut paths = Vec::new();
        collect_paths(self.tree.root(), self.destination(bounds)?, 1., &mut paths);
        Ok(paths)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn rasterize(&self, size: [u32; 2]) -> Result<crate::image::Raster, String> {
        use crate::gpu::canvas::TileSampling;

        codecs::validate_size(size, codecs::MAX_PIXELS)?;
        let canvas = Canvas::new(size);
        let [width, height] = size.map(|side| side as f32);
        let bounds = draw::rect([0., 0., width, height]);
        let pixels = u64::from(size[0]) * u64::from(size[1]);
        let sampling = [TileSampling::Resolve4x, TileSampling::Resolve2x]
            .into_iter()
            .find(|sampling| {
                let scale = sampling.scale();
                self.patterns.is_empty()
                    && pixels * u64::from(scale * scale) <= 4_194_304
                    && size.iter().all(|side| *side <= 4096 / scale)
            });
        if let Some(sampling) = sampling {
            let scale = sampling.scale();
            let hi = Canvas::new(size.map(|side| side * scale));
            hi.transform(Affine2::from_scale(Vec2::splat(scale as f32)));
            self.draw(&hi, bounds, 1.)?;
            canvas.image_tile(bounds, &hi.into_tile(), sampling, 1.);
        } else {
            self.draw(&canvas, bounds, 1.)?;
        }
        let rgba = canvas.read_straight_rgba(Color::TRANSPARENT)?;
        crate::image::Raster::from_rgba8(size, rgba)
    }

    fn group(&self, canvas: &Canvas, node: &usvg::Group) {
        self.group_with_brush(canvas, node, None);
    }

    fn group_with_brush(
        &self,
        canvas: &Canvas,
        node: &usvg::Group,
        paint: Option<(&Brush, Affine2)>,
    ) {
        with_save(canvas, || {
            canvas.transform(draw::svg::transform(node.transform()));
            let filters = self.filters.get(&(node as *const usvg::Group as usize));
            let isolated = node.isolate()
                || filters.is_some()
                || node.clip_path().is_some()
                || node.mask().is_some()
                || node.opacity().get() < 1.
                || node.blend_mode() != usvg::BlendMode::Normal;
            let body = || {
                let content = || {
                    if let Some(filters) = filters {
                        filters.draw(canvas, |image| match image {
                            Some(root) => self.group(canvas, root),
                            None => self.children(canvas, node, paint),
                        });
                    } else {
                        self.children(canvas, node, paint);
                    }
                };
                let clipped = || {
                    if let Some(clip) = node.clip_path() {
                        canvas.mask(content, || {
                            self.mask_chain(
                                canvas,
                                clip,
                                &|c, l| c.transform(draw::svg::transform(l.transform())),
                                &usvg::ClipPath::root,
                                &|l| l.clip_path().map(|p| (p, false)),
                            );
                        });
                    } else {
                        content();
                    }
                };
                if let Some(mask) = node.mask() {
                    canvas.mask_with(mask.kind() == usvg::MaskType::Luminance, clipped, || {
                        self.mask_chain(
                            canvas,
                            mask,
                            &|c, l| c.clip_rect(usvg_rect(l.rect().to_rect()), Corners::Round(0.)),
                            &usvg::Mask::root,
                            &|l| l.mask().map(|p| (p, p.kind() == usvg::MaskType::Luminance)),
                        );
                    });
                } else {
                    clipped();
                }
            };
            if isolated {
                with_layer(
                    canvas,
                    node.opacity().get(),
                    blend_effect(node.blend_mode(), false),
                    body,
                );
            } else {
                body();
            }
        });
    }

    fn children(
        &self,
        canvas: &Canvas,
        node: &usvg::Group,
        override_brush: Option<(&Brush, Affine2)>,
    ) {
        for child in node.children() {
            match child {
                usvg::Node::Group(group) => self.group_with_brush(canvas, group, override_brush),
                usvg::Node::Path(path) if path.is_visible() => {
                    let Some(paints) = self.paths.get(&(path as *const usvg::Path as usize)) else {
                        continue;
                    };
                    for baked in paints {
                        if let Some((brush, to_root)) = override_brush {
                            let mut b = brush.transformed(to_root * canvas.local_to_device());
                            for stop in &mut b.stops {
                                stop[3] *= baked.opacity;
                            }
                            canvas.fill_brush(&baked.path, b, baked.rule, None);
                        } else {
                            match &baked.source {
                                PaintSource::Solid(color) => {
                                    canvas.fill(&baked.path, *color, baked.rule);
                                }
                                PaintSource::Brush(b) => {
                                    canvas.fill_brush(
                                        &baked.path,
                                        b.transformed(Affine2::IDENTITY),
                                        baked.rule,
                                        None,
                                    );
                                }
                                PaintSource::Pattern(key) => {
                                    let pat = &self.patterns[key];
                                    pat.draw(canvas, &baked.path, baked.rule, baked.opacity, |t| {
                                        self.group(t, pat.pattern.root());
                                    });
                                }
                            }
                        }
                    }
                }
                usvg::Node::Image(image) if image.is_visible() => {
                    let size = image.size();
                    let bounds = draw::rect([0., 0., size.width(), size.height()]);
                    match image.kind() {
                        usvg::ImageKind::SVG(tree) => with_save(canvas, || {
                            canvas.clip_rect(bounds, Corners::Round(0.));
                            self.group(canvas, tree.root());
                        }),
                        kind => {
                            let key = Arc::as_ptr(image_bytes(kind).expect("raster image")) as usize;
                            canvas.image(bounds, &self.images[&key], 1.);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn mask_chain<'a, T>(
        &self,
        canvas: &Canvas,
        layer: &'a T,
        apply: &impl Fn(&Canvas, &'a T),
        root: &impl Fn(&'a T) -> &'a usvg::Group,
        parent: &impl Fn(&'a T) -> Option<(&'a T, bool)>,
    ) {
        let content = || {
            with_save(canvas, || {
                apply(canvas, layer);
                self.group(canvas, root(layer));
            });
        };
        if let Some((next, luminance)) = parent(layer) {
            canvas.mask_with(luminance, content, || {
                self.mask_chain(canvas, next, apply, root, parent);
            });
        } else {
            content();
        }
    }
}

pub struct VectorPath {
    pub path: Path,
    pub fill_rule: FillRule,
    pub fill: Option<Color>,
    pub stroke: Option<(Color, f32)>,
}

fn collect_paths(
    group: &usvg::Group,
    transform: Affine2,
    opacity: f32,
    paths: &mut Vec<VectorPath>,
) {
    let transform = transform * draw::svg::transform(group.transform());
    let opacity = opacity * group.opacity().get();
    let representative = |paint: &usvg::Paint, alpha| {
        let first_stop = |stops: &[usvg::Stop]| {
            stops.first().map_or(Color::BLACK, |s| {
                svg_color(s.color()).with_alpha(s.opacity().get())
            })
        };
        let color = match paint {
            usvg::Paint::Color(c) => svg_color(*c),
            usvg::Paint::LinearGradient(g) => first_stop(g.stops()),
            usvg::Paint::RadialGradient(g) => first_stop(g.stops()),
            usvg::Paint::Pattern(_) => Color::BLACK,
        };
        color.alpha_multiply(alpha * opacity)
    };
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => collect_paths(group, transform, opacity, paths),
            usvg::Node::Path(path) if path.is_visible() => {
                let fill_rule = match path.fill().map(usvg::Fill::rule) {
                    Some(usvg::FillRule::EvenOdd) => FillRule::EvenOdd,
                    _ => FillRule::NonZero,
                };
                let fill = path
                    .fill()
                    .map(|f| representative(f.paint(), f.opacity().get()));
                let stroke = path.stroke().map(|s| {
                    let m = transform.matrix2;
                    let scale = (m.x_axis.length() * m.y_axis.length()).sqrt();
                    (
                        representative(s.paint(), s.opacity().get()),
                        s.width().get() * scale,
                    )
                });
                paths.push(VectorPath {
                    path: draw::transform_path(draw::svg::path(path.data()), transform),
                    fill_rule,
                    fill,
                    stroke,
                });
            }
            _ => {}
        }
    }
}

fn tree(bytes: &[u8], depth: usize) -> Result<(usvg::Tree, Option<Viewport>, Vec2), String> {
    if depth >= MAX_DEPTH || bytes.len() > codecs::MAX_SOURCE_BYTES {
        return Err("SVG source or embedded nesting exceeds the image budget".into());
    }
    let source = std::str::from_utf8(bytes).map_err(|e| format!("SVG text: {e}"))?;
    let xml = usvg::roxmltree::Document::parse(source).map_err(|e| format!("SVG: {e}"))?;
    let has_text = xml.descendants().any(|n| n.has_tag_name((NAMESPACE, "text")));
    #[cfg(feature = "svg-native-text")]
    let outlined;
    let document;
    if has_text {
        #[cfg(feature = "svg-native-text")]
        {
            outlined = text::outline(source, &xml)?;
            document = usvg::roxmltree::Document::parse(&outlined)
                .map_err(|e| format!("SVG text outlines: {e}"))?;
        }
        #[cfg(not(feature = "svg-native-text"))]
        return Err("SVG text requires Ika's native typography".into());
    } else {
        document = xml;
    }

    for node in document.descendants().filter(|n| {
        n.has_tag_name((NAMESPACE, "image")) || n.has_tag_name((NAMESPACE, "feImage"))
    }) {
        if let Some(href) = href_attr(node) {
            let is_filter_ref = node.has_tag_name((NAMESPACE, "feImage")) && href.starts_with('#');
            if !is_filter_ref && !href.starts_with("data:") {
                return Err("SVG external images must be embedded before loading".into());
            }
        }
    }
    let embedded_error = OnceLock::new();
    let default_resolver = usvg::ImageHrefResolver::default_data_resolver();
    let options = usvg::Options {
        default_size: usvg::Size::from_wh(DEFAULT_VIEWPORT.x, DEFAULT_VIEWPORT.y)
            .expect("SVG default dimensions"),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|mime, bytes, options| {
                let decoded = if mime == "image/svg+xml"
                    || (mime == "text/plain"
                        && bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<'))
                {
                    tree(&bytes, depth + 1).map(|(t, ..)| usvg::ImageKind::SVG(t))
                } else {
                    default_resolver(mime, bytes, options)
                        .ok_or_else(|| format!("Unsupported SVG embedded image type: {mime}"))
                };
                match decoded {
                    Ok(image) => Some(image),
                    Err(err) => {
                        let _ = embedded_error.set(err);
                        None
                    }
                }
            }),
        },
        ..Default::default()
    };
    let parsed = usvg::Tree::from_xmltree(&document, &options).map_err(|e| format!("SVG: {e}"))?;
    if let Some(error) = embedded_error.get() {
        return Err(error.clone());
    }
    let root = document.root_element();
    let viewport = parse_viewbox(root, "SVG viewBox")?
        .map(|vb| -> Result<Viewport, String> {
            let aspect = root
                .attribute("preserveAspectRatio")
                .map(str::parse)
                .transpose()
                .map_err(|e| format!("SVG preserveAspectRatio: {e}"))?
                .unwrap_or_default();
            let size = Vec2::new(vb.w as f32, vb.h as f32);
            if !size.is_finite() || size.min_element() <= 0. {
                return Err("SVG viewBox dimensions exceed rendering range".into());
            }
            Ok(Viewport { size, aspect })
        })
        .transpose()?;
    let dimensions = ["width", "height"].map(|axis| {
        root.attribute(axis)
            .and_then(|v| v.parse::<svgtypes::Length>().ok())
            .and_then(|len| css_length(len, None, None).map(|v| v as f32))
    });
    let natural_size =
        panko::math::intrinsic_size(dimensions, viewport.map(|v| v.size), DEFAULT_VIEWPORT);
    Ok((parsed, viewport, natural_size))
}

pub(super) fn parse_viewbox(
    node: usvg::roxmltree::Node<'_, '_>,
    ctx: &str,
) -> Result<Option<svgtypes::ViewBox>, String> {
    node.attribute("viewBox")
        .map(|v| v.parse().map_err(|e| format!("{ctx}: {e}")))
        .transpose()
}

pub(super) fn href_attr<'a, 'input: 'a>(
    node: usvg::roxmltree::Node<'a, 'input>,
) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == "href")
        .map(usvg::roxmltree::Attribute::value)
}

pub(super) fn usvg_rect(rect: usvg::Rect) -> Rect {
    draw::rect([rect.left(), rect.top(), rect.right(), rect.bottom()])
}

pub(super) fn css_length(
    length: svgtypes::Length,
    font_size: Option<f64>,
    extent: Option<f64>,
) -> Option<f64> {
    use svgtypes::LengthUnit as U;
    const CSS_DPI: f64 = 96.;
    let scale = match length.unit {
        U::None | U::Px => 1.,
        U::In => CSS_DPI,
        U::Cm => CSS_DPI / 2.54,
        U::Mm => CSS_DPI / 25.4,
        U::Pt => CSS_DPI / 72.,
        U::Pc => CSS_DPI / 6.,
        U::Em => font_size?,
        U::Ex => font_size? * 0.5,
        U::Percent => extent? / 100.,
    };
    Some(length.number * scale)
}

impl Prepared {
    fn paint(
        &mut self,
        paint: &usvg::Paint,
        opacity: f32,
        depth: usize,
    ) -> Result<PaintSource, String> {
        match paint {
            usvg::Paint::Color(c) => Ok(PaintSource::Solid(svg_color(*c).with_alpha(opacity))),
            usvg::Paint::Pattern(pattern) => {
                let key = Arc::as_ptr(pattern) as usize;
                if !self.patterns.contains_key(&key) {
                    let tile = PatternTile::new(pattern)?;
                    self.inspect(pattern.root(), depth + 1)?;
                    self.patterns.insert(key, tile);
                }
                Ok(PaintSource::Pattern(key))
            }
            _ => {
                let mut b = brush(paint)?;
                for stop in &mut b.stops {
                    stop[3] *= opacity;
                }
                Ok(PaintSource::Brush(b))
            }
        }
    }

    fn inspect(&mut self, group: &usvg::Group, depth: usize) -> Result<(), String> {
        if depth >= MAX_DEPTH {
            return Err("SVG group nesting exceeds the image budget".into());
        }
        if !group.filters().is_empty() {
            self.filters.insert(
                group as *const usvg::Group as usize,
                filter::Plan::new(group.filters())?,
            );
        }
        self.nodes = self
            .nodes
            .checked_sub(group.children().len())
            .ok_or("SVG geometry exceeds the node budget")?;
        for node in group.children() {
            match node {
                usvg::Node::Group(child) => self.inspect(child, depth + 1)?,
                usvg::Node::Path(path) => {
                    let key = path as *const usvg::Path as usize;
                    if !self.paths.contains_key(&key) {
                        let mut baked = Vec::new();
                        let order = match path.paint_order() {
                            usvg::PaintOrder::FillAndStroke => [true, false],
                            usvg::PaintOrder::StrokeAndFill => [false, true],
                        };
                        for is_fill in order {
                            if is_fill {
                                if let Some(fill) = path.fill() {
                                    let opacity = fill.opacity().get();
                                    let source = self.paint(fill.paint(), opacity, depth)?;
                                    if path.is_visible() {
                                        let rule = match fill.rule() {
                                            usvg::FillRule::NonZero => FillRule::NonZero,
                                            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                                        };
                                        baked.push(BakedPaint {
                                            path: draw::svg::path(path.data()),
                                            rule,
                                            opacity,
                                            source,
                                        });
                                    }
                                }
                            } else if let Some(stroke) = path.stroke() {
                                let opacity = stroke.opacity().get();
                                let source = self.paint(stroke.paint(), opacity, depth)?;
                                if path.is_visible()
                                    && let Some(stroked) =
                                        path.data().stroke(&stroke.to_tiny_skia(), 1.)
                                {
                                    baked.push(BakedPaint {
                                        path: draw::svg::path(&stroked),
                                        rule: FillRule::NonZero,
                                        opacity,
                                        source,
                                    });
                                }
                            }
                        }
                        if !baked.is_empty() {
                            self.paths.insert(key, baked);
                        }
                    }
                }
                usvg::Node::Image(image) if image.is_visible() => match image.kind() {
                    usvg::ImageKind::SVG(tree) => self.inspect(tree.root(), depth + 1)?,
                    kind => {
                        let bytes = image_bytes(kind).expect("raster image");
                        if let Entry::Vacant(entry) = self.images.entry(Arc::as_ptr(bytes) as usize)
                        {
                            let decoded = codecs::decode(bytes, self.pixels)?
                                .ok_or("SVG embedded image is not a supported bitmap")?;
                            let size = decoded.size();
                            self.pixels -= size[0] as usize * size[1] as usize;
                            entry.insert(Bitmap::new(size, decoded.rgba8()?)?);
                        }
                    }
                },
                usvg::Node::Text(_) => {
                    return Err("SVG text was not converted to Ika outlines".into());
                }
                usvg::Node::Image(_) => {}
            }
        }
        for primitive in group.filters().iter().flat_map(|f| f.primitives()) {
            if let usvg::filter::Kind::Image(image) = primitive.kind() {
                self.inspect(image.root(), depth + 1)?;
            }
        }
        self.inspect_chain(
            group.clip_path(),
            depth + 1,
            usvg::ClipPath::root,
            usvg::ClipPath::clip_path,
        )?;
        self.inspect_chain(group.mask(), depth + 1, usvg::Mask::root, usvg::Mask::mask)
    }

    fn inspect_chain<'a, T>(
        &mut self,
        mut current: Option<&'a T>,
        mut level: usize,
        root: impl Fn(&'a T) -> &'a usvg::Group,
        next: impl Fn(&'a T) -> Option<&'a T>,
    ) -> Result<(), String> {
        while let Some(layer) = current {
            self.inspect(root(layer), level)?;
            current = next(layer);
            level += 1;
        }
        Ok(())
    }
}

fn image_bytes(kind: &usvg::ImageKind) -> Option<&Arc<Vec<u8>>> {
    match kind {
        usvg::ImageKind::JPEG(b)
        | usvg::ImageKind::PNG(b)
        | usvg::ImageKind::GIF(b)
        | usvg::ImageKind::WEBP(b) => Some(b),
        usvg::ImageKind::SVG(_) => None,
    }
}

pub(super) const LIGHTER: Composite = Composite::Arithmetic([0., 1., 1., 0.]);

pub(super) fn blend_effect(mode: usvg::BlendMode, linear: bool) -> LayerEffect {
    use usvg::BlendMode as Svg;
    let blend = match mode {
        Svg::Normal => LayerBlendMode::Normal,
        Svg::Multiply => LayerBlendMode::Multiply,
        Svg::Screen => LayerBlendMode::Screen,
        Svg::Overlay => LayerBlendMode::Overlay,
        Svg::Darken => LayerBlendMode::Darken,
        Svg::Lighten => LayerBlendMode::Lighten,
        Svg::ColorDodge => LayerBlendMode::ColorDodge,
        Svg::ColorBurn => LayerBlendMode::ColorBurn,
        Svg::HardLight => LayerBlendMode::HardLight,
        Svg::SoftLight => LayerBlendMode::SoftLight,
        Svg::Difference => LayerBlendMode::Difference,
        Svg::Exclusion => LayerBlendMode::Exclusion,
        Svg::Hue => LayerBlendMode::Hue,
        Svg::Saturation => LayerBlendMode::Saturation,
        Svg::Color => LayerBlendMode::Color,
        Svg::Luminosity => LayerBlendMode::Luminosity,
        Svg::PlusLighter => {
            return LayerEffect::Composite {
                operation: LIGHTER,
                linear,
            };
        }
    };
    if linear {
        LayerEffect::BlendLinear(blend)
    } else {
        LayerEffect::Blend(blend)
    }
}
