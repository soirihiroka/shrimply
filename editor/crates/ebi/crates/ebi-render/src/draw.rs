use crate::{
    Recording, Renderer,
    geometry::{self, Mesh, Rect, corners, rect, rect_size},
};
use ebi_core::{
    math::to_f64,
    paint::{LineCap, LineJoin, StrokeStyle},
    *,
};
use ebi_data::media::Prepared;
use ika::draw::{self, Corners, FillRule, Path, StrokeOptions};
use panko::{Affine2, Vec2 as Point};
use std::sync::Arc;

pub(crate) use ika::gpu::scene::Brush;
use ika::gpu::{
    canvas::{Canvas, DisplayList},
    scene::{self as render, Clip, Region},
};

fn brush_for_paint(paint: &Paint, bounds: Rect) -> Result<Brush, String> {
    match paint {
        Paint::Solid(color) => Ok(Brush::solid(panko::Color::from(color.srgba()?))),
        Paint::LinearGradient { angle, stops } => {
            let [start, end] = math::paint::gradient_endpoints(
                [
                    bounds.min.x.into(),
                    bounds.min.y.into(),
                    bounds.max.x.into(),
                    bounds.max.y.into(),
                ],
                *angle,
            )?
            .map(|p| Point::new(p[0] as f32, p[1] as f32));
            let stops = stops
                .iter()
                .map(|s| {
                    let [r, g, b, a] = s.color.srgba()?;
                    Ok([r, g, b, a, to_f64(s.offset)? as f32])
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Brush::linear(
                stops,
                Brush::linear_axis(start, end, Affine2::IDENTITY),
                render::Spread::Pad,
            ))
        }
    }
}

fn brush_transparent(brush: &Brush) -> bool {
    brush.stops.iter().all(|stop| stop[3] <= 0.)
}

fn stroke_opts(width: f32, style: StrokeStyle) -> StrokeOptions {
    let cap = match style.cap {
        LineCap::Butt => draw::LineCap::Butt,
        LineCap::Round => draw::LineCap::Round,
        LineCap::Square => draw::LineCap::Square,
    };
    let join = match style.join {
        LineJoin::Round => draw::LineJoin::Round,
        LineJoin::Bevel => draw::LineJoin::Bevel,
        LineJoin::Miter => draw::LineJoin::Miter,
    };
    draw::stroke_options(width)
        .with_line_cap(cap)
        .with_line_join(join)
}

fn bounds_of(points: impl IntoIterator<Item = Point>) -> Rect {
    Rect::from_points(points.into_iter().map(|p| draw::Point::new(p.x, p.y)))
}

fn transformed_rect(transform: Affine2, bounds: Rect) -> Rect {
    bounds_of(
        corners(bounds)
            .into_iter()
            .map(|p| transform.transform_point2(Point::from_array(p))),
    )
}

#[derive(Clone)]
pub(crate) enum Image {
    Bitmap(Arc<ebi_core::math::texture::Texture>),
    Shader(Arc<ebi_core::math::texture::shader::Image>),
    #[cfg(target_arch = "wasm32")]
    WebVideo {
        frame: std::rc::Rc<ika::video::BrowserFrame>,
        depth: bool,
    },
    #[cfg(not(target_arch = "wasm32"))]
    NativeVideo(crate::video::Frame),
}

enum SvgStyle<'a> {
    Original(Option<&'a media::SvgPart>),
    Tint(&'a Paint),
}

struct AsciinemaFrame {
    recording: Arc<ika::asciinema::Recording>,
    time_seconds: f64,
    style: ika::asciinema::Style,
}

enum MediaImage {
    Raster(Image),
    Svg(Arc<ika::svg::Svg>),
    Asciinema(AsciinemaFrame),
}

fn cached_asciinema(
    fingerprint: &str,
    bytes: &[u8],
) -> Result<Arc<ika::asciinema::Recording>, String> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<String, Arc<ika::asciinema::Recording>>> = RefCell::new(HashMap::new());
    }
    CACHE.with_borrow_mut(|cache| {
        if let Some(hit) = cache.get(fingerprint) {
            return Ok(hit.clone());
        }
        if cache.len() >= 64 {
            cache.clear();
        }
        let rec = Arc::new(ika::asciinema::Recording::parse(bytes)?);
        cache.insert(fingerprint.to_owned(), rec.clone());
        Ok(rec)
    })
}

pub(crate) enum Surface {
    BuiltIn(render::Material<'static>),
    Shader {
        source: Arc<str>,
        inputs: [[f32; 4]; 4],
        backdrop: bool,
        work: usize,
    },
}

impl Surface {
    pub(crate) fn new(
        material: &Material,
        element: &Element,
        transform: Affine2,
    ) -> Result<Option<Self>, String> {
        use render::materials::{Eggshell, Glass, Hatches, Marble, Paper};
        let m = transform.matrix2;
        let scale = m.x_axis.length().min(m.y_axis.length());
        let color = |value: &Color| value.srgba().map(panko::Color::from);
        let zero = Fraction::from(0);
        let built = match material {
            Material::Glass {
                blur,
                refraction,
                tint,
            } => {
                if *blur == 0. && *refraction == 0. && tint.0.a == zero {
                    return Ok(None);
                }
                Glass {
                    tint: color(tint)?,
                    blur: (blur * scale).min(128.),
                    refraction: (refraction * scale).min(128.),
                    corners: geometry::box_corners(element)?,
                }
                .material()
            }
            Material::Paper {
                color: base,
                grain,
                scale,
                ..
            }
            | Material::Eggshell {
                color: base,
                grain,
                scale,
            } => {
                if base.0.a == zero {
                    return Ok(None);
                }
                let seed = match material {
                    Material::Paper { seed, .. } => *seed,
                    _ => 0.,
                };
                let surface = Paper {
                    color: color(base)?,
                    grain: *grain,
                    scale: *scale,
                    seed,
                };
                if matches!(material, Material::Paper { .. }) {
                    surface.material()
                } else {
                    Eggshell(surface).material()
                }
            }
            Material::Marble {
                color: base,
                vein,
                contrast,
                scale,
            } => {
                if base.0.a == zero && (vein.0.a == zero || *contrast == 0.) {
                    return Ok(None);
                }
                Marble {
                    color: color(base)?,
                    vein: color(vein)?,
                    contrast: *contrast,
                    scale: *scale,
                }
                .material()
            }
            Material::Hatches {
                color: ink,
                density,
                angle,
                width,
                crosshatch,
                length,
                roughness,
            } => {
                if ink.0.a == zero || *width == 0. {
                    return Ok(None);
                }
                Hatches {
                    color: color(ink)?,
                    density: *density,
                    angle: angle.rem_euclid(360.).to_radians(),
                    width: *width,
                    cross: *crosshatch,
                    length: *length,
                    roughness: *roughness,
                }
                .material()
            }
            Material::Shader {
                source,
                inputs,
                backdrop,
                work,
            } => {
                return Ok(Some(Self::Shader {
                    source: source.clone(),
                    inputs: *inputs,
                    backdrop: *backdrop,
                    work: *work,
                }));
            }
        };
        Ok(Some(Self::BuiltIn(built)))
    }

    fn ripple(ripple: &ebi_core::ripple::Ripple) -> Result<Option<Self>, String> {
        if ripple.tint.0.a == 0.into() {
            return Ok(None);
        }
        Ok(Some(Self::BuiltIn(
            render::materials::Ripple {
                tint: panko::Color::from(ripple.tint.srgba()?),
                origin: [
                    geometry::f32_frac(ripple.origin[0])?,
                    geometry::f32_frac(ripple.origin[1])?,
                ],
                progress: geometry::f32_frac(ripple.phase)?,
                elapsed_ms: (to_f64(ripple.elapsed)? * 1000.) as f32,
                grain: geometry::f32_frac(ripple.grain)?,
            }
            .material(),
        )))
    }

    pub(crate) fn material(&self) -> render::Material<'_> {
        match self {
            Self::BuiltIn(material) => *material,
            Self::Shader {
                source,
                inputs,
                backdrop,
                ..
            } => render::Material {
                wgsl: source,
                inputs: *inputs,
                backdrop: backdrop.then_some(render::Backdrop::Raw),
            },
        }
    }

    fn work(&self) -> usize {
        match self {
            Self::BuiltIn(_) => 1,
            Self::Shader { work, .. } => (*work).max(1),
        }
    }
}

