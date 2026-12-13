use crate::{
    Recording, Renderer,
    geometry::{self, Mesh, Rect, corners, rect},
};
use ebi_core::{
    math::to_f64,
    paint::{LineCap, LineJoin, StrokeStyle},
    *,
};
use ebi_data::media::Prepared;
use ika::draw::{self, Corners, StrokeOptions};
use panko::{Affine2, Vec2 as Point};
use std::sync::Arc;

pub(crate) use ika::gpu::scene::Brush;
use ika::gpu::{
    canvas::{Canvas, DisplayList},
    scene::{self as render, Clip, Region},
};

pub(crate) fn brush_for_paint(
    paint: &Paint,
    bounds: Rect,
    to_paint: Affine2,
) -> Result<Brush, String> {
    let mut axis = [0.; 3];
    let stops = match paint {
        Paint::Solid(color) => vec![paint_stop(0.into(), color)?],
        Paint::LinearGradient { angle, stops } => {
            let endpoints = math::paint::gradient_endpoints(
                [
                    bounds.min.x.into(),
                    bounds.min.y.into(),
                    bounds.max.x.into(),
                    bounds.max.y.into(),
                ],
                *angle,
            )?;
            let [start, end] = endpoints.map(|p| Point::new(p[0] as f32, p[1] as f32));
            axis = Brush::linear_axis(start, end, to_paint);
            stops
                .iter()
                .map(|stop| paint_stop(stop.offset, &stop.color))
                .collect::<Result<_, _>>()?
        }
    };
    Ok(Brush::linear(stops, axis, render::Spread::Pad))
}

fn paint_stop(offset: Fraction, color: &Color) -> Result<[f32; 5], String> {
    let [r, g, b, a] = color.srgba()?;
    Ok([r, g, b, a, to_f64(offset)? as f32])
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

enum MediaImage {
    Raster(Image),
    Svg(Arc<ika::svg::Svg>),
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
        let scale = transform
            .matrix2
            .x_axis
            .length()
            .min(transform.matrix2.y_axis.length());
        let color = |value: &Color| value.srgba().map(panko::Color::from);
        Ok(Some(match material {
            Material::Glass {
                blur,
                refraction,
                tint,
            } if *blur == 0. && *refraction == 0. && tint.0.a == 0.into() => return Ok(None),
            Material::Paper { color, .. } | Material::Eggshell { color, .. }
                if color.0.a == 0.into() =>
            {
                return Ok(None);
            }
            Material::Hatches { color, width, .. } if color.0.a == 0.into() || *width == 0. => {
                return Ok(None);
            }
            Material::Marble {
                color,
                vein,
                contrast,
                ..
            } if color.0.a == 0.into() && (vein.0.a == 0.into() || *contrast == 0.) => {
                return Ok(None);
            }
            Material::Glass {
                blur,
                refraction,
                tint,
            } => Self::BuiltIn(
                Glass {
                    tint: color(tint)?,
                    blur: (blur * scale).min(128.),
                    refraction: (refraction * scale).min(128.),
                    corners: geometry::box_corners(element)?,
                }
                .material(),
            ),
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
                let surface = Paper {
                    color: color(base)?,
                    grain: *grain,
                    scale: *scale,
                    seed: match material {
                        Material::Paper { seed, .. } => *seed,
                        _ => 0.,
                    },
                };
                Self::BuiltIn(if matches!(material, Material::Paper { .. }) {
                    surface.material()
                } else {
                    Eggshell(surface).material()
                })
            }
            Material::Marble {
                color: base,
                vein,
                contrast,
                scale,
            } => Self::BuiltIn(
                Marble {
                    color: color(base)?,
                    vein: color(vein)?,
                    contrast: *contrast,
                    scale: *scale,
                }
                .material(),
            ),
            Material::Hatches {
                color: ink,
                density,
                angle,
                width,
                crosshatch,
                length,
                roughness,
            } => Self::BuiltIn(
                Hatches {
                    color: color(ink)?,
                    density: *density,
                    angle: angle.rem_euclid(360.).to_radians(),
                    width: *width,
                    cross: *crosshatch,
                    length: *length,
                    roughness: *roughness,
                }
                .material(),
            ),
            Material::Shader {
                source,
                inputs,
                backdrop,
                work,
            } => Self::Shader {
                source: source.clone(),
                inputs: *inputs,
                backdrop: *backdrop,
                work: *work,
            },
        }))
    }

    fn material(&self) -> render::Material<'_> {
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

pub(crate) struct Primitive {
    pub geometry: render::Geometry,
    pub face: Option<Arc<math::spatial::Face>>,
    pub stroke: Option<(Arc<math::spatial::Stroke>, f32)>,
    pub image: Option<Image>,
    surface: Option<Surface>,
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
        Box<(render::Geometry, math::mesh_shader::Mesh)>,
        Rect,
        Arc<crate::Hit>,
    ),
    Layer {
        depth: bool,
        commands: Vec<Command>,
        opacity: f32,
        region: Region,
        backdrop: bool,
        filter: Option<ika::compositing::PixelEffect>,
    },
    Replay(Arc<Recording>),
}

