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
    with_layer, with_opacity, with_save,
};
use panko::{Affine2, Color, LayerBlendMode, Vec2};
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::{Arc, Mutex, OnceLock},
};

mod filter;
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

enum MaskLayer<'a> {
    Clip(&'a usvg::ClipPath),
    Mask(&'a usvg::Mask),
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
        op: f32,
        draw: impl FnOnce(&Canvas),
    ) {
        let dev = (canvas.local_to_device() * self.transform).matrix2;
        let pixels = (self.extent * Vec2::new(dev.x_axis.length(), dev.y_axis.length()))
            .ceil()
            .clamp(Vec2::ONE, Vec2::splat(MAX_TILE_EDGE));
        let size = pixels.to_array().map(|v| v as u32);
        let tile = {
            let mut rec = self.recorded.lock().expect("SVG pattern recording cache");
            if let Some((prev, tile)) = rec.as_ref()
                && *prev == size
            {
                tile.clone()
            } else {
                let c = Canvas::for_scene(
                    size,
                    Affine2::from_scale(pixels / self.extent),
                    Default::default(),
                    canvas.remaining_work().unwrap_or(usize::MAX),
                );
                draw(&c);
                let tile = c.into_tile();
                if tile.is_valid() {
                    *rec = Some((size, tile.clone()));
                }
                tile
            }
        };
        canvas.fill_tile(path, rule, &tile, self.uv, op);
    }
}

/// Child indices relative to the main document. Referenced resources (masks,
/// filters, patterns, embedded SVGs) are always rendered in full.
#[derive(Clone, Copy, Default)]
pub struct Selection<'a> {
    pub path: &'a [usize],
    pub exclude: bool,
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

