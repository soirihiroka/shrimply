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
use std::{collections::HashSet, sync::Arc};

pub(crate) use ika::gpu::scene::Brush;
use ika::gpu::{
    canvas::{Canvas, DisplayList, inverse_pixel},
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
    Puppet(Arc<inochi2d::Puppet>, inochi2d::Pose),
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
                uvs: None,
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
    #[cfg(not(target_arch = "wasm32"))]
    Raytrace(Arc<ika::gpu::raytrace::Plan>, Vec<PreparedMeshTexture>),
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

pub(crate) struct CachedSceneTexture {
    pub commands: Arc<Vec<Command>>,
    pub work: usize,
}

pub(crate) enum PreparedMeshTexture {
    Raster(Arc<math::texture::Texture>),
    Bitmap(ika::gpu::canvas::Bitmap),
    Scene {
        revision: u64,
        size: [u32; 2],
        background: [f32; 4],
        commands: Arc<Vec<Command>>,
    },
}

impl PreparedMeshTexture {
    fn is_opaque(&self) -> bool {
        match self {
            PreparedMeshTexture::Raster(t) => t.is_opaque(),
            PreparedMeshTexture::Bitmap(bm) => {
                bm.pixels().as_chunks::<4>().0.iter().all(|p| p[3] == 255)
            }
            PreparedMeshTexture::Scene {
                background,
                commands,
                ..
            } => {
                background[3] >= 1.0
                    && commands.iter().all(|c| {
                        c.preserves_opaque_alpha() && !render::DrawCommand::reads_backdrop(c)
                    })
            }
        }
    }

    fn as_texture(&self) -> render::MeshTexture<'_, Command> {
        match self {
            PreparedMeshTexture::Raster(t) => render::MeshTexture {
                revision: t.revision(),
                size: [t.width(), t.height()],
                pixels: t.linear_pixels().map_or(
                    render::MeshPixels::Srgb8(t.pixels()),
                    render::MeshPixels::Linear16,
                ),
            },
            PreparedMeshTexture::Bitmap(bm) => bm.into(),
            PreparedMeshTexture::Scene {
                revision,
                size,
                background,
                commands,
            } => render::MeshTexture {
                revision: *revision,
                size: *size,
                pixels: render::MeshPixels::Scene {
                    commands,
                    background: *background,
                },
            },
        }
    }
}

#[derive(Default)]
struct PreparedMaterial {
    surface: Option<render::MeshSurface>,
    vertex: Option<Arc<math::mesh_shader::Program>>,
    fragment: Option<Arc<math::mesh_shader::Program>>,
    generator: Option<Arc<math::mesh_shader::Generator>>,
}

pub(crate) struct PreparedMesh {
    geometry: render::Geometry,
    projection: ika::scene_3d::Projection,
    mesh: ika::scene_3d::Mesh<PreparedMaterial>,
    textures: Vec<PreparedMeshTexture>,
    opaque: bool,
}