impl render::DrawCommand for Command {
    fn draw_command(&self) -> render::Command<'_, Self> {
        if let Self::Draw(draw) = self
            && let Some(surface) = &draw.surface
        {
            return render::Command::Material {
                geometry: &draw.geometry,
                material: surface.material(),
            };
        }
        match self {
            Self::Draw(draw) if let Some((stroke, width)) = &draw.stroke => {
                render::Command::Stroke {
                    geometry: &draw.geometry,
                    stroke: render::Stroke {
                        points: &stroke.points,
                        camera: stroke.camera,
                        width: *width,
                    },
                }
            }
            Self::Draw(draw) => render::Command::Draw {
                geometry: &draw.geometry,
                projection: draw.face.as_ref().map(|face| render::Projection {
                    positions: &face.positions,
                    normals: &face.normals,
                    zoom: face.zoom,
                    weight_z: face.weight_z,
                    clip_depth: face.clip_depth,
                }),
                image: draw.image.as_ref().map(|image| match image {
                    Image::Bitmap(image) => render::Image::Bitmap {
                        revision: image.revision(),
                        size: [image.width(), image.height()],
                        pixels: image.pixels(),
                        sampling: render::ImageSampling::Nearest,
                        premultiplied: false,
                    },
                    #[cfg(target_arch = "wasm32")]
                    Image::WebVideo {
                        frame,
                        depth: false,
                    } if let Some(texture) = frame.external_texture() => {
                        render::Image::ExternalVideo(texture, render::ImageSampling::Linear)
                    }
                    #[cfg(target_arch = "wasm32")]
                    Image::WebVideo { frame, .. } => match frame.data() {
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
                    Image::NativeVideo(video) => render::Image::Input(video.frame.id()),
                    Image::Shader(image) => render::Image::Shader {
                        identity: Arc::as_ptr(image) as usize,
                        shader: render::Shader {
                            wgsl: &image.kernel.wgsl,
                            inputs: &image.kernel.inputs,
                            size: image.size,
                            groups: math::texture::shader::workgroups(image.size),
                        },
                    },
                }),
            },
            Self::Layer {
                depth,
                commands,
                opacity,
                region,
                filter,
                ..
            } => render::Command::Layer {
                depth: *depth,
                commands,
                opacity: *opacity,
                region: *region,
                effect: filter.map_or(render::LayerEffect::Normal, render::LayerEffect::Pixel),
            },
            Self::Mesh(draw, ..) => {
                let (geometry, mesh) = draw.as_ref();
                render::Command::Mesh {
                    geometry,
                    mesh: render::ProgrammableMesh {
                        projection: render::Projection {
                            positions: &mesh.vertices,
                            normals: &mesh.normals,
                            zoom: mesh.zoom,
                            weight_z: mesh.weight_z,
                            clip_depth: mesh.clip_depth,
                        },
                        indices: &mesh.indices,
                        camera: mesh.camera,
                        opaque: mesh.opaque,
                        vertex: mesh.vertex.as_deref().map(mesh_program),
                        fragment: mesh.fragment.as_deref().map(mesh_program),
                        textures: mesh
                            .fragment
                            .iter()
                            .flat_map(|shader| shader.textures.iter())
                            .map(|texture| render::MeshTexture {
                                revision: texture.revision(),
                                size: [texture.width(), texture.height()],
                                pixels: texture.linear_pixels().map_or(
                                    render::MeshPixels::Srgb8(texture.pixels()),
                                    render::MeshPixels::Linear16,
                                ),
                            })
                            .collect(),
                        generator: mesh.generator.as_deref().map(|generator| {
                            render::MeshGenerator {
                                counts: [generator.vertex_count, generator.triangle_count],
                                vertices: mesh_program(&generator.vertices),
                                triangles: mesh_program(&generator.triangles),
                            }
                        }),
                    },
                }
            }
            Self::Replay(recording) => render::Command::Replay(&recording.commands),
            Self::Canvas { list, .. } => render::Command::Canvas(list),
        }
    }

    fn reads_backdrop(&self) -> bool {
        match self {
            Self::Draw(draw) => draw
                .surface
                .as_ref()
                .is_some_and(|surface| surface.material().backdrop.is_some()),
            Self::Layer { backdrop, .. } => *backdrop,
            Self::Replay(recording) => recording.backdrop,
            Self::Mesh(..) => false,
            Self::Canvas { list, .. } => list.reads_backdrop(),
        }
    }
}

fn mesh_program(program: &math::mesh_shader::Program) -> render::MeshShader<'_> {
    render::MeshShader {
        source: &program.source,
        words: &program.words,
    }
}

fn raster_extent(bounds: Rect) -> [usize; 2] {
    (bounds.max.ceil() - bounds.min.floor())
        .to_array()
        .map(|side| side as usize)
}

fn raster_area(bounds: Rect) -> usize {
    let [width, height] = raster_extent(bounds);
    width.saturating_mul(height)
}

