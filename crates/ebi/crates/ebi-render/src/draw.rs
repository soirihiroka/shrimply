use crate::{
    Recording, Renderer,
    geometry::{self, Mesh, Rect, corners, rect},
};
use ebi_core::{math::to_f64, *};
use ebi_data::media::Prepared;
use glam::{Affine2, Vec2 as Point};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Clip {
    pub inverse: Affine2,
    pub bounds: Rect,
    pub radius: f32,
}

impl Clip {
    pub(crate) fn contains(&self, point: Point) -> bool {
        let local = self.inverse.transform_point2(point);
        let min = Point::from_array(self.bounds.min.to_array());
        let max = Point::from_array(self.bounds.max.to_array());
        if !local.cmpge(min).all() || !local.cmple(max).all() {
            return false;
        }
        if self.radius == 0. {
            return true;
        }
        let inset = Point::splat(self.radius);
        local.distance_squared(local.clamp(min + inset, max - inset)) <= self.radius * self.radius
    }
}

pub(crate) struct Brush {
    pub stops: Vec<[f32; 5]>,
    pub axis: [f32; 3],
}

impl Brush {
    pub fn new(paint: &Paint, bounds: Rect) -> Result<Self, String> {
        let mut axis = [0.; 3];
        let stops = match paint {
            Paint::Solid(color) => vec![Self::stop(0.into(), color)?],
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
                axis = Self::linear_axis(start, end, Affine2::IDENTITY);
                stops
                    .iter()
                    .map(|stop| Self::stop(stop.offset, &stop.color))
                    .collect::<Result<_, _>>()?
            }
        };
        Ok(Self { stops, axis })
    }

    pub(crate) fn linear_axis(start: Point, end: Point, inverse: Affine2) -> [f32; 3] {
        let direction = end - start;
        let direction = direction
            .try_normalize()
            .map_or(Point::ZERO, |unit| unit / direction.length());
        [
            inverse.matrix2.x_axis.dot(direction),
            inverse.matrix2.y_axis.dot(direction),
            (inverse.translation - start).dot(direction),
        ]
    }

    fn stop(offset: Fraction, color: &Color) -> Result<[f32; 5], String> {
        let [r, g, b, a] = color.srgba()?;
        Ok([r, g, b, a, to_f64(offset)? as f32])
    }

    pub fn alpha(&self, point: Point) -> f32 {
        let t = point.x * self.axis[0] + point.y * self.axis[1] + self.axis[2];
        let upper = self.stops.partition_point(|stop| stop[4] <= t);
        let a = self.stops[upper.saturating_sub(1)];
        let b = self.stops[upper.min(self.stops.len() - 1)];
        if a[4] < b[4] {
            a[3] + (b[3] - a[3]) * ((t - a[4]) / (b[4] - a[4])).clamp(0., 1.)
        } else {
            a[3]
        }
    }
}

pub(crate) enum Image {
    Bitmap(Arc<ebi_core::math::texture::Texture>),
    Shader(Arc<ebi_core::math::texture::shader::Image>),
}