impl Svg {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let (tree, viewport, natural_size) = tree(bytes, 0)?;
        Self::prepare(Arc::new(tree), viewport, natural_size, MAX_IMAGE_PIXELS)
    }

    /// Parse and outline text before a caller applies its own scene and image budgets.
    pub fn parse_tree(bytes: &[u8]) -> Result<usvg::Tree, String> {
        tree(bytes, 0).map(|(tree, ..)| tree)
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
        let mut svg = Self {
            tree: Arc::clone(&tree),
            viewport,
            natural_size,
            images: HashMap::new(),
            filters: HashMap::new(),
            patterns: HashMap::new(),
            paths: HashMap::new(),
        };
        let mut budget = (MAX_NODES, max_image_pixels);
        svg.inspect(tree.root(), 0, &mut budget)?;
        Ok(svg)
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
        let (origin, size) = check_bounds(
            bounds,
            "SVG destination must have finite positive dimensions",
        )?;
        let source = Vec2::from_array(self.size());
        let (scale, offset) = match self.viewport {
            Some(vp) => {
                let ((b, bo), (a, ao)) = (vp.fit(source), vp.fit(size));
                let s = a / b;
                (s, ao - bo * s)
            }
            None => (size / source, Vec2::ZERO),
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

    /// Resolve once during scene preparation. Return the node count visited for
    /// callers that enforce a cumulative work budget.
    pub fn part_path(&self, id: &str) -> Result<(Box<[usize]>, usize), String> {
        fn visit(
            group: &usvg::Group,
            id: &str,
            stack: &mut Vec<usize>,
            result: &mut Option<Box<[usize]>>,
            work: &mut usize,
        ) -> Result<(), String> {
            *work += group.children().len();
            for (index, node) in group.children().iter().enumerate() {
                stack.push(index);
                if node.id() == id && result.replace(stack.as_slice().into()).is_some() {
                    return Err(format!("ambiguous SVG id '{id}'"));
                }
                if let usvg::Node::Group(child) = node {
                    visit(child, id, stack, result, work)?;
                }
                stack.pop();
            }
            Ok(())
        }
        if id.is_empty() {
            return Err("an SVG id cannot be empty".into());
        }
        let mut result = None;
        let mut work = 0;
        visit(
            self.tree.root(),
            id,
            &mut Vec::new(),
            &mut result,
            &mut work,
        )?;
        Ok((
            result.ok_or_else(|| format!("no drawable SVG node with id '{id}'"))?,
            work,
        ))
    }

    /// Replace path paints with a shared brush defined in SVG coordinates.
    pub fn draw_with_brush(
        &self,
        canvas: &Canvas,
        bounds: Rect,
        opacity: f32,
        brush: Option<&Brush>,
    ) -> Result<(), String> {
        self.draw_selected(canvas, bounds, opacity, brush, Selection::default())
    }

    /// Render a selected branch with the original document viewport and ancestors.
    pub fn draw_selected(
        &self,
        canvas: &Canvas,
        bounds: Rect,
        opacity: f32,
        brush: Option<&Brush>,
        selection: Selection<'_>,
    ) -> Result<(), String> {
        let mut children = self.tree.root().children();
        for &i in selection.path {
            children = match children.get(i).ok_or("invalid SVG selection path")? {
                usvg::Node::Group(group) => group.children(),
                _ => &[],
            };
        }
        let transform = self.destination(bounds)?;
        if !opacity.is_finite() {
            return Err("SVG opacity must be finite".into());
        }
        with_save(canvas, || {
            canvas.clip_rect(bounds, Corners::Round(0.));
            canvas.transform(transform);
            with_opacity(canvas, opacity, || {
                let paint = brush.map(|b| (b, canvas.local_to_device().inverse()));
                self.group(canvas, self.tree.root(), paint, selection);
            });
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
        codecs::validate_size(size, codecs::MAX_PIXELS)?;
        let canvas = Canvas::new(size);
        let [w, h] = size.map(|s| s as f32);
        let bounds = draw::rect([0., 0., w, h]);
        self.draw(&canvas, bounds, 1.)?;
        crate::image::Raster::from_rgba8(size, canvas.read_straight_rgba(Color::TRANSPARENT)?)
    }

    fn group(
        &self,
        canvas: &Canvas,
        node: &usvg::Group,
        paint: Option<(&Brush, Affine2)>,
        selection: Selection<'_>,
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
            let draw = || {
                let content = || match filters {
                    Some(f) => f.draw(canvas, |img| match img {
                        Some(root) => self.group(canvas, root, None, Selection::default()),
                        None => self.children(canvas, node, paint, selection),
                    }),
                    None => self.children(canvas, node, paint, selection),
                };
                let clipped = || match node.clip_path() {
                    Some(c) => canvas.mask(content, || self.mask_chain(canvas, MaskLayer::Clip(c))),
                    None => content(),
                };
                match node.mask() {
                    Some(m) => {
                        canvas.mask_with(m.kind() == usvg::MaskType::Luminance, clipped, || {
                            self.mask_chain(canvas, MaskLayer::Mask(m));
                        })
                    }
                    None => clipped(),
                }
            };
            if isolated {
                with_layer(
                    canvas,
                    node.opacity().get(),
                    blend_effect(node.blend_mode(), false),
                    draw,
                );
            } else {
                draw();
            }
        });
    }

    fn children(
        &self,
        canvas: &Canvas,
        node: &usvg::Group,
        override_brush: Option<(&Brush, Affine2)>,
        selection: Selection<'_>,
    ) {
        let children = node.children();
        let draw = |child: &usvg::Node, branch| match child {
            usvg::Node::Group(g) => self.group(canvas, g, override_brush, branch),
            usvg::Node::Path(path) if path.is_visible() => {
                for baked in self
                    .paths
                    .get(&(path.as_ref() as *const usvg::Path as usize))
                    .into_iter()
                    .flatten()
                {
                    if let Some((b, to_root)) = override_brush {
                        let mut b = b.transformed(to_root * canvas.local_to_device());
                        for s in &mut b.stops {
                            s[3] *= baked.opacity;
                        }
                        canvas.fill_brush(&baked.path, b, baked.rule, None);
                    } else {
                        match &baked.source {
                            PaintSource::Solid(c) => canvas.fill(&baked.path, *c, baked.rule),
                            PaintSource::Brush(b) => {
                                canvas.fill_brush(&baked.path, b.clone(), baked.rule, None);
                            }
                            PaintSource::Pattern(k) => {
                                let pat = &self.patterns[k];
                                pat.draw(canvas, &baked.path, baked.rule, baked.opacity, |t| {
                                    self.group(t, pat.pattern.root(), None, Selection::default());
                                });
                            }
                        }
                    }
                }
            }
            usvg::Node::Image(img) if img.is_visible() => {
                let s = img.size();
                let bounds = draw::rect_size([s.width(), s.height()]);
                match img.kind() {
                    usvg::ImageKind::SVG(tree) => with_save(canvas, || {
                        canvas.clip_rect(bounds, Corners::SQUARE);
                        self.group(canvas, tree.root(), None, Selection::default());
                    }),
                    kind => {
                        let key = Arc::as_ptr(image_bytes(kind).expect("raster image")) as usize;
                        canvas.image(bounds, &self.images[&key], 1.);
                    }
                }
            }
            _ => {}
        };
        let draw_all = |nodes: &[usvg::Node]| {
            for child in nodes {
                draw(child, Selection::default());
            }
        };
        let Some((&i, path)) = selection.path.split_first() else {
            return draw_all(children);
        };
        if selection.exclude {
            draw_all(&children[..i]);
        }
        if !selection.exclude || !path.is_empty() {
            draw(&children[i], Selection { path, ..selection });
        }
        if selection.exclude {
            draw_all(&children[i + 1..]);
        }
    }

    fn mask_chain(&self, canvas: &Canvas, layer: MaskLayer<'_>) {
        let (root, next) = match layer {
            MaskLayer::Clip(c) => (c.root(), c.clip_path().map(|p| (MaskLayer::Clip(p), false))),
            MaskLayer::Mask(m) => (
                m.root(),
                m.mask()
                    .map(|p| (MaskLayer::Mask(p), p.kind() == usvg::MaskType::Luminance)),
            ),
        };
        let content = || {
            with_save(canvas, || {
                match layer {
                    MaskLayer::Clip(c) => canvas.transform(draw::svg::transform(c.transform())),
                    MaskLayer::Mask(m) => {
                        canvas.clip_rect(draw::svg::rect(m.rect().to_rect()), Corners::SQUARE)
                    }
                }
                self.group(canvas, root, None, Selection::default());
            });
        };
        match next {
            Some((parent, lum)) => {
                canvas.mask_with(lum, content, || self.mask_chain(canvas, parent))
            }
            None => content(),
        }
    }

    fn paint(
        &mut self,
        paint: &usvg::Paint,
        opacity: f32,
        depth: usize,
        budget: &mut (usize, usize),
    ) -> Result<PaintSource, String> {
        match paint {
            usvg::Paint::Color(c) => Ok(PaintSource::Solid(svg_color(*c).with_alpha(opacity))),
            usvg::Paint::Pattern(pattern) => {
                let key = Arc::as_ptr(pattern) as usize;
                if !self.patterns.contains_key(&key) {
                    let tile = PatternTile::new(pattern)?;
                    self.inspect(pattern.root(), depth + 1, budget)?;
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

    fn inspect(
        &mut self,
        group: &usvg::Group,
        depth: usize,
        budget: &mut (usize, usize),
    ) -> Result<(), String> {
        if depth >= MAX_DEPTH {
            return Err("SVG group nesting exceeds the image budget".into());
        }
        if !group.filters().is_empty() {
            self.filters.insert(
                group as *const usvg::Group as usize,
                filter::Plan::new(group.filters())?,
            );
        }
        budget.0 = budget
            .0
            .checked_sub(group.children().len())
            .ok_or("SVG geometry exceeds the node budget")?;
        for node in group.children() {
            match node {
                usvg::Node::Group(child) => self.inspect(child, depth + 1, budget)?,
                usvg::Node::Path(path) => {
                    let key = path.as_ref() as *const usvg::Path as usize;
                    if !self.paths.contains_key(&key) {
                        let mut baked = Vec::new();
                        if path.is_visible() {
                            for p in draw::svg::paints(path) {
                                let source = self.paint(p.paint, p.opacity, depth, budget)?;
                                baked.push(BakedPaint {
                                    path: draw::svg::path(&p.path),
                                    rule: p.fill_rule,
                                    opacity: p.opacity,
                                    source,
                                });
                            }
                        }
                        if baked.len()
                            < usize::from(path.fill().is_some())
                                + usize::from(path.stroke().is_some())
                        {
                            for p in draw::svg::path_paints(path) {
                                self.paint(p, 1., depth, budget)?;
                            }
                        }
                        if !baked.is_empty() {
                            self.paths.insert(key, baked);
                        }
                    }
                }
                usvg::Node::Image(img) if img.is_visible() => match img.kind() {
                    usvg::ImageKind::SVG(tree) => self.inspect(tree.root(), depth + 1, budget)?,
                    kind => {
                        let bytes = image_bytes(kind).expect("raster image");
                        if let Entry::Vacant(entry) = self.images.entry(Arc::as_ptr(bytes) as usize)
                        {
                            let decoded = codecs::decode(bytes, budget.1)?
                                .ok_or("SVG embedded image is not a supported bitmap")?;
                            let size = decoded.size();
                            budget.1 -= size[0] as usize * size[1] as usize;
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
        for prim in group.filters().iter().flat_map(|f| f.primitives()) {
            if let usvg::filter::Kind::Image(img) = prim.kind() {
                self.inspect(img.root(), depth + 1, budget)?;
            }
        }
        for mut cur in [
            group.clip_path().map(MaskLayer::Clip),
            group.mask().map(MaskLayer::Mask),
        ] {
            let mut level = depth + 1;
            while let Some(layer) = cur {
                let (root, next) = match layer {
                    MaskLayer::Clip(c) => (c.root(), c.clip_path().map(MaskLayer::Clip)),
                    MaskLayer::Mask(m) => (m.root(), m.mask().map(MaskLayer::Mask)),
                };
                self.inspect(root, level, budget)?;
                cur = next;
                level += 1;
            }
        }
        Ok(())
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
    let rep = |paint: &usvg::Paint, alpha| {
        let stop0 = |stops: &[usvg::Stop]| {
            stops.first().map_or(Color::BLACK, |s| {
                svg_color(s.color()).with_alpha(s.opacity().get())
            })
        };
        let color = match paint {
            usvg::Paint::Color(c) => svg_color(*c),
            usvg::Paint::LinearGradient(g) => stop0(g.stops()),
            usvg::Paint::RadialGradient(g) => stop0(g.stops()),
            usvg::Paint::Pattern(_) => Color::BLACK,
        };
        color.alpha_multiply(alpha * opacity)
    };
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect_paths(g, transform, opacity, paths),
            usvg::Node::Path(p) if p.is_visible() => {
                let fill_rule = p
                    .fill()
                    .map_or(FillRule::NonZero, |f| draw::svg::fill_rule(f.rule()));
                let fill = p.fill().map(|f| rep(f.paint(), f.opacity().get()));
                let stroke = p.stroke().map(|s| {
                    let m = transform.matrix2;
                    let scale = (m.x_axis.length() * m.y_axis.length()).sqrt();
                    (rep(s.paint(), s.opacity().get()), s.width().get() * scale)
                });
                paths.push(VectorPath {
                    path: draw::transform_path(draw::svg::path(p.data()), transform),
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
    let parse_xml = |text| {
        usvg::roxmltree::Document::parse_with_options(
            text,
            usvg::roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )
    };
    let xml = parse_xml(source).map_err(|e| format!("SVG: {e}"))?;
    let outlined;
    let document = if xml
        .descendants()
        .any(|n| n.has_tag_name((NAMESPACE, "text")))
    {
        outlined = text::outline(source, &xml)?;
        parse_xml(&outlined).map_err(|e| format!("SVG text outlines: {e}"))?
    } else {
        xml
    };

    for node in document
        .descendants()
        .filter(|n| n.has_tag_name((NAMESPACE, "image")) || n.has_tag_name((NAMESPACE, "feImage")))
    {
        if let Some(href) = href_attr(node)
            && !(node.has_tag_name((NAMESPACE, "feImage")) && href.starts_with('#'))
            && !href.starts_with("data:")
        {
            return Err("SVG external images must be embedded before loading".into());
        }
    }
    let embedded_error = OnceLock::new();
    let default_resolver = usvg::ImageHrefResolver::default_data_resolver();
    let options = usvg::Options {
        default_size: usvg::Size::from_wh(DEFAULT_VIEWPORT.x, DEFAULT_VIEWPORT.y)
            .expect("SVG default dimensions"),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|mime, bytes, opts| {
                let decoded = if mime == "image/svg+xml"
                    || (mime == "text/plain"
                        && bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<'))
                {
                    tree(&bytes, depth + 1).map(|(t, ..)| usvg::ImageKind::SVG(t))
                } else {
                    default_resolver(mime, bytes, opts)
                        .ok_or_else(|| format!("Unsupported SVG embedded image type: {mime}"))
                };
                decoded
                    .map_err(|err| {
                        let _ = embedded_error.set(err);
                    })
                    .ok()
            }),
        },
        ..Default::default()
    };
    let parsed = usvg::Tree::from_xmltree(&document, &options).map_err(|e| format!("SVG: {e}"))?;
    if let Some(err) = embedded_error.get() {
        return Err(err.clone());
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
    let dims = ["width", "height"].map(|axis| {
        root.attribute(axis)
            .and_then(|v| v.parse::<svgtypes::Length>().ok())
            .and_then(|len| css_length(len, None, None).map(|v| v as f32))
    });
    Ok((
        parsed,
        viewport,
        panko::math::intrinsic_size(dims, viewport.map(|v| v.size), DEFAULT_VIEWPORT),
    ))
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
        .map(|a| a.value())
}

pub(super) fn css_length(
    len: svgtypes::Length,
    font_size: Option<f64>,
    extent: Option<f64>,
) -> Option<f64> {
    use svgtypes::LengthUnit as U;
    const DPI: f64 = 96.;
    let scale = match len.unit {
        U::None | U::Px => 1.,
        U::In => DPI,
        U::Cm => DPI / 2.54,
        U::Mm => DPI / 25.4,
        U::Pt => DPI / 72.,
        U::Pc => DPI / 6.,
        U::Em => font_size?,
        U::Ex => font_size? * 0.5,
        U::Percent => extent? / 100.,
    };
    Some(len.number * scale)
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
    use LayerBlendMode as L;
    use usvg::BlendMode as S;
    let blend = match mode {
        S::Normal => L::Normal,
        S::Multiply => L::Multiply,
        S::Screen => L::Screen,
        S::Overlay => L::Overlay,
        S::Darken => L::Darken,
        S::Lighten => L::Lighten,
        S::ColorDodge => L::ColorDodge,
        S::ColorBurn => L::ColorBurn,
        S::HardLight => L::HardLight,
        S::SoftLight => L::SoftLight,
        S::Difference => L::Difference,
        S::Exclusion => L::Exclusion,
        S::Hue => L::Hue,
        S::Saturation => L::Saturation,
        S::Color => L::Color,
        S::Luminosity => L::Luminosity,
        S::PlusLighter => {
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