fn mesh_fragment_work(viewport: Rect, instructions: usize) -> usize {
    // Charge raster coverage separately from parallel fragment work.
    let group = math::texture::shader::WORKGROUP as usize;
    let [width, height] = raster_extent(viewport);
    let pixels = width.saturating_mul(height);
    let groups = width
        .div_ceil(2 * group)
        .saturating_mul(height.div_ceil(group));
    pixels.saturating_add(groups.saturating_mul(instructions))
}

fn mesh_compute_work(items: usize, instructions: usize) -> usize {
    // Charge shader work per parallel group and still count each output item.
    let group = math::texture::shader::WORKGROUP.pow(2) as usize;
    items.saturating_add(items.div_ceil(group).saturating_mul(instructions))
}

impl Command {
    fn pixel_bounds(&self) -> Rect {
        let (min, max) = match self {
            Self::Mesh(_, bounds, _) => return *bounds,
            Self::Draw(draw) => {
                let bounds;
                let vertices = if draw.stroke.is_some() {
                    bounds = corners(draw.geometry.bounds).map(|point| point.to_array());
                    bounds.as_slice()
                } else {
                    &draw.geometry.mesh.vertices
                };
                let mut vertices = vertices.iter().map(|&point| {
                    draw.geometry
                        .transform
                        .transform_point2(Point::from_array(point))
                });
                let first = vertices.next().expect("nonempty triangle mesh");
                vertices.fold((first, first), |(min, max), vertex| {
                    (min.min(vertex), max.max(vertex))
                })
            }
            Self::Layer { region, .. } => region_rect_corners(*region),
            Self::Canvas { list, .. } => {
                region_rect_corners(list.bounds().expect("visible canvas"))
            }
            Self::Replay(recording) => (
                Point::ZERO,
                Point::new(recording.width as f32, recording.height as f32),
            ),
        };
        rect([min.x, min.y, max.x, max.y])
    }

    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + match self {
                Self::Draw(draw) => {
                    std::mem::size_of::<Primitive>()
                        + draw.geometry.retained_bytes()
                        + draw.face.as_ref().map_or(0, |face| {
                            std::mem::size_of_val(face.positions.as_slice())
                                + std::mem::size_of_val(face.normals.as_slice())
                        })
                        + draw.stroke.as_ref().map_or(0, |(stroke, _)| {
                            std::mem::size_of_val(stroke.as_ref())
                                + std::mem::size_of_val(stroke.points.as_slice())
                        })
                        + draw.image.as_ref().map_or(0, |image| match image {
                            Image::Bitmap(image) => image.retained_bytes(),
                            Image::Shader(image) => image.kernel.bytes(),
                            #[cfg(target_arch = "wasm32")]
                            Image::WebVideo { .. } => 0,
                            #[cfg(not(target_arch = "wasm32"))]
                            Image::NativeVideo(_) => 0,
                        })
                        + match &draw.surface {
                            Some(Surface::Shader { source, .. }) => source.len(),
                            _ => 0,
                        }
                        + draw.hit.as_ref().map_or(0, |hit| hit.bytes())
                }
                Self::Mesh(draw, _, hit) => {
                    let (geometry, mesh) = draw.as_ref();
                    hit.bytes()
                        + geometry.retained_bytes()
                        + std::mem::size_of_val(mesh.vertices.as_slice())
                        + std::mem::size_of_val(mesh.normals.as_slice())
                        + std::mem::size_of_val(mesh.indices.as_slice())
                        + [mesh.vertex.as_deref(), mesh.fragment.as_deref()]
                            .into_iter()
                            .flatten()
                            .map(math::mesh_shader::Program::bytes)
                            .sum::<usize>()
                        + mesh.generator.as_ref().map_or(0, |generator| {
                            generator.vertices.bytes() + generator.triangles.bytes()
                        })
                }
                Self::Canvas { list, hit } => list.bytes() + hit.bytes(),
                Self::Layer { commands, .. } => commands.iter().map(Self::bytes).sum(),
                Self::Replay(recording) => recording.bytes(),
            }
    }
}

