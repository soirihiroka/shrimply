//! Normalize SVG into reusable WebGPU paths, isolated layers, and image uploads.

use crate::{
    draw::{self, Corners, FillRule, Path, Rect},
    gpu::{
        canvas::{Bitmap, Canvas},
        scene::{Brush, LayerEffect},
    },
    image::codecs,
    svg_brush::brush,
};
use panko::{Affine2, Color, LayerBlendMode, Vec2};
mod filter;
mod pattern;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

#[cfg(feature = "svg-native-text")]
mod text;

const DEFAULT_VIEWPORT: Vec2 = Vec2::new(300., 150.);
const NAMESPACE: &str = "http://www.w3.org/2000/svg";
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 65_536;
const MAX_IMAGE_PIXELS: usize = 16_777_216;

#[derive(Clone, Copy)]
struct Viewport {
    size: Vec2,
    aspect: svgtypes::AspectRatio,
}

impl Viewport {
    fn fit(self, size: Vec2) -> (Vec2, Vec2) {
        use svgtypes::Align;
        let scale = size / self.size;
        let align = match self.aspect.align {
            Align::None => return (size, Vec2::ZERO),
            Align::XMinYMin => [0., 0.],
            Align::XMidYMin => [0.5, 0.],
            Align::XMaxYMin => [1., 0.],
            Align::XMinYMid => [0., 0.5],
            Align::XMidYMid => [0.5, 0.5],
            Align::XMaxYMid => [1., 0.5],
            Align::XMinYMax => [0., 1.],
            Align::XMidYMax => [0.5, 1.],
            Align::XMaxYMax => [1., 1.],
        };
        let frame = self.size
            * if self.aspect.slice {
                scale.max_element()
            } else {
                scale.min_element()
            };
        (frame, (size - frame) * Vec2::from_array(align))
    }
}

pub struct Svg {
    tree: Arc<usvg::Tree>,
    viewport: Option<Viewport>,
    natural_size: Vec2,
    images: HashMap<usize, Bitmap>,
    filters: HashMap<usize, filter::Plan>,
    patterns: HashMap<usize, pattern::Tile>,
}