pub(crate) struct Primitive {
    pub mesh: Mesh,
    pub depth: Option<[f32; 3]>,
    pub face: Option<Arc<math::spatial::Face>>,
    pub normal: Option<[f32; 3]>,
    pub transform: Affine2,
    pub clips: Arc<Vec<Clip>>,
    pub brush: Brush,
    pub opacity: f32,
    pub image: Option<Image>,
    pub stroke_hit: bool,
    pub bounds: Rect,
    pub hit: Option<Arc<crate::Hit>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Region {
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

pub(crate) enum Command {
    Draw(Box<Primitive>),
    Layer {
        depth: bool,
        commands: Vec<Command>,
        opacity: f32,
        region: Region,
    },
    Replay(Arc<Recording>),
}

impl Command {
    fn pixel_bounds(&self) -> Rect {
        let (min, max) = match self {
            Self::Draw(draw) => {
                let mut vertices = draw
                    .mesh
                    .vertices
                    .iter()
                    .map(|&point| draw.transform.transform_point2(Point::from_array(point)));
                let first = vertices.next().expect("nonempty triangle mesh");
                vertices.fold((first, first), |(min, max), vertex| {
                    (min.min(vertex), max.max(vertex))
                })
            }
            Self::Layer { region, .. } => {
                let min = Point::new(region.origin[0] as f32, region.origin[1] as f32);
                (
                    min,
                    min + Point::new(region.size[0] as f32, region.size[1] as f32),
                )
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
                        + draw.mesh.vertices.capacity() * std::mem::size_of::<[f32; 2]>()
                        + draw.mesh.indices.capacity() * std::mem::size_of::<u32>()
                        + draw
                            .face
                            .as_ref()
                            .map_or(0, |face| std::mem::size_of_val(face.positions.as_slice()))
                        + draw.brush.stops.capacity() * std::mem::size_of::<[f32; 5]>()
                        + draw.clips.capacity() * std::mem::size_of::<Clip>()
                        + draw.image.as_ref().map_or(0, |image| match image {
                            Image::Bitmap(image) => image.pixels().len(),
                            Image::Shader(image) => image.kernel.bytes(),
                        })
                        + draw.hit.as_ref().map_or(0, |hit| {
                            hit.id.len() + hit.ancestors.iter().map(String::len).sum::<usize>()
                        })
                }
                Self::Layer { commands, .. } => commands.iter().map(Self::bytes).sum(),
                Self::Replay(recording) => recording.bytes(),
            }
    }
}

#[derive(Clone)]
pub(crate) struct Context {
    pub(crate) transform: Affine2,
    depth: Option<[f32; 3]>,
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
            normal: None,
            clips: Arc::default(),
            ancestors: Vec::new(),
            viewport: rect([0., 0., width as f32, height as f32]),
        })
    }

    pub(crate) fn clipped(&self, bounds: Rect) -> Self {
        self.clipped_rounded(bounds, 0.)
    }

    fn clipped_rounded(&self, bounds: Rect, radius: f32) -> Self {
        let mut context = self.clone();
        Arc::make_mut(&mut context.clips).push(Clip {
            inverse: self.transform.inverse(),
            bounds,
            radius: radius.min(bounds.width().min(bounds.height()) / 2.).max(0.),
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
            Geometry::Line { .. } => "Line",
            Geometry::Polyline { .. } => "Polyline",
            Geometry::Polygon { .. } => "Polygon",
            Geometry::Text { .. } => "Text",
            Geometry::Outline { .. } => "Outline",
            Geometry::Box { .. } => "Box",
            Geometry::Media { asset, .. } => match asset.kind {
                ebi_core::media::Kind::Bitmap => "Image",
                ebi_core::media::Kind::Svg => "SVG",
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

pub(crate) struct Drawing<'a> {
    pub renderer: &'a mut Renderer,
    pub work: usize,
    pub commands: Vec<Command>,
}

struct Shape<'a> {
    path: &'a lyon_path::Path,
    bounds: Rect,
    paint: &'a Paint,
    stroke: Option<f32>,
    opacity: f32,
}

impl<'a> Shape<'a> {
    const fn new(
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
            stroke,
            opacity,
        }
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
        let brush = Brush::new(shape.paint, shape.bounds)?;
        let draw = self.path_primitive(context, shape.bounds, brush, shape.opacity, hit);
        self.paint_path(
            context,
            shape.path,
            shape.stroke,
            lyon_path::FillRule::NonZero,
            draw,
        )
    }

    pub(crate) fn path_primitive(
        &self,
        context: &Context,
        bounds: Rect,
        brush: Brush,
        opacity: f32,
        hit: Option<Arc<crate::Hit>>,
    ) -> Primitive {
        Primitive {
            mesh: Mesh::new(),
            depth: context.depth,
            face: None,
            normal: context.normal,
            transform: context.transform,
            clips: context.clips.clone(),
            brush,
            opacity,
            image: None,
            stroke_hit: false,
            bounds,
            hit,
        }
    }

    pub(crate) fn paint_path(
        &mut self,
        context: &Context,
        path: &lyon_path::Path,
        stroke: Option<f32>,
        fill: lyon_path::FillRule,
        mut draw: Primitive,
    ) -> Result<(), String> {
        if draw.opacity <= 0. || draw.brush.stops.iter().all(|stop| stop[3] <= 0.) {
            return Ok(());
        }
        draw.stroke_hit = stroke.is_some();
        draw.mesh = geometry::tessellate(path, stroke, fill, context.tolerance(), &mut self.work)?;
        if !draw.mesh.indices.is_empty() {
            self.commands.push(Command::Draw(Box::new(draw)));
        }
        Ok(())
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
            self.charge(
                (size[0] as usize)
                    .saturating_mul(size[1] as usize)
                    .saturating_mul(if depth { 3 } else { 1 }),
            )?;
            let commands = self.commands.split_off(start);
            self.commands.push(Command::Layer {
                depth,
                commands,
                opacity,
                region: Region { origin, size },
            });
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
        if reveal.progress == 1.into()
            && element.stroke.is_none()
            && let Some(face) = &element.layout.spatial_face
            && let Geometry::Polygon { points } = element.geometry.as_ref()
        {
            let bounds = Rect::from_points(points.iter().map(|point| {
                lyon_path::math::point(point.values[0] as f32, point.values[1] as f32)
            }));
            if context.visible(bounds) {
                let brush = Brush::new(&element.fill, bounds)?;
                if brush.stops.iter().any(|stop| stop[3] > 0.) {
                    let mut draw = self.path_primitive(
                        context,
                        bounds,
                        brush,
                        opacity,
                        Some(context.hit(element, bounds)),
                    );
                    draw.mesh.vertices = points
                        .iter()
                        .map(|point| point.values.map(|p| p as f32))
                        .collect();
                    draw.mesh.indices = (1..points.len() as u32 - 1)
                        .flat_map(|i| [0, i, i + 1])
                        .collect();
                    self.charge(draw.mesh.indices.len())?;
                    draw.face = Some(face.clone());
                    self.commands.push(Command::Draw(Box::new(draw)));
                }
            }
            return Ok(());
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
        match element.geometry.as_ref() {
            Geometry::Line { width, .. } | Geometry::Polyline { width, .. } => {
                self.path(
                    context,
                    Shape::new(
                        bounds,
                        path,
                        &element.fill,
                        Some(to_f64(*width)? as f32),
                        opacity,
                    ),
                    Some(hit.clone()),
                )?;
            }
            _ if progress >= 1. => self.path(
                context,
                Shape::new(bounds, path, &element.fill, None, opacity),
                Some(hit.clone()),
            )?,
            _ => {
                let clipped = context.clipped(bounds);
                let mut fill = element.fill.clone();
                let layer_opacity = if let Paint::Solid(color) = &mut fill {
                    let alpha = to_f64(color.0[3])? as f32;
                    color.0[3] = 1.into();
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
        if let Some(stroke) = &element.stroke {
            self.path(
                context,
                Shape::new(
                    bounds,
                    path,
                    &stroke.paint,
                    Some(to_f64(stroke.width)? as f32),
                    opacity,
                ),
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
                ("black", Some(math::scroll::OUTLINE as f32), 0.35),
                ("light1", None, 0.20),
            ] {
                self.path(
                    context,
                    Shape {
                        path: &path,
                        bounds,
                        paint: &Color::parse(color)?.into(),
                        stroke,
                        opacity,
                    },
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
        if !context.visible(bounds) {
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
            Arc::new(Prepared::Shader(Arc::new(image)))
        } else {
            ebi_data::media::prepare(asset, ebi_data::Limits::default())?
        };
        let fitted = if *fit == media::Fit::Cover && kernel.is_none() {
            let source = match image.as_ref() {
                Prepared::Svg(tree) => [tree.size().width(), tree.size().height()],
                _ => [asset.width as f32, asset.height as f32],
            };
            let [width, height] =
                math::media::cover_size(source, [bounds.width(), bounds.height()]);
            rect([-width / 2., -height / 2., width / 2., height / 2.])
        } else {
            bounds
        };
        let content =
            if radius > 0. || fitted != bounds || matches!(image.as_ref(), Prepared::Svg(_)) {
                context.clipped_rounded(bounds, radius)
            } else {
                context.clone()
            };
        let draw = |drawing: &mut Self, opacity, hit| match image.as_ref() {
            Prepared::Bitmap(image) => {
                drawing.image(&content, Image::Bitmap(image.clone()), fitted, opacity, hit)
            }
            Prepared::Shader(image) => {
                drawing.image(&content, Image::Shader(image.clone()), fitted, opacity, hit)
            }
            Prepared::Svg(svg) => crate::svg::draw(drawing, &content, svg, fitted, opacity, hit),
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

    pub(crate) fn image(
        &mut self,
        context: &Context,
        image: Image,
        bounds: Rect,
        opacity: f32,
        hit: Arc<crate::Hit>,
    ) -> Result<(), String> {
        self.charge(6)?;
        self.commands.push(Command::Draw(Box::new(Primitive {
            mesh: Mesh {
                vertices: corners(bounds).map(|p| p.to_array()).to_vec(),
                indices: vec![0, 1, 2, 2, 3, 0],
            },
            depth: None,
            face: None,
            normal: None,
            transform: context.transform,
            clips: context.clips.clone(),
            brush: Brush::new(&Color::parse("white")?.into(), bounds)?,
            opacity,
            image: Some(image),
            stroke_hit: false,
            bounds,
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
                    if let Some(edit) = edit {
                        for fragment in &edit.fragments {
                            drawing.element(&local, fragment, reveal)?;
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
                        drawing.element(&local, cursor, reveal)?;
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
                self.layer(&local, opacity, |drawing| {
                    if matches!(element.geometry.as_ref(), Geometry::Box { .. })
                        && (!matches!(&element.fill, Paint::Solid(color) if color.0[3] == 0.into())
                            || element.stroke.is_some())
                    {
                        drawing.shape(&local, element, reveal, 1.)?;
                    }
                    let mut content = local.clone();
                    let round_code = matches!(element.geometry.as_ref(), Geometry::Code { .. })
                        && !element.corner_radius().is_zero();
                    let viewport = if element.layout.clips() || round_code {
                        let viewport = ebi_core::scrolling::viewport(element)?;
                        let bounds = rect(viewport.map(|value| value as f32));
                        let radius = to_f64(element.resolved_corner_radius()?)? as f32;
                        content = content.clipped_rounded(bounds, radius);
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
                    let spatial = matches!(
                        element.layout.plot.as_deref(),
                        Some(math::chart::projection::Plot::Scene(_))
                    );
                    drawing.group(&content, 1., spatial, |drawing| {
                        for child in children {
                            drawing.element(&content, child, reveal)?;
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