pub(crate) enum Command {
    Canvas {
        list: Box<DisplayList>,
        hit: Arc<crate::Hit>,
    },
    Draw(Box<Primitive>),
    Mesh(Box<PreparedMesh>, Rect, Arc<crate::Hit>),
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
    fn mesh_textures(&self) -> &[PreparedMeshTexture] {
        match self {
            Self::Mesh(prepared, ..) => &prepared.textures,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Draw(draw) if let Payload::Raytrace(_, textures) = &draw.payload => textures,
            _ => &[],
        }
    }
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
                        gradient: stroke.gradient,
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
                #[cfg(not(target_arch = "wasm32"))]
                Payload::Raytrace(plan, textures) => render::Command::Raytrace {
                    geometry: &draw.geometry,
                    plan,
                    textures: textures
                        .iter()
                        .map(PreparedMeshTexture::as_texture)
                        .collect(),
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
            Self::Mesh(prepared, ..) => {
                let material = &prepared.mesh.material;
                render::Command::Mesh {
                    geometry: &prepared.geometry,
                    mesh: render::ProgrammableMesh {
                        surface: material.surface.as_ref(),
                        vertex: material.vertex.as_deref().map(program),
                        fragment: material.fragment.as_deref().map(program),
                        textures: prepared
                            .textures
                            .iter()
                            .map(PreparedMeshTexture::as_texture)
                            .collect(),
                        generator: material.generator.as_deref().map(generator),
                        ..prepared.mesh.draw(prepared.projection, prepared.opaque)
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

fn program(p: &math::mesh_shader::Program) -> render::MeshShader<'_> {
    render::MeshShader {
        source: &p.source,
        words: &p.words,
    }
}

fn generator(g: &math::mesh_shader::Generator) -> render::MeshGenerator<'_> {
    render::MeshGenerator {
        counts: [g.vertex_count, g.triangle_count],
        vertices: program(&g.vertices),
        triangles: program(&g.triangles),
    }
}

fn generation_work(g: &math::mesh_shader::Generator) -> usize {
    mesh_compute_work(g.vertex_count as usize, g.vertices.work(0)).saturating_add(
        mesh_compute_work(g.triangle_count as usize, g.triangles.work(0)),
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
        Self::visit_inner(commands, recurse_replay, false, emit);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn visit_with_scene_textures<'a>(
        commands: &'a [Self],
        recurse_replay: &impl Fn(&Recording) -> bool,
        emit: &mut impl FnMut(&'a Self),
    ) {
        Self::visit_inner(commands, recurse_replay, true, emit);
    }

    fn visit_inner<'a>(
        commands: &'a [Self],
        recurse_replay: &impl Fn(&Recording) -> bool,
        include_scene_textures: bool,
        emit: &mut impl FnMut(&'a Self),
    ) {
        for command in commands {
            emit(command);
            match command {
                Self::Layer { commands, .. } | Self::Transform { commands, .. } => {
                    Self::visit_inner(commands, recurse_replay, include_scene_textures, emit)
                }
                Self::Replay(rec) if recurse_replay(rec) => {
                    Self::visit_inner(&rec.commands, recurse_replay, include_scene_textures, emit)
                }
                _ if include_scene_textures => {
                    for texture in command.mesh_textures() {
                        if let PreparedMeshTexture::Scene { commands, .. } = texture {
                            Self::visit_inner(
                                commands,
                                recurse_replay,
                                include_scene_textures,
                                emit,
                            );
                        }
                    }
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

    pub fn retained_bytes(commands: &[Self]) -> usize {
        let mut seen = HashSet::new();
        commands.iter().map(|c| c.bytes_dedup(&mut seen)).sum()
    }

    fn bytes_dedup(&self, seen: &mut HashSet<usize>) -> usize {
        use std::mem::{size_of, size_of_val};
        fn charge_texture(
            seen: &mut HashSet<usize>,
            texture: &Arc<math::texture::Texture>,
        ) -> usize {
            if seen.insert(Arc::as_ptr(texture) as usize) {
                texture.retained_bytes()
            } else {
                0
            }
        }
        let texture_bytes: usize = self
            .mesh_textures()
            .iter()
            .map(|t| match t {
                PreparedMeshTexture::Raster(r) => charge_texture(seen, r),
                PreparedMeshTexture::Bitmap(bm) => {
                    let pixels = bm.pixels();
                    if seen.insert(pixels.as_ptr() as usize) {
                        pixels.len()
                    } else {
                        0
                    }
                }
                PreparedMeshTexture::Scene { commands, .. } => {
                    if seen.insert(Arc::as_ptr(commands) as usize) {
                        commands.iter().map(|c| c.bytes_dedup(seen)).sum()
                    } else {
                        0
                    }
                }
            })
            .sum();
        size_of::<Self>()
            + texture_bytes
            + match self {
                Self::Draw(draw) => {
                    size_of::<Primitive>()
                        + draw.geometry.retained_bytes()
                        + match &draw.payload {
                            #[cfg(not(target_arch = "wasm32"))]
                            Payload::Raytrace(plan, _) => plan.bytes(),
                            Payload::Plain => 0,
                            Payload::Discs(discs) => size_of_val(discs.as_ref()),
                            Payload::Face(f) => {
                                size_of_val(f.positions.as_slice())
                                    + size_of_val(f.normals.as_slice())
                            }
                            Payload::Stroke(s, _) => {
                                size_of_val(s.as_ref()) + size_of_val(s.points.as_slice())
                            }
                            Payload::Image(Image::Bitmap(b)) => charge_texture(seen, b),
                            Payload::Image(Image::Shader(s)) => s.kernel.bytes(),
                            Payload::Image(_) => 0,
                            Payload::Surface(Surface::Shader { source, .. }) => source.len(),
                            Payload::Surface(Surface::BuiltIn(_)) => 0,
                        }
                        + draw.hit.as_ref().map_or(0, |h| h.bytes(seen))
                }
                Self::Mesh(prepared, _, hit) => {
                    let mesh = &prepared.mesh;
                    let surface_bytes = mesh.material.surface.as_ref().map_or(0, |s| {
                        size_of_val(s.colors.as_slice()) + size_of_val(s.uvs.as_slice())
                    });
                    hit.bytes(seen)
                        + prepared.geometry.retained_bytes()
                        + size_of_val(mesh.vertices.as_slice())
                        + size_of_val(mesh.normals.as_slice())
                        + size_of_val(mesh.instances.as_slice())
                        + size_of_val(mesh.tints.as_slice())
                        + size_of_val(mesh.indices.as_slice())
                        + surface_bytes
                        + [
                            mesh.material.vertex.as_deref(),
                            mesh.material.fragment.as_deref(),
                        ]
                        .into_iter()
                        .flatten()
                        .map(|p| p.source.len() + p.varying.len() + size_of_val(p.words.as_ref()))
                        .sum::<usize>()
                        + mesh
                            .material
                            .generator
                            .as_ref()
                            .map_or(0, |g| g.vertices.bytes() + g.triangles.bytes())
                }
                Self::Canvas { list, hit } => list.bytes() + hit.bytes(seen),
                Self::Layer { commands, .. } | Self::Transform { commands, .. } => {
                    commands.iter().map(|c| c.bytes_dedup(seen)).sum()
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
    ancestors: Arc<Vec<String>>,
    viewport: Rect,
}

impl Context {
    pub(crate) fn new(options: &crate::Options) -> Result<Self, String> {
        Self::viewport(
            [options.width, options.height],
            [
                to_f64(options.logical_width)?,
                to_f64(options.logical_height)?,
            ],
        )
    }

    fn viewport(size: [u32; 2], logical: [f64; 2]) -> Result<Self, String> {
        let size = size.map(|v| v as f32);
        let [lw, lh] = logical.map(|v| v as f32);
        let transform = Affine2::from_scale(Point::new(size[0] / lw, size[1] / lh));
        if !transform.is_finite() || !lw.is_finite() || !lh.is_finite() || lw <= 0. || lh <= 0. {
            return Err("logical viewport must have positive finite dimensions".into());
        }
        Ok(Self {
            transform,
            depth: None,
            in_depth_group: false,
            normal: None,
            clips: Arc::default(),
            ancestors: Default::default(),
            viewport: rect_size(size),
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

    fn child(&self, parent: &Element) -> Self {
        let mut child = self.clone();
        Arc::make_mut(&mut child.ancestors).push(parent.id.clone());
        child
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
                (media::Kind::Inochi2D, _) => "Inochi2D",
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

pub(crate) struct BoxMesh {
    outer: Rect,
    hole: Option<Rect>,
    mesh: Arc<Mesh>,
}

const MAX_SCENE_TEXTURE_DEPTH: usize = 4;

pub(crate) struct Drawing<'a> {
    pub renderer: &'a mut Renderer,
    pub work: usize,
    pub commands: Vec<Command>,
    pub video: Option<crate::video::SampleTime>,
    pub animation: Option<&'a Animation>,
    pub time: Fraction,
    pub video_mode: crate::VideoMode,
    pub scene_texture_depth: usize,
}

impl<'a> Drawing<'a> {
    pub(crate) fn new(renderer: &'a mut Renderer, max_work: usize) -> Self {
        Self {
            renderer,
            work: max_work,
            commands: Vec::new(),
            video: None,
            animation: None,
            time: Fraction::from(0),
            video_mode: crate::VideoMode::Export,
            scene_texture_depth: 0,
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
        mesh: Arc<Mesh>,
        context: &Context,
        bounds: Rect,
        brush: Brush,
        opacity: f32,
        hit: Option<Arc<crate::Hit>>,
    ) -> Primitive {
        Primitive {
            geometry: render::Geometry {
                mesh,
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
        let mut draw = Self::primitive(
            Arc::default(),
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

    fn box_mesh(&mut self, outer: Rect, hole: Option<Rect>) -> Arc<Mesh> {
        let meshes = &mut self.renderer.box_meshes;
        if let Some(cached) = meshes
            .iter()
            .flatten()
            .find(|m| m.outer == outer && m.hole == hole)
        {
            return Arc::clone(&cached.mesh);
        }
        let mesh = ika::gpu::canvas::box_mesh(outer, hole);
        meshes.swap(0, 1);
        meshes[0] = Some(BoxMesh {
            outer,
            hole,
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
        let radius = corners.fitted_radius(bounds);
        let (quad, clips) = if aa || radius > 0. {
            let Some((inverse, local_pixel)) = inverse_pixel(context.transform) else {
                return Ok(());
            };
            let clips = Clip::box_clips(
                &context.clips,
                inverse,
                bounds,
                corners.with_radius(radius).antialiased(),
                None,
            );
            (bounds.inflate(local_pixel.x, local_pixel.y), Some(clips))
        } else {
            (bounds, None)
        };
        self.charge(6)?;
        let mut draw = Self::primitive(
            self.box_mesh(quad, None),
            context,
            bounds,
            brush,
            opacity,
            hit,
        );
        draw.payload = payload;
        if let Some(clips) = clips {
            draw.geometry.clips = clips;
        }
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
        let outer_corners = match (radius > 0., style.join) {
            (true, _) => corners.with_radius(radius).outset(half),
            (false, LineJoin::Round) => Corners::Round(half),
            (false, LineJoin::Miter) => Corners::SQUARE.antialiased(),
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
        let Some((inverse, local_pixel)) = inverse_pixel(context.transform) else {
            return Ok(true);
        };
        let inner = outer_corners.inset(outer, width);
        let quad = outer.inflate(local_pixel.x, local_pixel.y);
        let hole = inner.and_then(|(bounds, corners)| {
            ika::gpu::canvas::frame_hole(bounds, corners.radius(), local_pixel)
        });
        let mesh = self.box_mesh(quad, hole);
        self.charge(mesh.indices.len())?;
        let mut draw = Self::primitive(mesh, context, bounds, brush, opacity, hit);
        draw.stroke_hit = true;
        draw.geometry.clips = Clip::box_clips(&context.clips, inverse, outer, outer_corners, inner);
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
        let mut draw = Self::primitive(Arc::default(), context, bounds, brush, opacity, hit);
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
        let box_rect = rect([x, y, width, height].map(|v| v as f32));
        let hit = context.hit(element, box_rect);
        #[cfg(not(target_arch = "wasm32"))]
        let box_context = context.clone();
        context.transform *=
            Affine2::from_translation(Point::new(width as f32 * 0.5, height as f32 * 0.5));

        let raytrace = scene.renderer == ika::core_3d::asset::SceneRendererMode::RayTracing;
        #[cfg(target_arch = "wasm32")]
        if raytrace {
            return Err(
                "Scene3D renderer=\"ray_tracing\" requires a desktop GPU; use renderer=\"raster\" on WebAssembly".into(),
            );
        }
        let view = scene.view();
        let (far, near) = match scene.depth_range_for(&view) {
            Some(range) => range,
            None if scene.landscape.is_some() || scene.has_volume() => (0., 0.),
            None => return Ok(()),
        };
        let projection = view.projection(far, near);
        let fallback = [viewport.width(), viewport.height()];
        let mut models = ika::scene_3d::Scene::<ika::scene_3d::Surface>::new(projection)?;
        let mut mesh_textures = Vec::new();
        for ms in scene.model_series() {
            let model_mat = ms.model.as_mat4();
            let model = &ms.instance.model;
            let textures = if ms.texture.is_some() {
                None
            } else if let Some(textures) = self.renderer.model_textures.get(&model.revision()) {
                Some(textures)
            } else {
                let textures = Arc::new(ika::scene_3d::Scene::model_textures(&model.asset)?);
                let bytes = textures.iter().map(|t| t.pixels().len()).sum();
                self.renderer
                    .model_textures
                    .insert(model.revision(), textures.clone(), bytes);
                Some(textures)
            };
            let start = models.meshes.len();
            models.push_scene_asset_with_textures(
                (&model.asset, textures.as_deref().map(Vec::as_slice)),
                ms.instance.pose.as_deref().map(|p| &p.pose),
                &view,
                (model_mat, ms.instances),
                scene.depth,
                ms.instance.dual_quat,
            )?;
            let tint = match ms.fill {
                Paint::Solid(color) => Some(color.srgba()?)
                    .filter(|rgba| *rgba != [1.; 4])
                    .map(pack_linear_rgba8),
                _ => None,
            };
            let instance_tints = math::color::instance_tints(ms.instance_colors)?;
            for mesh in &mut models.meshes[start..] {
                mesh.tints.clone_from(&instance_tints);
                mesh.material.lit &= ms.lit;
                let texture = if let Some(tex_ref) = ms.texture {
                    if let Some(tint) = tint {
                        mesh.material.colors.fill(tint);
                    }
                    let texture = self.prepare_mesh_texture(tex_ref, || {
                        projection.texture_extent(
                            mesh,
                            &mesh.material.uvs,
                            context.transform,
                            fallback,
                        )
                    })?;
                    mesh.material.wrap = ms.wrap;
                    if mesh.material.alpha_cutoff == Some(0.) && !texture.is_opaque() {
                        mesh.material.alpha_cutoff = None;
                    }
                    Some(texture)
                } else {
                    mesh.material
                        .texture
                        .take()
                        .map(PreparedMeshTexture::Bitmap)
                };
                mesh_textures.push(texture);
            }
        }

        let prepare_surface = |drawing: &mut Self,
                               mesh: &mut ika::scene_3d::Mesh<math::mesh_shader::Material>,
                               srgba: [f32; 4]|
         -> Result<_, String> {
            let material = &mesh.material;
            let texture = material
                .surface_texture
                .as_ref()
                .map(|tex| {
                    drawing.prepare_mesh_texture(tex, || {
                        // GPU programs can deform the mesh or generate arbitrary UVs.
                        if material.vertex.is_some() || material.generator.is_some() {
                            fallback
                        } else {
                            projection.texture_extent(
                                mesh,
                                &material.uvs,
                                context.transform,
                                fallback,
                            )
                        }
                    })
                })
                .transpose()?;
            let opaque =
                srgba[3] >= 1.0 && texture.as_ref().is_none_or(PreparedMeshTexture::is_opaque);
            let surface = render::MeshSurface {
                colors: vec![pack_linear_rgba8(srgba); mesh.vertices.len()],
                atlas: [0., 0., 1., 1.],
                wrap: material.wrap,
                alpha_cutoff: (raytrace && opaque).then_some(0.),
                nearest: false,
                ray_triplanar: material.ray_triplanar,
                ray_grain: material.ray_grain,
                ray_pbr: material.ray_pbr,
                ray_subsurface: material.ray_subsurface,
                ray_ior: material.ray_ior,
                ray_transmission: material.ray_transmission,
                lit: material.lit,
                uvs: std::mem::take(&mut mesh.material.uvs),
                texture: None,
            };
            Ok((surface, texture, opaque))
        };

        #[cfg(not(target_arch = "wasm32"))]
        if raytrace {
            let (target_size, proj) = projection.render_target(
                Point::new(width as f32, height as f32),
                box_context.transform,
                math::texture::MAX_TEXTURE_DIMENSION,
            );
            let mut rt_scene = ika::scene_3d::Scene::new(proj)?;
            rt_scene.meshes = models.meshes;
            for mut mesh in scene.shader_meshes(&view, projection)?.meshes {
                self.bake_generator(&mut mesh)?;
                let srgba = match &mesh.material.fill {
                    Paint::Solid(c) => c.srgba()?,
                    Paint::LinearGradient { stops, .. } => stops
                        .first()
                        .map(|s| s.color.srgba())
                        .transpose()?
                        .unwrap_or([0.8, 0.8, 0.8, 1.0]),
                };
                let (surface, texture, _) = prepare_surface(self, &mut mesh, srgba)?;
                rt_scene.push(mesh.map_material(|_| surface))?;
                mesh_textures.push(texture);
            }
            if !rt_scene.meshes.is_empty() || scene.landscape.is_some() || scene.has_volume() {
                let [w, h] = target_size.map(|n| n as usize);
                self.charge(w.saturating_mul(h).saturating_mul(4))?;
                let (plan, textures) = rt_scene.raytrace_plan(
                    target_size,
                    scene
                        .ray_samples
                        .unwrap_or(math::projection::Scene::DEFAULT_RAY_SAMPLES),
                    mesh_textures.into_iter(),
                    |tex| (std::mem::discriminant(tex), tex.as_texture().revision),
                )?;
                let mut prim = Self::primitive(
                    self.box_mesh(box_rect, None),
                    &box_context,
                    box_rect,
                    render::Brush::solid(panko::Color::WHITE),
                    1.,
                    Some(hit),
                );
                prim.geometry.depth = None;
                prim.geometry.normal = None;
                let plan = plan.with_lighting(
                    scene.ray_light,
                    scene.ray_sun,
                    scene.ray_sky,
                    scene.ray_haze,
                    scene.ray_bounces,
                    scene.ray_sun_radius,
                );
                let plan = plan.with_exposure(scene.ray_exposure).with_volume(
                    &scene.ray_volume,
                    scene.ray_scatter,
                    view.matrix().inverse().as_mat4().to_affine_rows(),
                )?;
                let plan = if let Some(grid) = &scene.ray_grid {
                    plan.with_density_grid(grid.grid.clone())?
                } else {
                    plan
                };
                let plan = if let Some(t) = &scene.landscape {
                    let plan = plan
                        .with_indexed_landscape(
                            [t.scale, t.wind, t.seed as f32, 0.],
                            [t.path, t.slope, t.water, t.bed, t.strata, t.botany],
                            t.scatter,
                            (&t.blocks, &t.trees),
                            &t.decoders,
                            &mut self.renderer.landscape_index,
                        )?
                        .with_strands(&t.strands)?
                        .with_tracked_strand_batches(
                            t.strand_instances.iter().map(|batch| {
                                (
                                    batch.segments.as_ref(),
                                    batch.transforms.as_ref(),
                                    batch.tints.as_ref(),
                                )
                            }),
                            t.strand_ids.clone(),
                        )?
                        .with_adaptive_sampling(t.adaptive)?;
                    let plan = match t.optix {
                        Some(blend) => plan.with_optix(blend, t.optix_upscale)?,
                        None => plan,
                    };
                    match t.history {
                        Some(frame) => plan.with_history(frame)?,
                        None => plan,
                    }
                } else {
                    plan
                };
                prim.payload = Payload::Raytrace(Arc::new(plan), textures);
                self.commands.push(Command::Draw(Box::new(prim)));
            }
            return Ok(());
        }

        let bounds = rect_size([1., 1.]);
        if !models.meshes.is_empty() {
            let brush = render::Brush::solid(panko::Color::WHITE);
            let mut geometry =
                Self::primitive(Arc::default(), &context, bounds, brush, 1., None).geometry;
            geometry.normal = Some([0.; 3]);
            for (mesh, texture) in models.meshes.into_iter().zip(mesh_textures) {
                let work = mesh_compute_work(
                    mesh.vertices.len().saturating_mul(1 + mesh.instances.len()),
                    1,
                )
                .saturating_add(mesh_fragment_work(viewport, 1));
                self.charge(work)?;
                let opaque = mesh.material.alpha_cutoff.is_some();
                self.commands.push(Command::Mesh(
                    Box::new(PreparedMesh {
                        geometry: geometry.clone(),
                        projection,
                        mesh: mesh.map_material(|surface| PreparedMaterial {
                            surface: Some(surface),
                            ..Default::default()
                        }),
                        textures: texture.into_iter().collect(),
                        opaque,
                    }),
                    viewport,
                    hit.clone(),
                ));
            }
        }
        for mut mesh in scene.shader_meshes(&view, projection)?.meshes {
            if mesh.material.surface_texture.is_some() && mesh.material.generator.is_some() {
                self.bake_generator(&mut mesh)?;
            }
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
            let generation = material.generator.as_deref().map_or(0, generation_work);
            let work = mesh_compute_work(
                vertices.saturating_mul(1 + mesh.instances.len()),
                vertex_work,
            )
            .saturating_add(mesh_fragment_work(viewport, fragment_work))
            .saturating_add(generation);
            let remaining = self.work;
            self.charge(work).map_err(|error| {
                format!("{error} (mesh needs {work} units with {remaining} remaining)")
            })?;
            let normal = material.lit.then_some([0.; 3]);
            let mut surface = None;
            let mut textures = Vec::new();
            let mut opaque = material.opaque;
            let brush = if let Some(fragment) = &material.fragment {
                let brush = brush_for_paint(&material.fill, bounds)?;
                for tex_ref in fragment.textures.iter() {
                    textures.push(self.prepare_mesh_texture(tex_ref, || fallback)?);
                }
                brush
            } else if let Paint::Solid(color) = &material.fill {
                let srgba = color.srgba()?;
                if material.surface_texture.is_some()
                    || (material.generator.is_none() && material.vertex.is_none())
                {
                    let (prepared, texture, solid) = prepare_surface(self, &mut mesh, srgba)?;
                    opaque |= solid;
                    textures.extend(texture);
                    surface = Some(prepared);
                }
                Brush::solid(panko::Color::from(srgba))
            } else {
                return Err(
                    "a programmable mesh requires a solid fill or a fragment function".into(),
                );
            };
            let mut geometry =
                Self::primitive(Arc::default(), &context, bounds, brush, 1., None).geometry;
            geometry.normal = normal;
            self.commands.push(Command::Mesh(
                Box::new(PreparedMesh {
                    geometry,
                    projection,
                    mesh: mesh.map_material(|material| PreparedMaterial {
                        surface,
                        vertex: material.vertex,
                        fragment: material.fragment,
                        generator: material.generator,
                    }),
                    textures,
                    opaque,
                }),
                viewport,
                hit.clone(),
            ));
        }
        Ok(())
    }

    fn bake_generator(
        &mut self,
        mesh: &mut ika::scene_3d::Mesh<math::mesh_shader::Material>,
    ) -> Result<(), String> {
        let Some(g) = mesh.material.generator.take() else {
            return Ok(());
        };
        self.charge(generation_work(&g))?;
        #[cfg(target_arch = "wasm32")]
        return Err("generated textured meshes require a native GPU".into());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let baked = render::bake_mesh(generator(&g))?;
            mesh.vertices.clone_from(&baked.positions);
            mesh.normals.clone_from(&baked.normals);
            mesh.indices.clone_from(&baked.indices);
            if mesh.material.surface_texture.is_some() && mesh.material.ray_triplanar.is_none() {
                mesh.material.uvs = math::projection::planar_uvs(&mesh.vertices);
            }
            Ok(())
        }
    }

    fn prepare_mesh_texture(
        &mut self,
        tex_ref: &math::scene_texture::MeshTextureRef,
        screen_extent: impl FnOnce() -> [f32; 2],
    ) -> Result<PreparedMeshTexture, String> {
        match tex_ref {
            math::scene_texture::MeshTextureRef::Raster(texture) => {
                Ok(PreparedMeshTexture::Raster(texture.clone()))
            }
            math::scene_texture::MeshTextureRef::Scene(scene_tex) => {
                if self.scene_texture_depth >= MAX_SCENE_TEXTURE_DEPTH {
                    return Err("SceneTexture nesting exceeds the maximum depth".into());
                }
                let mut sampled = if let Some(animation) = self.animation {
                    animation.sample_element_with(
                        &scene_tex.content,
                        self.time,
                        ebi_data::resolve_pending,
                    )?
                } else {
                    let mut el = scene_tex.content.as_ref().clone();
                    ebi_data::resolve_pending(&mut el, self.time)?;
                    el
                };
                let default_logical = self
                    .animation
                    .and_then(|anim| {
                        let (w, h) = anim.logical_size();
                        Some([to_f64(w).ok()?, to_f64(h).ok()?])
                    })
                    .unwrap_or([360.0, 360.0]);
                let logical =
                    scene_texture_logical_size(&sampled, scene_tex.size, default_logical)?;
                let aspect = (logical[0] / logical[1].max(1e-6)) as f32;
                let pixel_size = scene_tex.resolve_size(screen_extent, aspect);
                let pixel_work = (pixel_size[0] as usize)
                    .saturating_mul(pixel_size[1] as usize)
                    .saturating_mul(2);
                self.charge(pixel_work)?;
                let bg = scene_tex.background.srgba()?;
                let has_video = crate::video::contains(&sampled);
                let has_nested = has_scene_texture(&sampled);
                let list_transition_key = self
                    .animation
                    .map(|anim| anim.list_views.active_transition_key(&sampled, self.time))
                    .transpose()?
                    .flatten();
                let video = has_video.then(|| {
                    self.video.unwrap_or(crate::video::SampleTime {
                        elapsed: self.time,
                        #[cfg(target_arch = "wasm32")]
                        next_elapsed: None,
                        root: usize::MAX,
                        mode: self.video_mode,
                    })
                });
                let unchanged = sampled == *scene_tex.content;
                let sampled_digest = if unchanged {
                    None
                } else {
                    Some(ebi_core::digest_json(&sampled)?)
                };
                let base_key = SceneTextureKey {
                    scene_tex,
                    sampled_digest: sampled_digest.as_deref(),
                    logical,
                    pixel_size,
                    background: bg,
                    video_sample: video.map(|v| (v.elapsed, v.root)),
                    list_transition_key,
                    font_epoch: ebi_data::font::system_font_epoch(),
                }
                .finish();
                let cacheable = !has_nested && !has_video;
                if cacheable && let Some(cached) = self.renderer.scene_textures.get(&base_key) {
                    self.charge(cached.work)?;
                    return Ok(PreparedMeshTexture::Scene {
                        revision: base_key,
                        size: pixel_size,
                        background: bg,
                        commands: cached.commands.clone(),
                    });
                }
                if let Some(animation) = self.animation {
                    animation.resolve_element_with(
                        &mut sampled,
                        logical,
                        self.time,
                        ebi_data::resolve_pending,
                    )?;
                } else {
                    ebi_core::layout::resolve_with(
                        &mut sampled,
                        logical,
                        ebi_data::resolve_pending,
                    )?;
                }
                let context = Context::viewport(pixel_size, logical)?;
                let work_before = self.work;
                let mut child = Drawing {
                    renderer: self.renderer,
                    work: self.work,
                    commands: Vec::new(),
                    video,
                    animation: self.animation,
                    time: self.time,
                    video_mode: self.video_mode,
                    scene_texture_depth: self.scene_texture_depth + 1,
                };
                child.element(&context, &sampled, Reveal::default())?;
                let child_work = work_before.saturating_sub(child.work);
                self.work = child.work;
                let commands = Arc::new(child.commands);
                let revision = if cacheable {
                    let bytes = Command::retained_bytes(&commands);
                    self.renderer.scene_textures.insert(
                        base_key,
                        Arc::new(CachedSceneTexture {
                            commands: commands.clone(),
                            work: child_work,
                        }),
                        bytes,
                    );
                    base_key
                } else {
                    scene_texture_dynamic_revision(base_key, &commands)
                };
                Ok(PreparedMeshTexture::Scene {
                    revision,
                    size: pixel_size,
                    background: bg,
                    commands,
                })
            }
        }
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
                        element.layout.spatial_gradient.unwrap_or_default(),
                        element
                            .layout
                            .spatial_pressure
                            .as_deref()
                            .map(Vec::as_slice),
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
                    if let Some((clip_inverse, local_pixel)) =
                        inverse_pixel(context.transform * seg_xform)
                    {
                        let half = width * 0.5;
                        let seg_rect = rect([0., -half, length, half]);
                        let vertices = corners(seg_rect.inflate(local_pixel.x, local_pixel.y))
                            .map(|p| seg_xform.transform_point2(Point::from_array(p)).to_array());
                        self.emit_fill(context, element, bounds, opacity, |drawing, draw| {
                            drawing.charge(6)?;
                            draw.geometry.clips = Clip::box_clips(
                                &context.clips,
                                clip_inverse,
                                seg_rect,
                                Corners::SQUARE.antialiased(),
                                None,
                            );
                            draw.geometry.mesh = ika::gpu::canvas::quad_mesh(vertices);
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
        if bounds.is_empty() && prepared.corners().is_some() {
            return Ok(());
        }
        let progress = to_f64(reveal.progress)? as f32;
        let start = match element.reveal.span {
            Some(span) => (progress - geometry::f32_frac(span)?).max(0.),
            None => 0.,
        };
        if start >= progress {
            return Ok(());
        }
        let hit = context.hit(element, bounds);
        let partial_reveal = progress < 1. || start > 0.;
        let sdf_box = prepared
            .corners()
            .filter(|_| !partial_reveal)
            .map(|corners| (bounds, corners));
        let contours = partial_reveal
            .then(|| geometry::Contours::new(prepared.path(), context.tolerance(), &mut self.work))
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
        let bars = math::scroll::bars(viewport, element.layout.scroll_range, scroll, overflow);
        if bars.is_empty() {
            return Ok(());
        }
        let hit = context.hit(element, rect(viewport.map(|v| v as f32)));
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
        } else if let media::Source::Inochi2D(puppet) = asset.source() {
            let elapsed = self
                .video
                .map_or(Fraction::from(0), |sample| sample.elapsed);
            let (model, pose) = crate::puppet::sample(asset.fingerprint(), puppet, elapsed)?;
            MediaImage::Puppet(model, pose)
        } else if let media::Source::Asciinema(ac) = asset.source() {
            let elapsed = self
                .video
                .map_or(Fraction::from(0), |sample| sample.elapsed);
            let time = math::media::asciinema_time(elapsed, ac)?;
            let time_seconds = to_f64(time)?.max(0.0);
            let recording = ac.recording()?;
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
            || matches!(
                &image,
                MediaImage::Svg(_) | MediaImage::Asciinema(_) | MediaImage::Puppet(..)
            ) {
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
            MediaImage::Puppet(model, pose) => drawing.draw_canvas(&content, hit, |canvas| {
                model.draw(
                    canvas,
                    pose,
                    Point::ZERO,
                    Point::new(fitted.width(), fitted.height()),
                    opacity,
                )
            }),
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
        let mut draw = Self::primitive(
            self.box_mesh(quad, None),
            context,
            bounds,
            Brush::solid(panko::Color::WHITE),
            opacity,
            Some(hit),
        );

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
            let local = local.child(root);
            for disc in batch.points.iter() {
                let marker = plane.marker(root, disc.index, disc.center.map(f64::from));
                self.element(&local, &marker, reveal)?;
            }
            return Ok(());
        }
        // Match the work charged by element() and the six indices of paint_box.
        self.charge(batch.points.len() * 7)?;
        let mut primitive = Self::primitive(
            Arc::default(),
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
                    Ok(())
                };
                if edit.is_none() && cursors.is_empty() {
                    draw(self, opacity)?;
                } else {
                    self.layer(&local, opacity, |drawing| {
                        let content = local.child(element);
                        if let Some(edit) = edit {
                            for fragment in &edit.fragments {
                                drawing.element(&content, fragment, reveal)?;
                            }
                        } else {
                            draw(drawing, 1.)?;
                        }
                        for cursor in cursors.iter() {
                            drawing.element(&content, cursor, reveal)?;
                        }
                        Ok(())
                    })?;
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
                    if children.is_empty()
                        && element.layout.plot.is_none()
                        && !element.layout.clips()
                    {
                        return Ok(());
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
                    let chrome = viewport.map(|bounds| (content.clone(), bounds));
                    if let Some(offset) = element.layout.scroll {
                        content.transform *= Affine2::from_translation(Point::new(
                            -offset.values[0] as f32,
                            -offset.values[1] as f32,
                        ));
                    }
                    let scene = element.layout.plot.as_deref().and_then(|plot| match plot {
                        math::projection::Plot::Scene(scene) => Some(scene),
                        _ => None,
                    });
                    // A traced image already resolves depth and subpixel coverage.
                    // The opaque depth pass would discard fractional alpha, including
                    // antialiased silhouettes and fog in front of a clear background.
                    let (raster, traced) = match scene {
                        Some(s)
                            if s.renderer == ika::core_3d::asset::SceneRendererMode::RayTracing =>
                        {
                            (None, Some(s))
                        }
                        _ => (scene, None),
                    };
                    let depth = raster.is_some() || (traced.is_some() && !children.is_empty());
                    content.in_depth_group |= depth;
                    drawing.group(&content, 1., depth, |drawing| {
                        if !children.is_empty() {
                            let child_context = content.child(element);
                            for child in children {
                                drawing.element(&child_context, child, reveal)?;
                            }
                        }
                        if let Some(math::projection::Plot::Plane(plane)) =
                            element.layout.plot.as_deref()
                            && let Some(discs) = &plane.discs
                        {
                            drawing.discs(&content, element, plane, discs, reveal)?;
                        }
                        if let Some(scene) = raster {
                            drawing.programmable_meshes(&content, element, scene)?;
                        }
                        Ok(())
                    })?;
                    if let Some(scene) = traced {
                        drawing.programmable_meshes(&content, element, scene)?;
                    }
                    if let Some((chrome, viewport)) = chrome {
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

use ebi_core::math::color::pack_linear_rgba8;

fn scene_texture_logical_size(
    element: &Element,
    explicit_pixels: Option<[u32; 2]>,
    default_viewport: [f64; 2],
) -> Result<[f64; 2], String> {
    let explicit_dim = |n: Option<Number>| -> Result<Option<f64>, String> {
        match n {
            Some(Number {
                value,
                unit: Unit::Length,
            }) => {
                let v = to_f64(value)?;
                Ok((v.is_finite() && v > 0.0).then_some(v))
            }
            _ => Ok(None),
        }
    };
    let (mut w, mut h) = (
        explicit_dim(element.layout.width)?,
        explicit_dim(element.layout.height)?,
    );
    if w.is_none() || h.is_none() {
        match element.geometry.as_ref() {
            Geometry::Media { width, height, .. } => {
                let gw = to_f64(*width)?;
                let gh = to_f64(*height)?;
                if w.is_none() && gw > 0.0 {
                    w = Some(gw);
                }
                if h.is_none() && gh > 0.0 {
                    h = Some(gh);
                }
            }
            Geometry::Circle { radius } => {
                let d = to_f64(*radius)? * 2.0;
                if d > 0.0 {
                    w = w.or(Some(d));
                    h = h.or(Some(d));
                }
            }
            Geometry::Outline { bounds, .. } | Geometry::Text { bounds, .. } => {
                let bw = bounds.max.values[0] - bounds.min.values[0];
                let bh = bounds.max.values[1] - bounds.min.values[1];
                if w.is_none() && bw.is_finite() && bw > 0.0 {
                    w = Some(bw);
                }
                if h.is_none() && bh.is_finite() && bh > 0.0 {
                    h = Some(bh);
                }
            }
            _ => {}
        }
    }
    let fallback = explicit_pixels
        .map(|[pw, ph]| [pw as f64, ph as f64])
        .unwrap_or(default_viewport);
    Ok([
        w.unwrap_or(fallback[0]).max(1.0),
        h.unwrap_or(fallback[1]).max(1.0),
    ])
}

struct SceneTextureKey<'a> {
    scene_tex: &'a math::scene_texture::SceneTexture,
    sampled_digest: Option<&'a str>,
    logical: [f64; 2],
    pixel_size: [u32; 2],
    background: [f32; 4],
    video_sample: Option<(Fraction, usize)>,
    list_transition_key: Option<u64>,
    font_epoch: Option<ebi_data::font::FontEpoch>,
}

impl SceneTextureKey<'_> {
    fn finish(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.logical.map(f64::to_bits).hash(&mut hasher);
        self.pixel_size.hash(&mut hasher);
        self.background.map(f32::to_bits).hash(&mut hasher);
        self.video_sample.hash(&mut hasher);
        self.list_transition_key.hash(&mut hasher);
        self.font_epoch.hash(&mut hasher);
        match self.sampled_digest {
            None => self.scene_tex.revision().hash(&mut hasher),
            Some(digest) => digest.hash(&mut hasher),
        }
        hasher.finish().max(1)
    }
}

fn scene_texture_dynamic_revision(base_key: u64, commands: &[Command]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    base_key.hash(&mut hasher);
    Command::visit(commands, &|_| false, &mut |cmd| match cmd {
        cmd if !cmd.mesh_textures().is_empty() => {
            for texture in cmd.mesh_textures() {
                if let PreparedMeshTexture::Scene { revision, .. } = texture {
                    1u8.hash(&mut hasher);
                    revision.hash(&mut hasher);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Command::Draw(draw) if let Payload::Image(Image::NativeVideo(v)) = &draw.payload => {
            2u8.hash(&mut hasher);
            v.frame.id().hash(&mut hasher);
        }
        #[cfg(target_arch = "wasm32")]
        Command::Draw(draw)
            if let Payload::Image(Image::WebVideo { frame, .. }) = &draw.payload =>
        {
            2u8.hash(&mut hasher);
            frame.id().hash(&mut hasher);
        }
        Command::Draw(draw) if let Payload::Image(Image::Bitmap(b)) = &draw.payload => {
            3u8.hash(&mut hasher);
            b.revision().hash(&mut hasher);
        }
        _ => {}
    });
    hasher.finish().max(1)
}

pub(crate) fn has_scene_texture(element: &Element) -> bool {
    if let Some(math::projection::Plot::Scene(scene)) = element.layout.plot.as_deref()
        && scene.has_scene_textures()
    {
        return true;
    }
    element
        .geometry
        .children()
        .is_some_and(|children| children.iter().any(has_scene_texture))
}