fn region_rect_corners(region: Region) -> (Point, Point) {
    let min = Point::from_array(region.origin.map(|side| side as f32));
    (
        min,
        min + Point::from_array(region.size.map(|side| side as f32)),
    )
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
    pub(crate) fn new(
        width: u32,
        height: u32,
        logical_width: Fraction,
        logical_height: Fraction,
    ) -> Result<Self, String> {
        let logical_width = to_f64(logical_width)? as f32;
        let logical_height = to_f64(logical_height)? as f32;
        let transform = Affine2::from_scale(Point::new(
            width as f32 / logical_width,
            height as f32 / logical_height,
        ));
        if !transform.is_finite() || logical_width <= 0. || logical_height <= 0. {
            return Err("logical viewport must have positive finite dimensions".into());
        }
        Ok(Self {
            transform,
            depth: None,
            in_depth_group: false,
            normal: None,
            clips: Arc::default(),
            ancestors: Vec::new(),
            viewport: rect([0., 0., width as f32, height as f32]),
        })
    }

    pub(crate) fn clipped(&self, bounds: Rect) -> Self {
        self.clipped_box(bounds, Corners::Round(0.))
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
        let visible = |transform: Affine2, clip: Rect| {
            let points = corners(bounds)
                .map(|p| transform.transform_point2(Point::from_array(p.to_array())));
            let min = points.iter().copied().reduce(Point::min).unwrap();
            let max = points.iter().copied().reduce(Point::max).unwrap();
            max.x >= clip.min.x && max.y >= clip.min.y && min.x <= clip.max.x && min.y <= clip.max.y
        };
        visible(self.transform, self.viewport)
            && self
                .clips
                .iter()
                .all(|clip| visible(clip.inverse * self.transform, clip.bounds))
    }

    fn tolerance(&self) -> f32 {
        // A quarter pixel at the current scale, with a floor to bound curve subdivision.
        let scale = self
            .transform
            .matrix2
            .x_axis
            .length()
            .max(self.transform.matrix2.y_axis.length());
        (0.25 / scale).clamp(0.001, 0.25)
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
            Geometry::Media { asset, .. } => match (asset.kind, asset.source()) {
                (_, media::Source::Icon(_)) => "Icon",
                (media::Kind::Bitmap, _) => "Image",
                (media::Kind::Svg, _) => "SVG",
                (media::Kind::Video, _) => "Video",
            },
            Geometry::Code { .. } => "Code",
        };
        Arc::new(crate::Hit {
            id: element.id.clone(),
            kind,
            ancestors: self.ancestors.clone(),
            quad: corners(bounds).map(|p| {
                self.transform
                    .transform_point2(Point::from_array(p.to_array()))
                    .to_array()
            }),
        })
    }
}

/// Keep the last chart marker tessellation across frames and markers. Both the
/// retained mesh and the per-draw rendering work are bounded.
pub(crate) struct MarkerMesh {
    radius: Fraction,
    tolerance: f32,
    mesh: Mesh,
    work: usize,
}

pub(crate) struct Drawing<'a> {
    pub renderer: &'a mut Renderer,
    pub work: usize,
    pub commands: Vec<Command>,
    pub video: Option<crate::video::SampleTime>,
}

struct Shape<'a> {
    path: &'a lyon_path::Path,
    bounds: Rect,
    paint: &'a Paint,
    stroke: Option<StrokeOptions>,
    opacity: f32,
    marker_radius: Option<Fraction>,
}

impl<'a> Shape<'a> {
    fn new(
        bounds: Rect,
        path: &'a lyon_path::Path,
        paint: &'a Paint,
        stroke: Option<f32>,
        opacity: f32,
    ) -> Self {
        Self {
            bounds,
            path,
            paint,
            stroke: stroke.map(draw::stroke_options),
            opacity,
            marker_radius: None,
        }
    }

    fn with_stroke_style(mut self, style: StrokeStyle) -> Self {
        if let Some(stroke) = self.stroke {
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
            self.stroke = Some(stroke.with_line_cap(cap).with_line_join(join));
        }
        self
    }
}