impl Image {
    fn render_image(&self) -> render::Image<'_> {
        match self {
            Self::Bitmap(image) => render::Image::Bitmap {
                revision: image.revision(),
                size: [image.width(), image.height()],
                pixels: image.pixels(),
                sampling: render::ImageSampling::Nearest,
                premultiplied: false,
            },
            #[cfg(target_arch = "wasm32")]
            Self::WebVideo {
                frame,
                depth: false,
            } if let Some(texture) = frame.external_texture() => {
                render::Image::ExternalVideo(texture, render::ImageSampling::Linear)
            }
            #[cfg(target_arch = "wasm32")]
            Self::WebVideo { frame, .. } => match frame.data() {
                ika::video::BrowserVideo::External(video) => render::Image::WebVideo {
                    frame: video,
                    id: frame.id(),
                    sampling: render::ImageSampling::Linear,
                },
                ika::video::BrowserVideo::Texture {
                    view,
                    premultiplied,
                } => render::Image::Texture {
                    view,
                    sampling: render::ImageSampling::Linear,
                    premultiplied: *premultiplied,
                },
            },
            #[cfg(not(target_arch = "wasm32"))]
            Self::NativeVideo(video) => render::Image::Input(video.frame.id()),
            Self::Shader(image) => render::Image::Shader {
                identity: Arc::as_ptr(image) as usize,
                shader: render::Shader {
                    wgsl: &image.kernel.wgsl,
                    inputs: &image.kernel.inputs,
                    size: image.size,
                    groups: math::texture::shader::workgroups(image.size),
                },
            },
        }
    }
}

pub(crate) enum Payload {
    Discs(Arc<[draw::Disc]>),
    Plain,
    Face(Arc<math::spatial::Face>),
    Stroke(Arc<math::spatial::Stroke>, f32),
    Image(Image),
    Surface(Surface),
}

pub(crate) struct Primitive {
    pub geometry: render::Geometry,
    pub payload: Payload,
    pub stroke_hit: bool,
    pub hit: Option<Arc<crate::Hit>>,
}

pub(crate) enum Command {
    Canvas {
        list: Box<DisplayList>,
        hit: Arc<crate::Hit>,
    },
    Draw(Box<Primitive>),
    Mesh(
        Box<(
            render::Geometry,
            ika::scene_3d::Projection,
            ika::scene_3d::Mesh<math::mesh_shader::Material>,
        )>,
        Rect,
        Arc<crate::Hit>,
    ),
    Layer {
        depth: bool,
        commands: Vec<Command>,
        opacity: f32,
        region: Region,
        backdrop: bool,
        effect: render::LayerEffect,
    },
    Replay(Arc<Recording>),
    Transform {
        transform: Affine2,
        clip: Option<Clip>,
        commands: Vec<Command>,
    },
}

impl Command {
    pub(crate) fn preserves_opaque_alpha(&self) -> bool {
        match self {
            Self::Draw(draw) => !matches!(&draw.payload, Payload::Surface(_)),
            Self::Canvas { .. } | Self::Mesh(..) | Self::Layer { .. } => true,
            Self::Replay(recording) => recording.preserves_opaque_alpha,
            Self::Transform { commands, .. } => commands.iter().all(Self::preserves_opaque_alpha),
        }
    }
}

impl render::DrawCommand for Command {
    fn draw_command(&self) -> render::Command<'_, Self> {
        match self {
            Self::Draw(draw) => match &draw.payload {
                Payload::Surface(surface) => render::Command::Material {
                    geometry: &draw.geometry,
                    material: surface.material(),
                    values: None,
                },
                Payload::Stroke(stroke, width) => render::Command::Stroke {
                    geometry: &draw.geometry,
                    stroke: render::Stroke {
                        points: &stroke.points,
                        camera: stroke.camera,
                        width: *width,
                    },
                },
                Payload::Discs(discs) => render::Command::Discs {
                    geometry: &draw.geometry,
                    discs,
                },
                Payload::Plain => render::Command::Draw {
                    geometry: &draw.geometry,
                    projection: None,
                    image: None,
                },
                Payload::Face(f) => render::Command::Draw {
                    geometry: &draw.geometry,
                    projection: Some(render::Projection {
                        positions: &f.positions,
                        normals: &f.normals,
                        zoom: f.zoom,
                        weight: [f.weight_z, 1.],
                        clip_depth: f.clip_depth,
                    }),
                    image: None,
                },
                Payload::Image(image) => render::Command::Draw {
                    geometry: &draw.geometry,
                    projection: None,
                    image: Some(image.render_image()),
                },
            },
            Self::Layer {
                depth,
                commands,
                opacity,
                region,
                effect,
                ..
            } => render::Command::Layer {
                depth: *depth,
                commands,
                opacity: *opacity,
                region: *region,
                effect: effect.clone(),
            },
            Self::Mesh(draw, ..) => {
                let (geometry, projection, mesh) = draw.as_ref();
                let material = &mesh.material;
                fn program(p: &math::mesh_shader::Program) -> render::MeshShader<'_> {
                    render::MeshShader {
                        source: &p.source,
                        words: &p.words,
                    }
                }
                render::Command::Mesh {
                    geometry,
                    mesh: render::ProgrammableMesh {
                        vertex: material.vertex.as_deref().map(program),
                        fragment: material.fragment.as_deref().map(program),
                        textures: material
                            .fragment
                            .iter()
                            .flat_map(|s| s.textures.iter())
                            .map(|t| render::MeshTexture {
                                revision: t.revision(),
                                size: [t.width(), t.height()],
                                pixels: t.linear_pixels().map_or(
                                    render::MeshPixels::Srgb8(t.pixels()),
                                    render::MeshPixels::Linear16,
                                ),
                            })
                            .collect(),
                        generator: material
                            .generator
                            .as_deref()
                            .map(|g| render::MeshGenerator {
                                counts: [g.vertex_count, g.triangle_count],
                                vertices: program(&g.vertices),
                                triangles: program(&g.triangles),
                            }),
                        ..mesh.draw(*projection, material.opaque)
                    },
                }
            }
            Self::Replay(recording) => render::Command::Replay(&recording.commands),
            Self::Transform {
                transform,
                clip,
                commands,
            } => render::Command::Transform {
                transform: *transform,
                clip: clip.clone(),
                commands,
            },
            Self::Canvas { list, .. } => render::Command::Canvas(list),
        }
    }

    fn reads_backdrop(&self) -> bool {
        match self {
            Self::Draw(draw) => {
                matches!(&draw.payload, Payload::Surface(s) if s.material().backdrop.is_some())
            }
            Self::Layer { backdrop, .. } => *backdrop,
            Self::Replay(recording) => recording.backdrop,
            Self::Transform { commands, .. } => commands.iter().any(Self::reads_backdrop),
            Self::Mesh(..) => false,
            Self::Canvas { list, .. } => list.reads_backdrop(),
        }
    }
}

fn raster_extent(bounds: Rect) -> [usize; 2] {
    (bounds.max.ceil() - bounds.min.floor())
        .to_array()
        .map(|side| side as usize)
}

fn raster_area(bounds: Rect) -> usize {
    let [w, h] = raster_extent(bounds);
    w.saturating_mul(h)
}

fn mesh_fragment_work(viewport: Rect, instructions: usize) -> usize {
    let group = math::texture::shader::WORKGROUP as usize;
    let [w, h] = raster_extent(viewport);
    w.saturating_mul(h).saturating_add(
        w.div_ceil(2 * group)
            .saturating_mul(h.div_ceil(group))
            .saturating_mul(instructions),
    )
}

fn mesh_compute_work(items: usize, instructions: usize) -> usize {
    let group = math::texture::shader::WORKGROUP.pow(2) as usize;
    items.saturating_add(items.div_ceil(group).saturating_mul(instructions))
}

fn region_rect(region: Region) -> Rect {
    let [x, y] = region.origin.map(|s| s as f32);
    let [w, h] = region.size.map(|s| s as f32);
    rect([x, y, x + w, y + h])
}