#[derive(Default)]
struct Prepared {
    images: HashMap<usize, Bitmap>,
    filters: HashMap<usize, filter::Plan>,
    patterns: HashMap<usize, pattern::Tile>,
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
        let size = Vec2::new(bounds.width(), bounds.height());
        let origin = Vec2::new(bounds.min.x, bounds.min.y);
        if !size.is_finite() || !origin.is_finite() || size.min_element() <= 0. {
            return Err("SVG destination must have finite positive dimensions".into());
        }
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
        canvas.save();
        canvas.clip_rect(bounds, Corners::Round(0.));
        canvas.transform(transform);
        if opacity < 1. {
            canvas.save_layer(opacity);
        }
        let paint = brush.map(|brush| (brush, canvas.local_to_device().inverse()));
        self.group_with_brush(canvas, self.tree.root(), paint);
        if opacity < 1. {
            canvas.restore();
        }
        canvas.restore();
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
        // Leave the tile budget to repeating patterns and limit export intermediates.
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
            let high_resolution = Canvas::new(size.map(|side| side * scale));
            high_resolution.transform(Affine2::from_scale(Vec2::splat(scale as f32)));
            self.draw(&high_resolution, bounds, 1.)?;
            canvas.image_tile(bounds, &high_resolution.into_tile(), sampling, 1.);
        } else {
            self.draw(&canvas, bounds, 1.)?;
        }
        let rgba = canvas.read_straight_rgba(panko::Color::TRANSPARENT)?;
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
        canvas.save();
        canvas.transform(crate::draw::svg::transform(node.transform()));
        let filters = self.filters.get(&(node as *const usvg::Group as usize));
        let isolated = node.isolate()
            || filters.is_some()
            || node.clip_path().is_some()
            || node.mask().is_some()
            || node.opacity().get() < 1.
            || node.blend_mode() != usvg::BlendMode::Normal;
        if isolated {
            canvas.save_layer_with(node.opacity().get(), blend_effect(node.blend_mode(), false));
        }
        let content = || {
            if let Some(filters) = filters {
                filters.draw(canvas, |image| {
                    if let Some(root) = image {
                        self.group(canvas, root);
                    } else {
                        self.children(canvas, node, paint);
                    }
                });
            } else {
                self.children(canvas, node, paint);
            }
        };
        let clipped = || {
            if let Some(clip) = node.clip_path() {
                canvas.mask(content, || self.clip_coverage(canvas, clip));
            } else {
                content();
            }
        };
        if let Some(mask) = node.mask() {
            canvas.mask_with(mask.kind() == usvg::MaskType::Luminance, clipped, || {
                self.mask_coverage(canvas, mask)
            });
        } else {
            clipped();
        }
        if isolated {
            canvas.restore();
        }
        canvas.restore();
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
                    for paint in crate::draw::svg::paints(path) {
                        let geometry = draw::svg::path(&paint.path);
                        let mut brush = if let Some((brush, to_root)) = override_brush {
                            brush.transformed(to_root * canvas.local_to_device())
                        } else if let usvg::Paint::Pattern(pattern) = paint.paint {
                            let tile = &self.patterns[&pattern_key(pattern)];
                            tile.draw(canvas, &geometry, paint.fill_rule, paint.opacity, |tile| {
                                self.group(tile, pattern.root())
                            });
                            continue;
                        } else {
                            brush(paint.paint).expect("validated SVG paint")
                        };
                        for stop in &mut brush.stops {
                            stop[3] *= paint.opacity;
                        }
                        canvas.fill_brush(&geometry, brush, paint.fill_rule, None);
                    }
                }
                usvg::Node::Image(image) if image.is_visible() => {
                    let size = image.size();
                    let bounds = crate::draw::rect([0., 0., size.width(), size.height()]);
                    match image.kind() {
                        usvg::ImageKind::SVG(tree) => {
                            canvas.save();
                            canvas.clip_rect(bounds, Corners::Round(0.));
                            self.group(canvas, tree.root());
                            canvas.restore();
                        }
                        kind => canvas.image(
                            bounds,
                            &self.images[&image_key(kind).expect("raster image")],
                            1.,
                        ),
                    }
                }
                _ => {}
            }
        }
    }

    fn clip_coverage(&self, canvas: &Canvas, clip: &usvg::ClipPath) {
        let content = || {
            canvas.save();
            canvas.transform(crate::draw::svg::transform(clip.transform()));
            self.group(canvas, clip.root());
            canvas.restore();
        };
        if let Some(parent) = clip.clip_path() {
            canvas.mask(content, || self.clip_coverage(canvas, parent));
        } else {
            content();
        }
    }

    fn mask_coverage(&self, canvas: &Canvas, mask: &usvg::Mask) {
        let content = || {
            canvas.save();
            canvas.clip_rect(usvg_rect(mask.rect().to_rect()), Corners::Round(0.));
            self.group(canvas, mask.root());
            canvas.restore();
        };
        if let Some(parent) = mask.mask() {
            canvas.mask_with(parent.kind() == usvg::MaskType::Luminance, content, || {
                self.mask_coverage(canvas, parent)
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
        let color = if matches!(paint, usvg::Paint::Pattern(_)) {
            Color::BLACK
        } else {
            let brush = brush(paint).expect("validated SVG paint");
            let [r, g, b, a, _] = brush.stops[0];
            Color::new(r, g, b, a)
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
                    .map(|fill| representative(fill.paint(), fill.opacity().get()));
                let stroke = path.stroke().map(|stroke| {
                    let matrix = transform.matrix2;
                    let scale = (matrix.x_axis.length() * matrix.y_axis.length()).sqrt();
                    (
                        representative(stroke.paint(), stroke.opacity().get()),
                        stroke.width().get() * scale,
                    )
                });
                let path = draw::transform_path(draw::svg::path(path.data()), transform);
                paths.push(VectorPath {
                    path,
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
    let source = std::str::from_utf8(bytes).map_err(|error| format!("SVG text: {error}"))?;
    let xml = usvg::roxmltree::Document::parse(source).map_err(|error| format!("SVG: {error}"))?;
    let has_text = xml
        .descendants()
        .any(|node| node.has_tag_name((NAMESPACE, "text")));
    #[cfg(feature = "svg-native-text")]
    let outlined;
    let document;
    if has_text {
        #[cfg(feature = "svg-native-text")]
        {
            outlined = text::outline(source, &xml)?;
            document = usvg::roxmltree::Document::parse(&outlined)
                .map_err(|error| format!("SVG text outlines: {error}"))?;
        }
        #[cfg(not(feature = "svg-native-text"))]
        {
            return Err("SVG text requires Ika's native typography".into());
        }
    } else {
        document = xml;
    }

    for node in document.descendants().filter(|node| {
        node.has_tag_name((NAMESPACE, "image")) || node.has_tag_name((NAMESPACE, "feImage"))
    }) {
        if let Some(href) = node
            .attributes()
            .find(|attribute| attribute.name() == "href")
        {
            let is_filter_reference =
                node.has_tag_name((NAMESPACE, "feImage")) && href.value().starts_with('#');
            if !is_filter_reference && !href.value().starts_with("data:") {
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
                    tree(&bytes, depth + 1).map(|(tree, ..)| usvg::ImageKind::SVG(tree))
                } else {
                    default_resolver(mime, bytes, options)
                        .ok_or_else(|| format!("Unsupported SVG embedded image type: {mime}"))
                };
                match decoded {
                    Ok(image) => Some(image),
                    Err(error) => {
                        let _ = embedded_error.set(error);
                        None
                    }
                }
            }),
        },
        ..Default::default()
    };
    let parsed =
        usvg::Tree::from_xmltree(&document, &options).map_err(|error| format!("SVG: {error}"))?;
    if let Some(error) = embedded_error.get() {
        return Err(error.clone());
    }
    let root = document.root_element();
    let viewport = root
        .attribute("viewBox")
        .map(|viewbox| -> Result<Viewport, String> {
            let viewbox: svgtypes::ViewBox = viewbox
                .parse()
                .map_err(|error| format!("SVG viewBox: {error}"))?;
            let aspect = root
                .attribute("preserveAspectRatio")
                .map(str::parse)
                .transpose()
                .map_err(|error| format!("SVG preserveAspectRatio: {error}"))?
                .unwrap_or_default();
            let size = Vec2::new(viewbox.w as f32, viewbox.h as f32);
            if !size.is_finite() || size.min_element() <= 0. {
                return Err("SVG viewBox dimensions exceed rendering range".into());
            }
            Ok(Viewport { size, aspect })
        })
        .transpose()?;
    let dimensions = ["width", "height"].map(|axis| {
        root.attribute(axis)
            .and_then(|value| value.parse::<svgtypes::Length>().ok())
            .and_then(|len| css_length(len, None, None).map(|v| v as f32))
    });
    let natural_size = panko::math::intrinsic_size(
        dimensions,
        viewport.map(|viewport| viewport.size),
        DEFAULT_VIEWPORT,
    );
    Ok((parsed, viewport, natural_size))
}

fn usvg_rect(rect: usvg::Rect) -> Rect {
    draw::rect([rect.left(), rect.top(), rect.right(), rect.bottom()])
}

fn css_length(
    length: svgtypes::Length,
    font_size: Option<f64>,
    extent: Option<f64>,
) -> Option<f64> {
    use svgtypes::LengthUnit;
    const CSS_DPI: f64 = 96.;
    let scale = match length.unit {
        LengthUnit::None | LengthUnit::Px => 1.,
        LengthUnit::In => CSS_DPI,
        LengthUnit::Cm => CSS_DPI / 2.54,
        LengthUnit::Mm => CSS_DPI / 25.4,
        LengthUnit::Pt => CSS_DPI / 72.,
        LengthUnit::Pc => CSS_DPI / 6.,
        LengthUnit::Em => font_size?,
        LengthUnit::Ex => font_size? * 0.5,
        LengthUnit::Percent => extent? / 100.,
    };
    Some(length.number * scale)
}

impl Prepared {
    fn paint(&mut self, paint: &usvg::Paint, depth: usize) -> Result<(), String> {
        let usvg::Paint::Pattern(pattern) = paint else {
            brush(paint)?;
            return Ok(());
        };
        let key = pattern_key(pattern);
        if !self.patterns.contains_key(&key) {
            let tile = pattern::Tile::new(pattern)?;
            self.inspect(pattern.root(), depth + 1)?;
            self.patterns.insert(key, tile);
        }
        Ok(())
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
                    if let Some(fill) = path.fill() {
                        self.paint(fill.paint(), depth)?;
                    }
                    if let Some(stroke) = path.stroke() {
                        self.paint(stroke.paint(), depth)?;
                    }
                }
                usvg::Node::Image(image) if image.is_visible() => match image.kind() {
                    usvg::ImageKind::SVG(tree) => self.inspect(tree.root(), depth + 1)?,
                    kind => {
                        let bytes = image_bytes(kind).expect("raster image");
                        let key = Arc::as_ptr(bytes) as usize;
                        if let std::collections::hash_map::Entry::Vacant(entry) =
                            self.images.entry(key)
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
        for primitive in group
            .filters()
            .iter()
            .flat_map(|filter| filter.primitives())
        {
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

fn pattern_key(pattern: &usvg::Pattern) -> usize {
    pattern as *const usvg::Pattern as usize
}

fn image_bytes(kind: &usvg::ImageKind) -> Option<&Arc<Vec<u8>>> {
    match kind {
        usvg::ImageKind::JPEG(bytes)
        | usvg::ImageKind::PNG(bytes)
        | usvg::ImageKind::GIF(bytes)
        | usvg::ImageKind::WEBP(bytes) => Some(bytes),
        usvg::ImageKind::SVG(_) => None,
    }
}

fn image_key(kind: &usvg::ImageKind) -> Option<usize> {
    image_bytes(kind).map(|bytes| Arc::as_ptr(bytes) as usize)
}

const LIGHTER: crate::gpu::scene::Composite =
    crate::gpu::scene::Composite::Arithmetic([0., 1., 1., 0.]);

fn blend_effect(mode: usvg::BlendMode, linear: bool) -> LayerEffect {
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