impl Drawing<'_> {
    fn charge(&mut self, work: usize) -> Result<(), String> {
        self.work = self
            .work
            .checked_sub(work)
            .ok_or("render work budget exceeded")?;
        Ok(())
    }

    fn path(
        &mut self,
        context: &Context,
        shape: Shape<'_>,
        hit: Option<Arc<crate::Hit>>,
    ) -> Result<(), String> {
        let brush = brush_for_paint(shape.paint, shape.bounds, Affine2::IDENTITY)?;
        let draw = self.path_primitive(context, shape.bounds, brush, shape.opacity, hit);
        self.paint_path(
            context,
            shape.path,
            shape.stroke,
            lyon_path::FillRule::NonZero,
            draw,
            shape.marker_radius,
        )
    }

    fn path_primitive(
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
                depth: context.depth,
                normal: context.normal,
                transform: context.transform,
                clips: context.clips.clone(),
                brush,
                opacity,
                bounds,
            },
            face: None,
            stroke: None,
            image: None,
            surface: None,
            stroke_hit: false,
            hit,
        }
    }

    fn paint_path(
        &mut self,
        context: &Context,
        path: &lyon_path::Path,
        stroke: Option<StrokeOptions>,
        fill: lyon_path::FillRule,
        mut draw: Primitive,
        marker_radius: Option<Fraction>,
    ) -> Result<(), String> {
        if draw.geometry.opacity <= 0. || draw.geometry.brush.stops.iter().all(|stop| stop[3] <= 0.)
        {
            return Ok(());
        }
        draw.stroke_hit = stroke.is_some();
        let tolerance = context.tolerance();
        let mesh = if let Some(cached) = self.renderer.marker_mesh.as_ref().filter(|cached| {
            marker_radius == Some(cached.radius)
                && cached.tolerance.to_bits() == tolerance.to_bits()
        }) {
            self.work = self
                .work
                .checked_sub(cached.work)
                .ok_or("path rendering exceeds render work budget")?;
            cached.mesh.clone()
        } else {
            let before = self.work;
            let mesh = draw::tessellate_path(path, stroke, fill, tolerance, &mut self.work)?;
            if let Some(radius) = marker_radius {
                let bytes = mesh.vertices.capacity() * std::mem::size_of::<[f32; 2]>()
                    + mesh.indices.capacity() * std::mem::size_of::<u32>();
                if bytes <= 64 * 1024 {
                    self.renderer.marker_mesh = Some(MarkerMesh {
                        radius,
                        tolerance,
                        mesh: mesh.clone(),
                        work: before - self.work,
                    });
                }
            }
            mesh
        };
        draw.geometry.mesh = mesh.into();
        if !draw.geometry.mesh.indices.is_empty() {
            let work = draw
                .surface
                .as_ref()
                .map(|surface| (surface.work(), surface.material().backdrop.is_some()));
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
        }
        Ok(())
    }

    fn paint_surface(
        &mut self,
        context: &Context,
        shape: &Shape<'_>,
        surface: Surface,
        hit: Arc<crate::Hit>,
    ) -> Result<(), String> {
        let brush = Brush::solid(panko::Color::BLACK);
        let mut draw = self.path_primitive(context, shape.bounds, brush, shape.opacity, Some(hit));
        draw.surface = Some(surface);
        self.paint_path(
            context,
            shape.path,
            None,
            lyon_path::FillRule::NonZero,
            draw,
            None,
        )
    }

    pub(crate) fn background(
        &mut self,
        context: &Context,
        bounds: Rect,
        color: &Color,
    ) -> Result<(), String> {
        self.path(
            context,
            Shape {
                path: &geometry::rounded_rect(bounds, 0.),
                bounds,
                paint: &Paint::Solid(color.clone()),
                stroke: None,
                opacity: 1.,
                marker_radius: None,
            },
            None,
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
        if let Some(bounds) = self.commands[start..]
            .iter()
            .map(Command::pixel_bounds)
            .reduce(|a, b| a.union(&b))
        {
            let Some(bounds) = bounds.intersection(&context.viewport) else {
                self.commands.truncate(start);
                return Ok(());
            };
            let origin = bounds.min.to_array().map(|value| value.floor() as u32);
            let end = bounds.max.to_array().map(|value| value.ceil() as u32);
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
                filter,
            });
        }
        Ok(())
    }

    fn programmable_meshes(
        &mut self,
        context: &Context,
        element: &Element,
        scene: &math::projection::Scene,
    ) -> Result<(), String> {
        let viewport = context.viewport;
        let viewport = context.clips.iter().try_fold(viewport, |bounds, clip| {
            let inverse = clip.inverse.inverse();
            let corners = corners(clip.bounds)
                .map(|point| inverse.transform_point2(Point::from_array(point.to_array())));
            let min = corners
                .into_iter()
                .reduce(Point::min)
                .expect("four corners");
            let max = corners
                .into_iter()
                .reduce(Point::max)
                .expect("four corners");
            bounds.intersection(&rect([min.x, min.y, max.x, max.y]))
        });
        let Some(viewport) = viewport else {
            return Ok(());
        };
        let [x, y, width, height] = ebi_core::scrolling::viewport(element)?;
        let mut context = context.clone();
        context.ancestors.pop();
        let hit = context.hit(
            element,
            rect([x, y, width, height].map(|value| value as f32)),
        );
        context.transform *=
            Affine2::from_translation(Point::new(width as f32 * 0.5, height as f32 * 0.5));
        for mesh in scene.shader_meshes()? {
            let vertex_work = mesh.vertex.as_ref().map_or(1, |shader| shader.work(0));
            let varying_text = mesh.vertex.as_ref().map_or(0, |shader| shader.text[1]);
            let fragment_work = mesh
                .fragment
                .as_ref()
                .map_or(1, |shader| shader.work(varying_text));
            let vertices = mesh
                .generator
                .as_ref()
                .map_or(mesh.vertices.len(), |generator| {
                    generator.vertex_count as usize
                });
            let generation = mesh.generator.as_ref().map_or(0, |generator| {
                mesh_compute_work(generator.vertex_count as usize, generator.vertices.work(0))
                    .saturating_add(mesh_compute_work(
                        generator.triangle_count as usize,
                        generator.triangles.work(0),
                    ))
            });
            let work = mesh_compute_work(vertices, vertex_work)
                .saturating_add(mesh_fragment_work(viewport, fragment_work))
                .saturating_add(generation);
            let remaining = self.work;
            self.charge(work).map_err(|error| {
                format!("{error} (mesh needs {work} units with {remaining} remaining)")
            })?;
            if mesh.fragment.is_none() && !matches!(mesh.fill, Paint::Solid(_)) {
                return Err(
                    "a programmable mesh requires a solid fill or a fragment function".into(),
                );
            }
            let bounds = rect([0., 0., 1., 1.]);
            let brush = brush_for_paint(&mesh.fill, bounds, Affine2::IDENTITY)?;
            let mut geometry = self
                .path_primitive(&context, bounds, brush, 1., None)
                .geometry;
            geometry.normal = mesh.lit.then_some([0.; 3]);
            self.commands.push(Command::Mesh(
                Box::new((geometry, mesh)),
                viewport,
                hit.clone(),
            ));
        }
        Ok(())
    }

    fn shape(
        &mut self,
        context: &Context,
        element: &Element,
        reveal: Reveal,
        opacity: f32,
    ) -> Result<(), String> {
        if let Some(depths) = &element.layout.spatial_path
            && let Geometry::Polyline { points, width } = element.geometry.as_ref()
        {
            let width = to_f64(*width)? as f32;
            let bounds = Rect::from_points(points.iter().map(|point| {
                lyon_path::math::point(point.values[0] as f32, point.values[1] as f32)
            }))
            .inflate(width / 2., width / 2.);
            if context.visible(bounds) {
                let brush = brush_for_paint(&element.fill, bounds, Affine2::IDENTITY)?;
                if brush.stops.iter().any(|stop| stop[3] > 0.) {
                    let mut draw = self.path_primitive(
                        context,
                        bounds,
                        brush,
                        opacity,
                        Some(context.hit(element, bounds)),
                    );
                    if let Some(stroke) = &element.layout.spatial_stroke
                        && reveal.progress == 1.into()
                        && width.is_finite()
                        && width > 0.
                        && draw.geometry.supports_retained_stroke()
                    {
                        self.charge(
                            stroke
                                .points
                                .len()
                                .saturating_mul(render::Stroke::VERTICES_PER_POINT as usize),
                        )?;
                        draw.stroke = Some((stroke.clone(), width));
                        self.commands.push(Command::Draw(Box::new(draw)));
                        return Ok(());
                    }
                    let points: Vec<_> = points
                        .iter()
                        .zip(depths.iter())
                        .map(|(point, &z)| [point.values[0] as f32, point.values[1] as f32, z])
                        .collect();
                    let mesh = ika::draw::depth_stroke(
                        &points,
                        width,
                        to_f64(reveal.progress)? as f32,
                        context.tolerance(),
                        &mut self.work,
                    )?;
                    if !mesh.indices.is_empty() {
                        draw.geometry.mesh = Arc::new(Mesh {
                            vertices: mesh.vertices.iter().map(|&[x, y, _]| [x, y]).collect(),
                            indices: mesh.indices,
                        });
                        draw.stroke_hit = true;
                        draw.face = Some(Arc::new(math::spatial::Face {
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
                        self.commands.push(Command::Draw(Box::new(draw)));
                    }
                }
            }
            return Ok(());
        }
        if reveal.progress == 1.into()
            && element.stroke.is_none()
            && let Some(face) = &element.layout.spatial_face
            && let Geometry::Polygon { points } = element.geometry.as_ref()
        {
            let bounds = Rect::from_points(points.iter().map(|point| {
                lyon_path::math::point(point.values[0] as f32, point.values[1] as f32)
            }));
            if context.visible(bounds) {
                let brush = brush_for_paint(&element.fill, bounds, Affine2::IDENTITY)?;
                if brush.stops.iter().any(|stop| stop[3] > 0.) {
                    let mut draw = self.path_primitive(
                        context,
                        bounds,
                        brush,
                        opacity,
                        Some(context.hit(element, bounds)),
                    );
                    draw.geometry.mesh = Arc::new(Mesh {
                        vertices: points
                            .iter()
                            .map(|point| point.values.map(|p| p as f32))
                            .collect(),
                        indices: (1..points.len() as u32 - 1)
                            .flat_map(|i| [0, i, i + 1])
                            .collect(),
                    });
                    self.charge(draw.geometry.mesh.indices.len())?;
                    draw.face = Some(face.clone());
                    self.commands.push(Command::Draw(Box::new(draw)));
                }
            }
            return Ok(());
        }
        // Camera motion changes these shafts every frame. Their exact mesh is
        // a rectangle, so there is no path cache key or tessellation to build.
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
            let bounds = Rect::from_points([a, b].map(|p| lyon_path::math::point(p.x, p.y)));
            let width = to_f64(*width)? as f32;
            if let Some(mesh) = ika::draw::segment_stroke(a, b, width) {
                if opacity > 0. && context.visible(bounds.inflate(width * 0.5, width * 0.5)) {
                    let brush = brush_for_paint(&element.fill, bounds, Affine2::IDENTITY)?;
                    if brush.stops.iter().any(|stop| stop[3] > 0.) {
                        self.charge(mesh.indices.len().saturating_add(2))?;
                        let mut draw = self.path_primitive(
                            context,
                            bounds,
                            brush,
                            opacity,
                            Some(context.hit(element, bounds)),
                        );
                        draw.geometry.mesh = mesh.into();
                        draw.stroke_hit = true;
                        self.commands.push(Command::Draw(Box::new(draw)));
                    }
                }
                return Ok(());
            }
        }
        let prepared = geometry::prepared_path(element, self.renderer)?;
        let bounds = prepared.bounds;
        let hit = context.hit(element, bounds);
        let progress = to_f64(reveal.progress)? as f32;
        let tolerance = context.tolerance();
        let contours = if progress < 1. {
            Some(geometry::Contours::new(
                &prepared.path,
                tolerance,
                &mut self.work,
            )?)
        } else {
            None
        };
        let partial = contours
            .as_ref()
            .and_then(|contours| contours.partial(progress));
        let path = partial.as_ref().unwrap_or(&prepared.path);
        let (background, foreground) = match element.layout.material.as_deref() {
            Some(material) => match Surface::new(material, element, context.transform)? {
                Some(surface) if surface.material().backdrop.is_some() => (Some(surface), None),
                surface => (None, surface),
            },
            None => (None, None),
        };
        let surface_shape = Shape::new(bounds, path, &element.fill, None, opacity);
        if let Some(surface) = background {
            self.paint_surface(context, &surface_shape, surface, hit.clone())?;
        }
        match element.geometry.stroke_width() {
            Some(width) => {
                self.path(
                    context,
                    Shape::new(
                        bounds,
                        path,
                        &element.fill,
                        Some(to_f64(width)? as f32),
                        opacity,
                    )
                    .with_stroke_style(element.layout.stroke_style),
                    Some(hit.clone()),
                )?;
            }
            None if progress >= 1. => {
                let mut shape = Shape::new(bounds, path, &element.fill, None, opacity);
                if element.layout.projected_anchor
                    && let Geometry::Circle { radius } = element.geometry.as_ref()
                {
                    shape.marker_radius = Some(*radius);
                }
                self.path(context, shape, Some(hit.clone()))?;
            }
            _ => {
                let clipped = context.clipped(bounds);
                let mut fill = element.fill.clone();
                let layer_opacity = if let Paint::Solid(color) = &mut fill {
                    let alpha = to_f64(color.0.a)? as f32;
                    color.0.a = 1.into();
                    alpha * opacity
                } else {
                    opacity
                };
                if layer_opacity > 0. {
                    let draw = |drawing: &mut Self, alpha| {
                        let (fill_path, trace_path, fill_opacity) = match reveal.kind {
                            RevealKind::Create => (path, None, 1.),
                            RevealKind::Write => (
                                &prepared.path,
                                contours
                                    .as_ref()
                                    .and_then(|contours| contours.partial(progress * 2.)),
                                (progress * 2. - 1.).clamp(0., 1.),
                            ),
                        };
                        drawing.path(
                            &clipped,
                            Shape::new(bounds, fill_path, &fill, None, alpha * fill_opacity),
                            Some(hit.clone()),
                        )?;
                        let trace = trace_path.as_ref().unwrap_or(match reveal.kind {
                            RevealKind::Create => path,
                            RevealKind::Write => &prepared.path,
                        });
                        let opacity = if reveal.kind == RevealKind::Create {
                            1.
                        } else {
                            1. - fill_opacity
                        };
                        drawing.path(
                            &clipped,
                            Shape::new(bounds, trace, &fill, Some(1.), alpha * opacity),
                            Some(hit.clone()),
                        )
                    };
                    if context.depth.is_some() {
                        draw(self, layer_opacity)?;
                    } else {
                        self.layer(&clipped, layer_opacity, |drawing| draw(drawing, 1.))?;
                    }
                }
            }
        }
        if let Some(surface) = foreground {
            self.paint_surface(context, &surface_shape, surface, hit.clone())?;
        }
        if let Some(ripple) = &element.layout.ripple
            && ripple.tint.0.a != 0.into()
        {
            let surface = render::materials::Ripple {
                tint: panko::Color::from(ripple.tint.srgba()?),
                origin: [
                    to_f64(ripple.origin[0])? as f32,
                    to_f64(ripple.origin[1])? as f32,
                ],
                progress: to_f64(ripple.phase)? as f32,
                elapsed_ms: (to_f64(ripple.elapsed)? * 1000.) as f32,
                grain: to_f64(ripple.grain)? as f32,
            }
            .material();
            self.paint_surface(
                context,
                &surface_shape,
                Surface::BuiltIn(surface),
                hit.clone(),
            )?;
        }
        if let Some(stroke) = &element.stroke {
            self.path(
                context,
                Shape::new(
                    bounds,
                    path,
                    &stroke.paint,
                    Some(to_f64(stroke.width)? as f32),
                    opacity,
                )
                .with_stroke_style(element.layout.stroke_style),
                Some(hit),
            )?;
        }
        Ok(())
    }

    fn scrollbars(
        &mut self,
        context: &Context,
        element: &Element,
        viewport: [f64; 4],
    ) -> Result<(), String> {
        for bar in math::scroll::bars(
            viewport,
            element.layout.scroll_range,
            element
                .layout
                .scroll
                .map_or([0.; 2], |offset| offset.values),
            [element.layout.overflow_x, element.layout.overflow_y],
        ) {
            let bounds = rect(bar.thumb.map(|value| value as f32));
            let path = geometry::rounded_rect(bounds, math::scroll::THICKNESS as f32 / 2.);
            let hit = context.hit(element, rect(viewport.map(|value| value as f32)));
            for (color, stroke, opacity) in [
                (
                    "black",
                    Some(math::scroll::OUTLINE as f32),
                    math::scroll::OUTLINE_ALPHA,
                ),
                ("light1", None, math::scroll::THUMB_ALPHA),
            ] {
                self.path(
                    context,
                    Shape::new(bounds, &path, &Color::parse(color)?.into(), stroke, opacity),
                    Some(hit.clone()),
                )?;
            }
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
        } = element.geometry.as_ref()
        else {
            unreachable!("image geometry")
        };
        let half_width = to_f64(*width)? as f32 / 2.;
        let half_height = to_f64(*height)? as f32 / 2.;
        let bounds = rect([-half_width, -half_height, half_width, half_height]);
        if half_width <= 0. || half_height <= 0. || !context.visible(bounds) {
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
            let transform = context.transform.matrix2;
            let size = [
                bounds.width() * transform.x_axis.length(),
                bounds.height() * transform.y_axis.length(),
            ]
            .map(|length| length.round().max(1.) as u32);
            let image = kernel.image(size)?;
            self.charge(image.work())?;
            MediaImage::Raster(Image::Shader(Arc::new(image)))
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
                _ => [asset.width as f32, asset.height as f32],
            };
            let [width, height] =
                math::media::fit_size(*fit, source, [bounds.width(), bounds.height()]);
            rect([-width / 2., -height / 2., width / 2., height / 2.])
        } else {
            bounds
        };
        let content = if radius > 0. || fitted != bounds || matches!(&image, MediaImage::Svg(_)) {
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
                matches!(asset.source(), media::Source::Icon(_)).then_some(&element.fill),
            ),
        };
        let Some(stroke) = &element.stroke else {
            return draw(self, opacity, hit);
        };
        self.layer(&context, opacity, |drawing| {
            draw(drawing, 1., hit.clone())?;
            drawing.path(
                &context,
                Shape::new(
                    bounds,
                    &geometry::rounded_rect(bounds, radius),
                    &stroke.paint,
                    Some(to_f64(stroke.width)? as f32),
                    1.,
                ),
                Some(hit),
            )
        })
    }

    fn svg(
        &mut self,
        context: &Context,
        svg: &ika::svg::Svg,
        bounds: Rect,
        mut opacity: f32,
        hit: Arc<crate::Hit>,
        fill: Option<&Paint>,
    ) -> Result<(), String> {
        let brush = match fill {
            Some(Paint::Solid(color)) => {
                let [r, g, b, a] = color.srgba()?;
                opacity *= a;
                Some(Brush::solid(panko::Color::from_rgb(r, g, b)))
            }
            Some(fill) => {
                let [width, height] = svg.size();
                Some(brush_for_paint(
                    fill,
                    rect([0., 0., width, height]),
                    Affine2::IDENTITY,
                )?)
            }
            None => None,
        };
        if opacity <= 0. {
            return Ok(());
        }
        let size = [
            context.viewport.max.x.ceil() as u32,
            context.viewport.max.y.ceil() as u32,
        ];
        let canvas = Canvas::for_scene(size, context.transform, context.clips.clone(), self.work);
        canvas.set_depth_plane(context.depth, context.normal);
        svg.draw_with_brush(&canvas, bounds, opacity, brush.as_ref())?;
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
            let size = Point::new(bounds.width(), bounds.height());
            let (orientation, size) = math::media::orient_video(rotation, size)?;
            let half = size * 0.5;
            let placement = Affine2::from_translation(center) * orientation;
            let inverse = placement.inverse();
            let a = inverse.transform_point2(Point::from_array(visible.min.to_array()));
            let b = inverse.transform_point2(Point::from_array(visible.max.to_array()));
            let min = a.min(b);
            let max = a.max(b);
            (
                rect([-half.x, -half.y, half.x, half.y]),
                rect([min.x, min.y, max.x, max.y]),
                context.transform * placement,
            )
        };
        let quad = if visible.contains_box(&bounds) {
            bounds
        } else {
            // Leave room for sample coverage at the shader-clipped edge.
            let inverse = transform.inverse().matrix2;
            let padding = (inverse.x_axis.abs() + inverse.y_axis.abs()) * 0.5;
            let Some(quad) = bounds.intersection(&visible.inflate(padding.x, padding.y)) else {
                return Ok(());
            };
            quad
        };
        self.charge(6)?;
        self.commands.push(Command::Draw(Box::new(Primitive {
            geometry: render::Geometry {
                mesh: Arc::new(Mesh {
                    // Keep the fitted bounds for UVs, but rasterize only the visible quad.
                    vertices: corners(quad).map(|p| p.to_array()).to_vec(),
                    indices: vec![0, 1, 2, 2, 3, 0],
                }),
                depth: None,
                normal: None,
                transform,
                clips: context.clips.clone(),
                brush: Brush::solid(panko::Color::WHITE),
                opacity,
                bounds,
            },
            face: None,
            stroke: None,
            image: Some(image),
            surface: None,
            stroke_hit: false,
            hit: Some(hit),
        })));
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
                            .map(|stroke| to_f64(stroke.width))
                            .transpose()?
                            .unwrap_or(0.) as f32
                            / 2.
                            + 1.;
                        let bounds = rect([
                            bounds.min.values[0] as f32 - border,
                            bounds.min.values[1] as f32 - border,
                            bounds.max.values[0] as f32 + border,
                            bounds.max.values[1] as f32 + border,
                        ]);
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
                        let bounds = rect(viewport.map(|value| value as f32));
                        content = content.clipped_box(bounds, geometry::box_corners(element)?);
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