impl Command {
    pub(crate) fn visit<'a>(
        commands: &'a [Self],
        recurse_replay: &impl Fn(&Recording) -> bool,
        emit: &mut impl FnMut(&'a Self),
    ) {
        for command in commands {
            emit(command);
            match command {
                Self::Layer { commands, .. } | Self::Transform { commands, .. } => {
                    Self::visit(commands, recurse_replay, emit)
                }
                Self::Replay(rec) if recurse_replay(rec) => {
                    Self::visit(&rec.commands, recurse_replay, emit)
                }
                _ => {}
            }
        }
    }

    fn pixel_bounds(&self) -> Rect {
        match self {
            Self::Mesh(_, bounds, _) => *bounds,
            Self::Draw(draw) if let Some(outline) = &draw.geometry.outline => {
                transformed_rect(draw.geometry.transform, outline.bounds()).inflate(1., 1.)
            }
            Self::Draw(draw) if matches!(draw.payload, Payload::Discs(_)) => {
                transformed_rect(draw.geometry.transform, draw.geometry.bounds).inflate(1., 1.)
            }
            Self::Draw(draw) if matches!(draw.payload, Payload::Stroke(..)) => {
                transformed_rect(draw.geometry.transform, draw.geometry.bounds)
            }
            Self::Draw(draw) => bounds_of(draw.geometry.mesh.vertices.iter().map(|&p| {
                draw.geometry
                    .transform
                    .transform_point2(Point::from_array(p))
            })),
            Self::Layer { region, .. } => region_rect(*region),
            Self::Canvas { list, .. } => region_rect(list.bounds().expect("visible canvas")),
            Self::Replay(rec) => rect_size([rec.width as f32, rec.height as f32]),
            Self::Transform {
                transform,
                commands,
                ..
            } => commands
                .iter()
                .map(|c| transformed_rect(*transform, c.pixel_bounds()))
                .reduce(|a, b| a.union(&b))
                .unwrap_or_default(),
        }
    }

    pub fn bytes_dedup(&self, seen_textures: &mut Vec<usize>) -> usize {
        use std::mem::{size_of, size_of_val};
        let mut charge_texture = |texture: &Arc<math::texture::Texture>| -> usize {
            let ptr = Arc::as_ptr(texture) as usize;
            if seen_textures.contains(&ptr) {
                0
            } else {
                seen_textures.push(ptr);
                texture.retained_bytes()
            }
        };
        size_of::<Self>()
            + match self {
                Self::Draw(draw) => {
                    size_of::<Primitive>()
                        + draw.geometry.retained_bytes()
                        + match &draw.payload {
                            Payload::Plain => 0,
                            Payload::Discs(discs) => size_of_val(discs.as_ref()),
                            Payload::Face(f) => {
                                size_of_val(f.positions.as_slice())
                                    + size_of_val(f.normals.as_slice())
                            }
                            Payload::Stroke(s, _) => {
                                size_of_val(s.as_ref()) + size_of_val(s.points.as_slice())
                            }
                            Payload::Image(Image::Bitmap(b)) => charge_texture(b),
                            Payload::Image(Image::Shader(s)) => s.kernel.bytes(),
                            Payload::Image(_) => 0,
                            Payload::Surface(Surface::Shader { source, .. }) => source.len(),
                            Payload::Surface(Surface::BuiltIn(_)) => 0,
                        }
                        + draw.hit.as_ref().map_or(0, |h| h.bytes())
                }
                Self::Mesh(draw, _, hit) => {
                    let (geometry, _, mesh) = draw.as_ref();
                    hit.bytes()
                        + geometry.retained_bytes()
                        + size_of_val(mesh.vertices.as_slice())
                        + size_of_val(mesh.normals.as_slice())
                        + size_of_val(mesh.indices.as_slice())
                        + [
                            mesh.material.vertex.as_deref(),
                            mesh.material.fragment.as_deref(),
                        ]
                        .into_iter()
                        .flatten()
                        .map(|p| {
                            p.source.len()
                                + p.varying.len()
                                + size_of_val(p.words.as_ref())
                                + p.textures.iter().map(&mut charge_texture).sum::<usize>()
                        })
                        .sum::<usize>()
                        + mesh
                            .material
                            .generator
                            .as_ref()
                            .map_or(0, |g| g.vertices.bytes() + g.triangles.bytes())
                }
                Self::Canvas { list, hit } => list.bytes() + hit.bytes(),
                Self::Layer { commands, .. } | Self::Transform { commands, .. } => {
                    commands.iter().map(|c| c.bytes_dedup(seen_textures)).sum()
                }
                Self::Replay(recording) => recording.bytes(),
            }
    }
}

#[derive(Clone)]
pub(crate) struct Context {
    pub(crate) transform: Affine2,
    depth: Option<[f32; 3]>,
    in_depth_group: bool,
    normal: Option<[f32; 3]>,
    clips: Arc<Vec<Clip>>,
    ancestors: Vec<String>,
    viewport: Rect,
}

impl Context {
    pub(crate) fn new(options: &crate::Options) -> Result<Self, String> {
        let (lw, lh) = (
            to_f64(options.logical_width)? as f32,
            to_f64(options.logical_height)? as f32,
        );
        let transform = Affine2::from_scale(Point::new(
            options.width as f32 / lw,
            options.height as f32 / lh,
        ));
        if !transform.is_finite() || lw <= 0. || lh <= 0. {
            return Err("logical viewport must have positive finite dimensions".into());
        }
        Ok(Self {
            transform,
            depth: None,
            in_depth_group: false,
            normal: None,
            clips: Arc::default(),
            ancestors: Vec::new(),
            viewport: rect_size([options.width as f32, options.height as f32]),
        })
    }

    pub(crate) fn clipped(&self, bounds: Rect) -> Self {
        self.clipped_box(bounds, Corners::SQUARE)
    }

    fn clipped_box(&self, bounds: Rect, corners: Corners) -> Self {
        let mut context = self.clone();
        Arc::make_mut(&mut context.clips).push(Clip {
            exclude: false,
            inverse: self.transform.inverse(),
            bounds,
            corners,
        });
        context
    }

    pub(crate) fn visible(&self, bounds: Rect) -> bool {
        let overlaps = |transform: Affine2, clip: Rect| {
            let b = transformed_rect(transform, bounds);
            b.max.x >= clip.min.x
                && b.max.y >= clip.min.y
                && b.min.x <= clip.max.x
                && b.min.y <= clip.max.y
        };
        overlaps(self.transform, self.viewport)
            && self
                .clips
                .iter()
                .all(|c| overlaps(c.inverse * self.transform, c.bounds))
    }

    fn scale(&self) -> f32 {
        self.transform
            .matrix2
            .x_axis
            .length()
            .max(self.transform.matrix2.y_axis.length())
    }

    fn tolerance(&self) -> f32 {
        (0.25 / self.scale()).clamp(0.001, 0.25)
    }

    fn hit(&self, element: &Element, bounds: Rect) -> Arc<crate::Hit> {
        let kind = match element.geometry.as_ref() {
            Geometry::Circle { .. } => "Circle",
            Geometry::Path { .. } => "Path",
            Geometry::Line { .. } => "Line",
            Geometry::Polyline { .. } => "Polyline",
            Geometry::Polygon { .. } => "Polygon",
            Geometry::Text { .. } => "Text",
            Geometry::Outline { .. } => "Outline",
            Geometry::Box { .. } => "Box",
            Geometry::Code { .. } => "Code",
            Geometry::Media { asset, .. } => match (asset.kind, asset.source()) {
                (_, media::Source::Icon(_)) => "Icon",
                (media::Kind::Bitmap, _) => "Image",
                (media::Kind::Svg, _) => "SVG",
                (media::Kind::Video, _) => "Video",
                (media::Kind::Asciinema, _) => "Asciinema",
            },
        };
        let text = match element.geometry.as_ref() {
            Geometry::Text { text, .. } if !text.is_empty() => Some(Arc::clone(text)),
            _ => None,
        };
        Arc::new(crate::Hit {
            id: element.id.clone(),
            kind,
            text,
            opacity: to_f64(element.opacity).expect("validated element opacity") as f32,
            ancestors: self.ancestors.clone(),
            quad: corners(bounds).map(|p| {
                self.transform
                    .transform_point2(Point::from_array(p))
                    .to_array()
            }),
        })
    }
}

enum BoxKind<'a> {
    Fill(&'a Paint),
    Surface(Surface),
}

enum PathKind<'a> {
    Fill(&'a Paint),
    Stroke(&'a Paint, StrokeOptions),
    Surface(Surface),
}

#[derive(Clone, Copy)]
enum PathSource<'a> {
    Prepared(&'a geometry::PreparedPath),
    Transient(&'a Path),
}

pub(crate) struct MarkerMesh {
    quad: [u32; 4],
    mesh: Arc<Mesh>,
}

pub(crate) struct Drawing<'a> {
    pub renderer: &'a mut Renderer,
    pub work: usize,
    pub commands: Vec<Command>,
    pub video: Option<crate::video::SampleTime>,
}

impl<'a> Drawing<'a> {
    pub(crate) fn new(renderer: &'a mut Renderer, max_work: usize) -> Self {
        Self {
            renderer,
            work: max_work,
            commands: Vec::new(),
            video: None,
        }
    }

    pub(crate) fn charge(&mut self, work: usize) -> Result<(), String> {
        self.work = self
            .work
            .checked_sub(work)
            .ok_or("render work budget exceeded")?;
        Ok(())
    }

    fn primitive(
        &self,
        context: &Context,
        bounds: Rect,
        brush: Brush,
        opacity: f32,
        hit: Option<Arc<crate::Hit>>,
    ) -> Primitive {
        Primitive {
            geometry: render::Geometry {
                mesh: Arc::default(),
                outline: None,
                depth: context.depth,
                normal: context.normal,
                transform: context.transform,
                clips: context.clips.clone(),
                brush,
                opacity,
                bounds,
            },
            payload: Payload::Plain,
            stroke_hit: false,
            hit,
        }
    }

    fn emit_fill(
        &mut self,
        context: &Context,
        element: &Element,
        bounds: Rect,
        opacity: f32,
        build: impl FnOnce(&mut Self, &mut Primitive) -> Result<bool, String>,
    ) -> Result<(), String> {
        let brush = brush_for_paint(&element.fill, bounds)?;
        if brush_transparent(&brush) {
            return Ok(());
        }
        let mut draw = self.primitive(
            context,
            bounds,
            brush,
            opacity,
            Some(context.hit(element, bounds)),
        );
        if build(self, &mut draw)? {
            self.commands.push(Command::Draw(Box::new(draw)));
        }
        Ok(())
    }

    fn quad_mesh(&mut self, quad: Rect) -> Arc<Mesh> {
        let key = [
            quad.min.x.to_bits(),
            quad.min.y.to_bits(),
            quad.max.x.to_bits(),
            quad.max.y.to_bits(),
        ];
        if let Some(cached) = &self.renderer.marker_mesh
            && cached.quad == key
        {
            return Arc::clone(&cached.mesh);
        }
        let mesh = Arc::new(Mesh {
            vertices: corners(quad).to_vec(),
            indices: vec![0, 1, 2, 2, 3, 0],
        });
        self.renderer.marker_mesh = Some(MarkerMesh {
            quad: key,
            mesh: Arc::clone(&mesh),
        });
        mesh
    }

    fn finish_draw(&mut self, context: &Context, draw: Primitive) -> Result<(), String> {
        let work = match &draw.payload {
            Payload::Surface(s) => Some((s.work(), s.material().backdrop.is_some())),
            _ => None,
        };
        let command = Command::Draw(Box::new(draw));
        if let Some((work, backdrop)) = work
            && let Some(bounds) = command.pixel_bounds().intersection(&context.viewport)
        {
            let resolve = if backdrop {
                raster_area(context.viewport)
            } else {
                0
            };
            self.charge(
                raster_area(bounds)
                    .saturating_mul(work)
                    .saturating_add(resolve),
            )?;
        }
        self.commands.push(command);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_box(
        &mut self,
        context: &Context,
        bounds: Rect,
        corners: Corners,
        opacity: f32,
        hit: Option<Arc<crate::Hit>>,
        kind: BoxKind<'_>,
        aa: bool,
    ) -> Result<(), String> {
        if bounds.is_empty() {
            return Ok(());
        }
        let (brush, payload) = match kind {
            BoxKind::Fill(paint) => (brush_for_paint(paint, bounds)?, Payload::Plain),
            BoxKind::Surface(surface) => {
                (Brush::solid(panko::Color::BLACK), Payload::Surface(surface))
            }
        };
        if opacity <= 0. || brush_transparent(&brush) {
            return Ok(());
        }
        let mut draw = self.primitive(context, bounds, brush, opacity, hit);
        draw.payload = payload;
        let radius = corners.fitted_radius(bounds);
        let quad = if aa || radius > 0. {
            let inverse = context.transform.inverse();
            let local_pixel = inverse.matrix2.x_axis.abs() + inverse.matrix2.y_axis.abs();
            let clip_corners = if radius > 0. {
                corners.with_radius(radius)
            } else {
                Corners::Round(f32::EPSILON)
            };
            Arc::make_mut(&mut draw.geometry.clips).push(Clip {
                exclude: false,
                inverse,
                bounds,
                corners: clip_corners,
            });
            bounds.inflate(local_pixel.x, local_pixel.y)
        } else {
            bounds
        };
        self.charge(6)?;
        draw.geometry.mesh = self.quad_mesh(quad);
        self.finish_draw(context, draw)
    }

    #[allow(clippy::too_many_arguments)]
    fn try_paint_box_border(
        &mut self,
        context: &Context,
        bounds: Rect,
        corners: Corners,
        width: f32,
        style: StrokeStyle,
        paint: &Paint,
        opacity: f32,
        hit: Option<Arc<crate::Hit>>,
    ) -> Result<bool, String> {
        if !width.is_finite() || width <= 0. {
            return Ok(true);
        }
        let radius = corners.fitted_radius(bounds);
        let half = width * 0.5;
        let outer_corners = match (corners, radius > 0., style.join) {
            (Corners::Round(_), true, _) => Corners::Round(radius + half),
            (_, false, LineJoin::Round) => Corners::Round(half),
            (_, false, LineJoin::Miter) => Corners::Round(f32::EPSILON),
            _ => return Ok(false),
        };
        let brush = brush_for_paint(paint, bounds)?;
        if opacity <= 0. || brush_transparent(&brush) {
            return Ok(true);
        }
        let outer = bounds.inflate(half, half);
        if outer.is_empty() {
            return Ok(true);
        }
        let inner = bounds.inflate(-half, -half);
        let inverse = context.transform.inverse();
        let local_pixel = inverse.matrix2.x_axis.abs() + inverse.matrix2.y_axis.abs();
        let mut draw = self.primitive(context, bounds, brush, opacity, hit);
        draw.stroke_hit = true;
        let clips = Arc::make_mut(&mut draw.geometry.clips);
        clips.push(Clip {
            exclude: false,
            inverse,
            bounds: outer,
            corners: outer_corners,
        });
        if !inner.is_empty() {
            clips.push(Clip {
                exclude: true,
                inverse,
                bounds: inner,
                corners: Corners::Round((radius - half).max(f32::EPSILON)),
            });
        }
        self.charge(6)?;
        draw.geometry.mesh = self.quad_mesh(outer.inflate(local_pixel.x, local_pixel.y));
        self.finish_draw(context, draw)?;
        Ok(true)
    }

    fn paint_path(
        &mut self,
        context: &Context,
        bounds: Rect,
        source: PathSource<'_>,
        opacity: f32,
        hit: Option<Arc<crate::Hit>>,
        kind: PathKind<'_>,
    ) -> Result<(), String> {
        let (brush, stroke, payload) = match kind {
            PathKind::Fill(paint) => (brush_for_paint(paint, bounds)?, None, Payload::Plain),
            PathKind::Stroke(paint, opts) => {
                (brush_for_paint(paint, bounds)?, Some(opts), Payload::Plain)
            }
            PathKind::Surface(surface) => (
                Brush::solid(panko::Color::BLACK),
                None,
                Payload::Surface(surface),
            ),
        };
        let mut draw = self.primitive(context, bounds, brush, opacity, hit);
        draw.payload = payload;
        if draw.geometry.opacity <= 0. || brush_transparent(&draw.geometry.brush) {
            return Ok(());
        }
        let scale = context.scale();
        if scale <= 0. {
            return Ok(());
        }
        draw.stroke_hit = stroke.is_some();
        let fill = match (source, stroke) {
            (PathSource::Prepared(prepared), None) => prepared.prepared_fill(scale)?,
            (PathSource::Prepared(prepared), Some(opts)) => {
                prepared.prepared_stroke(opts, scale)?
            }
            (PathSource::Transient(path), None) => {
                ika::gpu::canvas::PreparedFill::new(path, FillRule::NonZero, scale)?
            }
            (PathSource::Transient(path), Some(opts)) => {
                ika::gpu::canvas::PreparedFill::stroke(path, opts, scale)?
            }
        };
        if fill.work() == 0 {
            return Ok(());
        }
        self.charge(fill.work())?;
        draw.geometry.outline = Some(Box::new(fill));
        self.finish_draw(context, draw)
    }

    pub(crate) fn background(
        &mut self,
        context: &Context,
        bounds: Rect,
        color: &Color,
    ) -> Result<(), String> {
        let paint = Paint::Solid(color.clone());
        self.paint_box(
            context,
            bounds,
            Corners::SQUARE,
            1.,
            None,
            BoxKind::Fill(&paint),
            false,
        )
    }

    pub(crate) fn layer(
        &mut self,
        context: &Context,
        opacity: f32,
        draw: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.group(context, opacity, false, draw)
    }

    fn group(
        &mut self,
        context: &Context,
        opacity: f32,
        depth: bool,
        draw: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if opacity == 1. && !depth {
            return draw(self);
        }
        let start = self.commands.len();
        draw(self)?;
        self.finish_group(context, start, opacity, depth, None)
    }

    fn finish_group(
        &mut self,
        context: &Context,
        start: usize,
        opacity: f32,
        depth: bool,
        filter: Option<ika::compositing::PixelEffect>,
    ) -> Result<(), String> {
        let Some(bounds) = self.commands[start..]
            .iter()
            .map(Command::pixel_bounds)
            .reduce(|a, b| a.union(&b))
        else {
            return Ok(());
        };
        let Some(bounds) = bounds.intersection(&context.viewport) else {
            self.commands.truncate(start);
            return Ok(());
        };
        let origin = bounds.min.to_array().map(|v| v.floor() as u32);
        let end = bounds.max.to_array().map(|v| v.ceil() as u32);
        let size = std::array::from_fn(|axis| end[axis] - origin[axis]);
        let backdrop = self.commands[start..]
            .iter()
            .any(render::DrawCommand::reads_backdrop);
        let work = if backdrop {
            raster_area(context.viewport).saturating_mul(2)
        } else {
            raster_area(bounds).saturating_mul(if depth { 3 } else { 1 })
        };
        self.charge(work.saturating_mul(if filter.is_some() { 2 } else { 1 }))?;
        let commands = self.commands.split_off(start);
        self.commands.push(Command::Layer {
            depth,
            commands,
            opacity,
            region: Region { origin, size },
            backdrop,
            effect: filter.map_or(render::LayerEffect::Normal, render::LayerEffect::Pixel),
        });
        Ok(())
    }

    fn programmable_meshes(
        &mut self,
        context: &Context,
        element: &Element,
        scene: &math::projection::Scene,
    ) -> Result<(), String> {
        let Some(viewport) = context
            .clips
            .iter()
            .try_fold(context.viewport, |bounds, clip| {
                bounds.intersection(&transformed_rect(clip.inverse.inverse(), clip.bounds))
            })
        else {
            return Ok(());
        };
        let [x, y, width, height] = ebi_core::scrolling::viewport(element)?;
        let mut context = context.clone();
        context.ancestors.pop();
        let hit = context.hit(element, rect([x, y, width, height].map(|v| v as f32)));
        context.transform *=
            Affine2::from_translation(Point::new(width as f32 * 0.5, height as f32 * 0.5));
        let Some(scene) = scene.shader_meshes()? else {
            return Ok(());
        };
        for mesh in scene.meshes {
            let material = &mesh.material;
            let vertex_work = material.vertex.as_ref().map_or(1, |s| s.work(0));
            let varying_text = material.vertex.as_ref().map_or(0, |s| s.text[1]);
            let fragment_work = material
                .fragment
                .as_ref()
                .map_or(1, |s| s.work(varying_text));
            let vertices = material
                .generator
                .as_ref()
                .map_or(mesh.vertices.len(), |g| g.vertex_count as usize);
            let generation = material.generator.as_ref().map_or(0, |g| {
                mesh_compute_work(g.vertex_count as usize, g.vertices.work(0)).saturating_add(
                    mesh_compute_work(g.triangle_count as usize, g.triangles.work(0)),
                )
            });
            let work = mesh_compute_work(vertices, vertex_work)
                .saturating_add(mesh_fragment_work(viewport, fragment_work))
                .saturating_add(generation);
            let remaining = self.work;
            self.charge(work).map_err(|error| {
                format!("{error} (mesh needs {work} units with {remaining} remaining)")
            })?;
            if material.fragment.is_none() && !matches!(material.fill, Paint::Solid(_)) {
                return Err(
                    "a programmable mesh requires a solid fill or a fragment function".into(),
                );
            }
            let bounds = rect_size([1., 1.]);
            let brush = brush_for_paint(&material.fill, bounds)?;
            let mut geometry = self.primitive(&context, bounds, brush, 1., None).geometry;
            geometry.normal = material.lit.then_some([0.; 3]);
            self.commands.push(Command::Mesh(
                Box::new((geometry, scene.projection, mesh)),
                viewport,
                hit.clone(),
            ));
        }
        Ok(())
    }

    fn spatial_fast_path(
        &mut self,
        context: &Context,
        element: &Element,
        reveal: Reveal,
        opacity: f32,
    ) -> Result<bool, String> {
        let point_bounds = |points: &[ebi_core::Vec2]| {
            bounds_of(
                points
                    .iter()
                    .map(|p| Point::new(p.values[0] as f32, p.values[1] as f32)),
            )
        };
        if let Some(depths) = &element.layout.spatial_path
            && let Geometry::Polyline { points, width } = element.geometry.as_ref()
        {
            let width = to_f64(*width)? as f32;
            let bounds = point_bounds(points).inflate(width / 2., width / 2.);
            if context.visible(bounds) {
                self.emit_fill(context, element, bounds, opacity, |drawing, draw| {
                    if let Some(stroke) = &element.layout.spatial_stroke
                        && reveal.progress == 1.into()
                        && width.is_finite()
                        && width > 0.
                        && draw.geometry.supports_retained_stroke()
                    {
                        drawing.charge(
                            stroke
                                .points
                                .len()
                                .saturating_mul(render::Stroke::VERTICES_PER_POINT as usize),
                        )?;
                        draw.payload = Payload::Stroke(stroke.clone(), width);
                        return Ok(true);
                    }
                    let pts: Vec<_> = points
                        .iter()
                        .zip(depths.iter())
                        .map(|(p, &z)| [p.values[0] as f32, p.values[1] as f32, z])
                        .collect();
                    let mesh = ika::draw::depth_stroke(
                        &pts,
                        width,
                        to_f64(reveal.progress)? as f32,
                        context.tolerance(),
                        &mut drawing.work,
                    )?;
                    if mesh.indices.is_empty() {
                        return Ok(false);
                    }
                    draw.geometry.mesh = Arc::new(Mesh {
                        vertices: mesh.vertices.iter().map(|&[x, y, _]| [x, y]).collect(),
                        indices: mesh.indices,
                    });
                    draw.stroke_hit = true;
                    draw.payload = Payload::Face(Arc::new(math::spatial::Face {
                        positions: mesh
                            .vertices
                            .into_iter()
                            .map(|[x, y, z]| [x, -y, z])
                            .collect(),
                        normals: Vec::new(),
                        zoom: 1.,
                        weight_z: 0.,
                        clip_depth: [1., 0.],
                    }));
                    Ok(true)
                })?;
            }
            return Ok(true);
        }
        if reveal.progress == 1.into()
            && element.stroke.is_none()
            && let Some(face) = &element.layout.spatial_face
            && let Geometry::Polygon { points } = element.geometry.as_ref()
        {
            let bounds = point_bounds(points);
            if context.visible(bounds) {
                self.emit_fill(context, element, bounds, opacity, |drawing, draw| {
                    draw.geometry.mesh = Arc::new(Mesh {
                        vertices: points.iter().map(|p| p.values.map(|v| v as f32)).collect(),
                        indices: (1..points.len() as u32 - 1)
                            .flat_map(|i| [0, i, i + 1])
                            .collect(),
                    });
                    drawing.charge(draw.geometry.mesh.indices.len())?;
                    draw.payload = Payload::Face(face.clone());
                    Ok(true)
                })?;
            }
            return Ok(true);
        }
        if context.depth.is_some()
            && element.layout.projected_anchor
            && element.layout.material.is_none()
            && element.stroke.is_none()
            && element.layout.stroke_style.is_default()
            && reveal.progress == 1.into()
            && let Geometry::Polyline { points, width } = element.geometry.as_ref()
            && let [a, b] = points.as_slice()
        {
            let [a, b] = [a, b].map(|p| Point::from_array(p.values.map(|v| v as f32)));
            let bounds = bounds_of([a, b]);
            let width = to_f64(*width)? as f32;
            let delta = b - a;
            let length = delta.length();
            if length > 0. && width > 0. && length.is_finite() && width.is_finite() {
                if opacity > 0. && context.visible(bounds.inflate(width * 0.5, width * 0.5)) {
                    let u = delta / length;
                    let v = u.perp();
                    let seg_xform = Affine2::from_cols_array(&[u.x, u.y, v.x, v.y, a.x, a.y]);
                    let clip_inverse = (context.transform * seg_xform).inverse();
                    if clip_inverse.is_finite() {
                        let half = width * 0.5;
                        let seg_rect = rect([0., -half, length, half]);
                        let local_pixel =
                            clip_inverse.matrix2.x_axis.abs() + clip_inverse.matrix2.y_axis.abs();
                        let vertices = corners(seg_rect.inflate(local_pixel.x, local_pixel.y))
                            .map(|p| seg_xform.transform_point2(Point::from_array(p)).to_array());
                        self.emit_fill(context, element, bounds, opacity, |drawing, draw| {
                            drawing.charge(6)?;
                            Arc::make_mut(&mut draw.geometry.clips).push(Clip {
                                exclude: false,
                                inverse: clip_inverse,
                                bounds: seg_rect,
                                corners: Corners::Round(f32::EPSILON),
                            });
                            draw.geometry.mesh = Arc::new(Mesh {
                                vertices: vertices.to_vec(),
                                indices: vec![0, 1, 2, 2, 3, 0],
                            });
                            draw.stroke_hit = true;
                            Ok(true)
                        })?;
                    }
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn shape(
        &mut self,
        context: &Context,
        element: &Element,
        reveal: Reveal,
        opacity: f32,
    ) -> Result<(), String> {
        if self.spatial_fast_path(context, element, reveal, opacity)? {
            return Ok(());
        }
        let prepared = geometry::prepared_path(element, self.renderer)?;
        let bounds = prepared.bounds;
        let hit = context.hit(element, bounds);
        let progress = to_f64(reveal.progress)? as f32;
        let sdf_box = if progress >= 1. {
            match element.geometry.as_ref() {
                Geometry::Box { .. } => Some((
                    rect(ebi_core::scrolling::viewport(element)?.map(|v| v as f32)),
                    geometry::box_corners(element)?,
                )),
                Geometry::Circle { radius } => {
                    let r = to_f64(*radius)? as f32;
                    if r <= 0. {
                        return Ok(());
                    }
                    Some((rect([-r, -r, r, r]), Corners::Round(r)))
                }
                _ => None,
            }
        } else {
            None
        };
        let start = match element.reveal.span {
            Some(span) => (progress - geometry::f32_frac(span)?).max(0.),
            None => 0.,
        };
        if start >= progress {
            return Ok(());
        }
        let contours = (progress < 1. || start > 0.)
            .then(|| geometry::Contours::new(&prepared.path, context.tolerance(), &mut self.work))
            .transpose()?;
        let partial = contours.as_ref().and_then(|c| c.partial(start, progress));
        let source = partial
            .as_ref()
            .map_or(PathSource::Prepared(&prepared), PathSource::Transient);
        let (background, foreground) = match element.layout.material.as_deref() {
            Some(material) => match Surface::new(material, element, context.transform)? {
                Some(surface) if surface.material().backdrop.is_some() => (Some(surface), None),
                surface => (None, surface),
            },
            None => (None, None),
        };
        let paint = |drawing: &mut Self, kind| {
            drawing.paint_path(context, bounds, source, opacity, Some(hit.clone()), kind)
        };
        let paint_surface = |drawing: &mut Self, surface| {
            if let Some((box_bounds, box_corners)) = sdf_box {
                drawing.paint_box(
                    context,
                    box_bounds,
                    box_corners,
                    opacity,
                    Some(hit.clone()),
                    BoxKind::Surface(surface),
                    true,
                )
            } else {
                paint(drawing, PathKind::Surface(surface))
            }
        };
        if let Some(surface) = background {
            paint_surface(self, surface)?;
        }
        match element.geometry.stroke_width() {
            Some(width) => {
                let stroke = stroke_opts(geometry::f32_frac(width)?, element.layout.stroke_style);
                paint(self, PathKind::Stroke(&element.fill, stroke))?;
            }
            None if progress >= 1. => {
                if let Some((box_bounds, box_corners)) = sdf_box {
                    self.paint_box(
                        context,
                        box_bounds,
                        box_corners,
                        opacity,
                        Some(hit.clone()),
                        BoxKind::Fill(&element.fill),
                        true,
                    )?;
                } else {
                    paint(self, PathKind::Fill(&element.fill))?;
                }
            }
            _ => {
                let clipped = context.clipped(bounds);
                let mut fill = element.fill.clone();
                let layer_opacity = if let Paint::Solid(color) = &mut fill {
                    let alpha = geometry::f32_frac(color.0.a)?;
                    color.0.a = 1.into();
                    alpha * opacity
                } else {
                    opacity
                };
                if layer_opacity > 0. {
                    let draw = |drawing: &mut Self, alpha| {
                        let (fill_source, fill_alpha, trace_path, trace_alpha) = match reveal.kind {
                            RevealKind::Create => (source, 1., None, 1.),
                            RevealKind::Write => {
                                let fill_alpha = (progress * 2. - 1.).clamp(0., 1.);
                                (
                                    PathSource::Prepared(&prepared),
                                    fill_alpha,
                                    contours.as_ref().and_then(|c| c.partial(0., progress * 2.)),
                                    1. - fill_alpha,
                                )
                            }
                        };
                        let trace_source = trace_path
                            .as_ref()
                            .map_or(fill_source, PathSource::Transient);
                        for (src, a, kind) in [
                            (fill_source, alpha * fill_alpha, PathKind::Fill(&fill)),
                            (
                                trace_source,
                                alpha * trace_alpha,
                                PathKind::Stroke(&fill, draw::stroke_options(1.)),
                            ),
                        ] {
                            drawing.paint_path(
                                &clipped,
                                bounds,
                                src,
                                a,
                                Some(hit.clone()),
                                kind,
                            )?;
                        }
                        Ok(())
                    };
                    if context.depth.is_some() {
                        draw(self, layer_opacity)?;
                    } else {
                        self.layer(&clipped, layer_opacity, |drawing| draw(drawing, 1.))?;
                    }
                }
            }
        }
        let ripple = element
            .layout
            .ripple
            .as_deref()
            .and_then(|r| Surface::ripple(r).transpose())
            .transpose()?;
        for surface in [foreground, ripple].into_iter().flatten() {
            paint_surface(self, surface)?;
        }
        if let Some(stroke) = &element.stroke {
            let width = geometry::f32_frac(stroke.width)?;
            let drawn = if let Some((box_bounds, box_corners)) = sdf_box {
                self.try_paint_box_border(
                    context,
                    box_bounds,
                    box_corners,
                    width,
                    element.layout.stroke_style,
                    &stroke.paint,
                    opacity,
                    Some(hit.clone()),
                )?
            } else {
                false
            };
            if !drawn {
                let opts = stroke_opts(width, element.layout.stroke_style);
                paint(self, PathKind::Stroke(&stroke.paint, opts))?;
            }
        }
        Ok(())
    }

    fn scrollbars(
        &mut self,
        context: &Context,
        element: &Element,
        viewport: [f64; 4],
    ) -> Result<(), String> {
        let scroll = element.layout.scroll.map_or([0.; 2], |o| o.values);
        let overflow = [element.layout.overflow_x, element.layout.overflow_y];
        let hit = context.hit(element, rect(viewport.map(|v| v as f32)));
        let bars = math::scroll::bars(viewport, element.layout.scroll_range, scroll, overflow);
        if bars.is_empty() {
            return Ok(());
        }
        let outline = Paint::from(Color::parse("black")?);
        let thumb = Paint::from(Color::parse("light1")?);
        let thumb_corners = Corners::Round(math::scroll::THICKNESS as f32 / 2.);
        for bar in bars {
            let bounds = rect(bar.thumb.map(|v| v as f32));
            self.try_paint_box_border(
                context,
                bounds,
                thumb_corners,
                math::scroll::OUTLINE as f32,
                StrokeStyle::default(),
                &outline,
                math::scroll::OUTLINE_ALPHA,
                Some(hit.clone()),
            )?;
            self.paint_box(
                context,
                bounds,
                thumb_corners,
                math::scroll::THUMB_ALPHA,
                Some(hit.clone()),
                BoxKind::Fill(&thumb),
                true,
            )?;
        }
        Ok(())
    }

    fn media(
        &mut self,
        context: &Context,
        element: &Element,
        reveal: Reveal,
        opacity: f32,
    ) -> Result<(), String> {
        let Geometry::Media {
            asset,
            width,
            height,
            fit,
            part,
        } = element.geometry.as_ref()
        else {
            unreachable!("image geometry")
        };
        let (hw, hh) = (to_f64(*width)? as f32 / 2., to_f64(*height)? as f32 / 2.);
        let bounds = rect([-hw, -hh, hw, hh]);
        if hw <= 0. || hh <= 0. || !context.visible(bounds) {
            return Ok(());
        }
        let mut visible = bounds;
        visible.max.x = visible.min.x + bounds.width() * to_f64(reveal.progress)? as f32;
        let context = if visible != bounds {
            context.clipped(visible)
        } else {
            context.clone()
        };
        let hit = context.hit(element, bounds);
        let radius = to_f64(element.resolved_corner_radius()?)? as f32;
        let kernel = match asset.source() {
            media::Source::Kernel(kernel) => Some(kernel),
            _ => None,
        };
        let image = if let Some(kernel) = kernel {
            let m = context.transform.matrix2;
            let size = [
                bounds.width() * m.x_axis.length(),
                bounds.height() * m.y_axis.length(),
            ]
            .map(|len| len.round().max(1.) as u32);
            let image = kernel.image(size)?;
            self.charge(image.work())?;
            MediaImage::Raster(Image::Shader(Arc::new(image)))
        } else if let media::Source::Asciinema(ac) = asset.source() {
            let elapsed = self
                .video
                .map_or(Fraction::from(0), |sample| sample.elapsed);
            let time = math::media::asciinema_time(elapsed, ac)?;
            let time_seconds = to_f64(time)?.max(0.0);
            let recording = cached_asciinema(&ac.content_fingerprint(), &ac.bytes)?;
            MediaImage::Asciinema(AsciinemaFrame {
                recording,
                time_seconds,
                style: ac.style.clone(),
            })
        } else if let media::Source::Video(video) = asset.source() {
            let time = self.video.ok_or("Video requires an Ebi timeline")?;
            let Some(image) = self.renderer.video.sample(
                &element.id,
                video,
                time,
                #[cfg(target_arch = "wasm32")]
                context.in_depth_group,
            )?
            else {
                return Ok(());
            };
            MediaImage::Raster(image)
        } else {
            match ebi_data::media::prepare(asset, ebi_data::Limits::default())?.as_ref() {
                Prepared::Bitmap(image) => MediaImage::Raster(Image::Bitmap(image.clone())),
                Prepared::Shader(image) => MediaImage::Raster(Image::Shader(image.clone())),
                Prepared::Svg(tree) => MediaImage::Svg(tree.clone()),
            }
        };
        let fitted = if *fit != media::Fit::Fill && kernel.is_none() {
            let source = match &image {
                MediaImage::Svg(tree) => tree.size(),
                MediaImage::Asciinema(ac) => ika::asciinema::natural_size(&ac.recording, &ac.style),
                _ => [asset.width as f32, asset.height as f32],
            };
            let [w, h] = math::media::fit_size(*fit, source, [bounds.width(), bounds.height()]);
            rect([-w / 2., -h / 2., w / 2., h / 2.])
        } else {
            bounds
        };
        let content = if radius > 0.
            || fitted != bounds
            || matches!(&image, MediaImage::Svg(_) | MediaImage::Asciinema(_))
        {
            context.clipped_box(bounds, Corners::Round(radius))
        } else {
            context.clone()
        };
        let draw = |drawing: &mut Self, opacity, hit| match &image {
            MediaImage::Raster(image) => {
                drawing.image(&content, image.clone(), fitted, visible, opacity, hit)
            }
            MediaImage::Svg(svg) => drawing.svg(
                &content,
                svg,
                fitted,
                opacity,
                hit,
                if matches!(asset.source(), media::Source::Icon(_)) {
                    SvgStyle::Tint(&element.fill)
                } else {
                    SvgStyle::Original(part.as_deref())
                },
            ),
            MediaImage::Asciinema(ac) => drawing.asciinema(&content, ac, fitted, opacity, hit),
        };
        let Some(stroke) = &element.stroke else {
            return draw(self, opacity, hit);
        };
        self.layer(&context, opacity, |drawing| {
            draw(drawing, 1., hit.clone())?;
            drawing.try_paint_box_border(
                &context,
                bounds,
                Corners::Round(radius),
                to_f64(stroke.width)? as f32,
                StrokeStyle::default(),
                &stroke.paint,
                1.,
                Some(hit),
            )?;
            Ok(())
        })
    }

    fn svg(
        &mut self,
        context: &Context,
        svg: &ika::svg::Svg,
        bounds: Rect,
        mut opacity: f32,
        hit: Arc<crate::Hit>,
        style: SvgStyle<'_>,
    ) -> Result<(), String> {
        let mut selection = ika::svg::Selection::default();
        let brush = match style {
            SvgStyle::Tint(Paint::Solid(color)) => {
                let [r, g, b, a] = color.srgba()?;
                opacity *= a;
                Some(Brush::solid(panko::Color::from_rgb(r, g, b)))
            }
            SvgStyle::Tint(fill) => Some(brush_for_paint(fill, rect_size(svg.size()))?),
            SvgStyle::Original(part) => {
                if let Some(part) = part {
                    selection = ika::svg::Selection {
                        path: &part.path,
                        exclude: part.exclude,
                    };
                }
                None
            }
        };
        if opacity <= 0. {
            return Ok(());
        }
        self.draw_canvas(context, hit, |canvas| {
            svg.draw_selected(canvas, bounds, opacity, brush.as_ref(), selection)
        })
    }

    fn asciinema(
        &mut self,
        context: &Context,
        ac: &AsciinemaFrame,
        bounds: Rect,
        opacity: f32,
        hit: Arc<crate::Hit>,
    ) -> Result<(), String> {
        if opacity <= 0. {
            return Ok(());
        }
        self.draw_canvas(context, hit, |canvas| {
            ika::asciinema::draw(
                canvas,
                &ac.recording,
                ac.time_seconds,
                &ac.style,
                bounds,
                opacity,
            )
        })
    }

    fn draw_canvas(
        &mut self,
        context: &Context,
        hit: Arc<crate::Hit>,
        paint: impl FnOnce(&Canvas) -> Result<(), String>,
    ) -> Result<(), String> {
        let size = [
            context.viewport.max.x.ceil() as u32,
            context.viewport.max.y.ceil() as u32,
        ];
        let canvas = Canvas::for_scene(size, context.transform, context.clips.clone(), self.work);
        canvas.set_depth_plane(context.depth, context.normal);
        paint(&canvas)?;
        let (list, remaining) = canvas.into_display_list()?;
        self.work = remaining;
        if list.bounds().is_some() {
            self.commands.push(Command::Canvas {
                list: Box::new(list),
                hit,
            });
        }
        Ok(())
    }

    fn image(
        &mut self,
        context: &Context,
        image: Image,
        bounds: Rect,
        visible: Rect,
        opacity: f32,
        hit: Arc<crate::Hit>,
    ) -> Result<(), String> {
        let rotation = match &image {
            #[cfg(not(target_arch = "wasm32"))]
            Image::NativeVideo(frame) => frame.rotation,
            #[cfg(target_arch = "wasm32")]
            Image::WebVideo { frame, .. } => frame.rotation(),
            _ => 0,
        };
        let (bounds, visible, transform) = if rotation.rem_euclid(360) == 0 {
            (bounds, visible, context.transform)
        } else {
            let center = Point::new(bounds.min.x + bounds.max.x, bounds.min.y + bounds.max.y) * 0.5;
            let (orientation, size) =
                math::media::orient_video(rotation, Point::new(bounds.width(), bounds.height()))?;
            let half = size * 0.5;
            let placement = Affine2::from_translation(center) * orientation;
            (
                rect([-half.x, -half.y, half.x, half.y]),
                transformed_rect(placement.inverse(), visible),
                context.transform * placement,
            )
        };
        let quad = if visible.contains_box(&bounds) {
            bounds
        } else {
            let inv = transform.inverse().matrix2;
            let pad = (inv.x_axis.abs() + inv.y_axis.abs()) * 0.5;
            let Some(quad) = bounds.intersection(&visible.inflate(pad.x, pad.y)) else {
                return Ok(());
            };
            quad
        };
        self.charge(6)?;
        let mut draw = self.primitive(
            context,
            bounds,
            Brush::solid(panko::Color::WHITE),
            opacity,
            Some(hit),
        );
        draw.geometry.mesh = self.quad_mesh(quad);
        draw.geometry.depth = None;
        draw.geometry.normal = None;
        draw.geometry.transform = transform;
        draw.payload = Payload::Image(image);
        self.commands.push(Command::Draw(Box::new(draw)));
        Ok(())
    }

    pub(crate) fn element(
        &mut self,
        context: &Context,
        element: &Element,
        inherited: Reveal,
    ) -> Result<(), String> {
        let effects = element
            .layout
            .effects
            .as_deref()
            .map_or(&[][..], Vec::as_slice);
        if context.in_depth_group && !effects.is_empty() {
            return Err(
                "Apply pixel effects to the whole 3D scene to preserve depth ordering".into(),
            );
        }
        let start = self.commands.len();
        self.element_body(context, element, inherited)?;
        for &effect in effects {
            self.finish_group(context, start, 1.0, false, Some(effect))?;
        }
        Ok(())
    }

    fn discs(
        &mut self,
        context: &Context,
        root: &Element,
        plane: &math::projection::Plane,
        batch: &math::projection::DiscBatch,
        reveal: Reveal,
    ) -> Result<(), String> {
        let Some(bounds) = batch.bounds.map(rect) else {
            return Ok(());
        };
        // Projected children use the center of their resolved Box as origin.
        let [_, _, w, h] = ebi_core::scrolling::viewport(root)?;
        let mut local = context.clone();
        local.transform *=
            Affine2::from_translation(Point::new((w * 0.5) as f32, (h * 0.5) as f32));
        if !local.visible(bounds) {
            return Ok(());
        }
        if reveal.progress < 1.into() {
            // Partial create/write needs the actual vector outline. Materialize
            // only the circle being drawn, not an entire retained element tree.
            for disc in batch.points.iter() {
                let marker = plane.marker(root, disc.index, disc.center.map(f64::from));
                self.element(&local, &marker, reveal)?;
            }
            return Ok(());
        }
        // Match the work charged by element() and the six indices of paint_box.
        self.charge(batch.points.len() * 7)?;
        local.ancestors.pop();
        let mut primitive = self.primitive(
            &local,
            bounds,
            Brush::solid(panko::Color::WHITE),
            1.,
            Some(local.hit(root, bounds)),
        );
        primitive.payload = Payload::Discs(batch.points.clone());
        self.finish_draw(&local, primitive)
    }

    fn element_body(
        &mut self,
        context: &Context,
        element: &Element,
        inherited: Reveal,
    ) -> Result<(), String> {
        self.charge(1)?;
        let reveal = if inherited.progress < element.reveal.progress {
            inherited
        } else {
            element.reveal
        };
        if element.opacity == 0.into()
            || element.scale == 0.into()
            || element.horizontal.scale == 0.into()
            || reveal.progress == 0.into()
        {
            return Ok(());
        }
        let mut local = context.clone();
        local.transform *= math::transform::element(element)?.as_affine2();
        local.depth = element.layout.spatial_depth;
        local.normal = element.layout.spatial_normal;
        if !local.transform.is_finite() || !local.transform.inverse().is_finite() {
            return Err("composed transform exceeds rendering range".into());
        }
        let opacity = to_f64(element.opacity)? as f32;
        match element.geometry.as_ref() {
            Geometry::Text {
                edit,
                bounds,
                pending: false,
                ..
            } => {
                let cursors = &element.layout.text.cursor_elements;
                let draw = |drawing: &mut Self, text_opacity| -> Result<(), String> {
                    let mut content = local.clone();
                    content.ancestors.push(element.id.clone());
                    if let Some(edit) = edit {
                        for fragment in &edit.fragments {
                            drawing.element(&content, fragment, reveal)?;
                        }
                    } else {
                        let border = element
                            .stroke
                            .as_ref()
                            .map(|s| to_f64(s.width))
                            .transpose()?
                            .unwrap_or(0.) as f32
                            / 2.
                            + 1.;
                        let bounds = rect([
                            bounds.min.values[0] as f32,
                            bounds.min.values[1] as f32,
                            bounds.max.values[0] as f32,
                            bounds.max.values[1] as f32,
                        ])
                        .inflate(border, border);
                        if local.visible(bounds) {
                            drawing.shape(&local, element, reveal, text_opacity)?;
                        }
                    }
                    for cursor in cursors.iter() {
                        drawing.element(&content, cursor, reveal)?;
                    }
                    Ok(())
                };
                if edit.is_some() || !cursors.is_empty() {
                    self.layer(&local, opacity, |drawing| draw(drawing, 1.))?;
                } else {
                    draw(self, opacity)?;
                }
            }
            Geometry::Media { .. } => self.media(&local, element, reveal, opacity)?,
            Geometry::Box { children, .. } | Geometry::Code { children, .. } => {
                let box_surface = matches!(element.geometry.as_ref(), Geometry::Box { .. })
                    && (!matches!(&element.fill, Paint::Solid(color) if color.0.a == 0.into())
                        || element.stroke.is_some()
                        || element.layout.material.is_some()
                        || element.layout.ripple.is_some());
                self.layer(&local, opacity, |drawing| {
                    if box_surface {
                        drawing.shape(&local, element, reveal, 1.)?;
                    }
                    let mut content = local.clone();
                    let round_code = matches!(element.geometry.as_ref(), Geometry::Code { .. })
                        && !element.corner_radius().is_zero();
                    let viewport = if element.layout.clips() || round_code {
                        let viewport = ebi_core::scrolling::viewport(element)?;
                        content = content.clipped_box(
                            rect(viewport.map(|v| v as f32)),
                            geometry::box_corners(element)?,
                        );
                        element.layout.clips().then_some(viewport)
                    } else {
                        None
                    };
                    let chrome = content.clone();
                    if let Some(offset) = element.layout.scroll {
                        content.transform *= Affine2::from_translation(Point::new(
                            -offset.values[0] as f32,
                            -offset.values[1] as f32,
                        ));
                    }
                    content.ancestors.push(element.id.clone());
                    let scene = element.layout.plot.as_deref().and_then(|plot| match plot {
                        math::projection::Plot::Scene(scene) => Some(scene),
                        _ => None,
                    });
                    let spatial = scene.is_some();
                    content.in_depth_group |= spatial;
                    drawing.group(&content, 1., spatial, |drawing| {
                        for child in children {
                            drawing.element(&content, child, reveal)?;
                        }
                        if let Some(math::projection::Plot::Plane(plane)) =
                            element.layout.plot.as_deref()
                            && let Some(discs) = &plane.discs
                        {
                            drawing.discs(&content, element, plane, discs, reveal)?;
                        }
                        if let Some(scene) = scene {
                            drawing.programmable_meshes(&content, element, scene)?;
                        }
                        Ok(())
                    })?;
                    if let Some(viewport) = viewport {
                        drawing.scrollbars(&chrome, element, viewport)?;
                    }
                    Ok(())
                })?
            }
            _ => self.shape(&local, element, reveal, opacity)?,
        }
        Ok(())
    }
}
