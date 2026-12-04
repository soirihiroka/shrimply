use std::{cell::RefCell, rc::Rc};

use ika::draw::{self, FillRule, Path, StrokeOptions};
use ika::gpu::{
    canvas::{AlphaPattern, Canvas as IkaCanvas},
    scene::{Brush, LayerEffect},
};
use panko::{Affine2, Color, Vec2};
use panko_geometry::MorphFillType;
use skia_safe::{Canvas, PathFillType, PathVerb, Point};

use crate::generated::{self, GeneratedVisual, VectorOperation};
use shrimply_project_document::project::CanvasSize;

#[derive(Clone)]
pub struct MorphPaintLayer {
    color: Color,
    offset: Vec2,
    fill: bool,
    stroke: f32,
    blur: f32,
    effects: Vec<LayerEffect>,
    pub pattern: Option<AlphaPattern>,
}

impl MorphPaintLayer {
    pub fn fill(color: Color) -> Self {
        Self {
            color,
            offset: Vec2::ZERO,
            fill: true,
            stroke: 0.,
            blur: 0.,
            effects: Vec::new(),
            pattern: None,
        }
    }

    pub fn stroke(color: Color, width: f32) -> Self {
        Self {
            fill: false,
            stroke: width,
            ..Self::fill(color)
        }
    }

    pub fn shadow(color: Color, offset: Vec2, width: f32, blur: f32) -> Self {
        Self {
            offset,
            stroke: width,
            blur,
            ..Self::fill(color)
        }
    }
}

#[derive(Clone)]
pub struct MorphObject {
    pub path: panko_geometry::MorphPath,
    pub appearance: Vec<MorphPaintLayer>,
}

#[derive(Clone)]
pub struct MorphScene {
    pub objects: Vec<MorphObject>,
    pub evaluation: shrimply_project_evaluation::VisualEvaluation,
    pub canvas_size: shrimply_project_document::project::CanvasSize,
}

pub struct PreparedVectorMorph {
    source: MorphScene,
    target: MorphScene,
    matching: panko_geometry::MorphMatching,
    source_center: panko::Vec2,
    target_center: panko::Vec2,
}

pub struct MorphPresentation<'a> {
    pub scene: &'a MorphScene,
    pub target_side: bool,
    pub opacity: f32,
}

pub struct MorphFrame {
    morph: Rc<PreparedVectorMorph>,
    progress: f32,
    draw_error: RefCell<Option<String>>,
}

impl PreparedVectorMorph {
    pub fn new(source: MorphScene, target: MorphScene) -> Self {
        let source_center = scene_center(&source);
        let target_center = scene_center(&target);
        let matching = panko_geometry::match_morph_paths(
            &source
                .objects
                .iter()
                .map(|object| object.path.clone())
                .collect::<Vec<_>>(),
            &target
                .objects
                .iter()
                .map(|object| object.path.clone())
                .collect::<Vec<_>>(),
        );
        Self {
            source,
            target,
            matching,
            source_center,
            target_center,
        }
    }

    pub fn frame(self: &Rc<Self>, progress: f32) -> MorphFrame {
        MorphFrame {
            morph: Rc::clone(self),
            progress: progress.clamp(0.0, 1.0),
            draw_error: RefCell::new(None),
        }
    }

    pub fn presentation(
        &self,
        progress: f32,
        source_opacity: f32,
        target_opacity: f32,
    ) -> MorphPresentation<'_> {
        const TARGET_SIDE_START: f32 = 0.5;
        let progress = progress.clamp(0.0, 1.0);
        let target_side = progress >= TARGET_SIDE_START;
        MorphPresentation {
            scene: if target_side {
                &self.target
            } else {
                &self.source
            },
            target_side,
            opacity: shrimply_render_core::math::lerp(source_opacity, target_opacity, progress),
        }
    }
}

impl GeneratedVisual for MorphFrame {
    fn rasterize_ika(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Option<Result<Vec<u8>, String>> {
        Some(self.rasterize(render_size, canvas_size, operations))
    }

    fn take_error(&self) -> Option<String> {
        self.draw_error.borrow_mut().take()
    }

    fn draw(
        &self,
        canvas: &Canvas,
        _evaluation: &shrimply_project_evaluation::TransformEvaluation,
        _expressions: &mut shrimply_project_evaluation::TransformExpressionCache,
        _path_effect: Option<&skia_safe::PathEffect>,
    ) {
        let size = self.morph.source.canvas_size;
        let result = self
            .rasterize(size, size, &[])
            .and_then(|pixels| generated::present_ika_pixels(canvas, size, &pixels));
        if let Err(error) = result {
            *self.draw_error.borrow_mut() = Some(error);
        }
    }
}

impl MorphFrame {
    pub fn rasterize(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Vec<u8>, String> {
        let size = generated::size(render_size);
        let native = Vec2::from_array(generated::size(canvas_size).map(|value| value as f32));
        let scale = Vec2::from_array(size.map(|value| value as f32)) / native;
        let canvas = IkaCanvas::new(size);
        canvas.transform(Affine2::from_scale(scale));
        generated::draw_ika_operations(&canvas, operations, &mut || {
            for (source, opacity, effect) in [
                (true, 1. - self.progress, LayerEffect::Normal),
                (false, self.progress, LayerEffect::Add),
            ] {
                if opacity > 0. {
                    canvas.save_layer_with(opacity, effect);
                    let result = self.draw_side(&canvas, source, native, scale);
                    canvas.restore();
                    result?;
                }
            }
            Ok(())
        })?;
        generated::read_ika_canvas(&canvas)
    }

    fn draw_side(
        &self,
        canvas: &IkaCanvas,
        source: bool,
        native: Vec2,
        scale: Vec2,
    ) -> Result<(), String> {
        let (scene, unmatched, toward, collapse) = if source {
            (
                &self.morph.source,
                &self.morph.matching.unmatched_source,
                self.morph.target_center,
                self.progress,
            )
        } else {
            (
                &self.morph.target,
                &self.morph.matching.unmatched_target,
                self.morph.source_center,
                1. - self.progress,
            )
        };
        for pair in &self.morph.matching.pairs {
            let path = panko_geometry::interpolate_morph_path(
                &pair.source_path,
                &pair.target_path,
                self.progress,
            );
            let index = if source { pair.source } else { pair.target };
            draw_object(
                canvas,
                &path,
                &scene.objects[index].appearance,
                native,
                scale,
            )?;
        }
        for &index in unmatched {
            let object = &scene.objects[index];
            let path = panko_geometry::collapse_morph_path(&object.path, toward, collapse);
            draw_object(canvas, &path, &object.appearance, native, scale)?;
        }
        Ok(())
    }
}

pub fn apply_vector_operations(
    mut scene: MorphScene,
    operations: &[VectorOperation],
) -> Option<MorphScene> {
    for operation in operations {
        match operation {
            VectorOperation::Transform(transform) => {
                let [a, b, _, c, d, _, tx, ty, _] = transform.matrix.to_cols_array();
                let inverse = Affine2::from_cols_array(&[a, b, c, d, tx, ty]).inverse();
                let scale = transform
                    .matrix
                    .x_axis
                    .truncate()
                    .length()
                    .max(transform.matrix.y_axis.truncate().length());
                for object in &mut scene.objects {
                    object.path = transform_morph_path(&object.path, transform.matrix);
                    for layer in &mut object.appearance {
                        layer.offset = transform.matrix.transform_vector2(layer.offset);
                        layer.stroke *= scale;
                        if let Some(pattern) = &mut layer.pattern {
                            pattern.uv *= inverse;
                        }
                    }
                }
            }
            VectorOperation::Opacity(opacity) => {
                for object in &mut scene.objects {
                    for layer in &mut object.appearance {
                        layer.color.a *= opacity;
                    }
                }
            }
            VectorOperation::Hsv {
                hue_turns,
                saturation,
                value,
            } => {
                for object in &mut scene.objects {
                    for layer in &mut object.appearance {
                        layer.effects.push(LayerEffect::Hsv {
                            hue_turns: *hue_turns,
                            saturation: *saturation,
                            value: *value,
                        });
                    }
                }
            }
            VectorOperation::Repeat {
                copies_x,
                copies_y,
                step,
                row_offset,
            } => {
                let original = scene.objects;
                let mut repeated =
                    Vec::with_capacity(original.len() * *copies_x as usize * *copies_y as usize);
                for row in 0..*copies_y {
                    for column in 0..*copies_x {
                        let offset = *step * panko::Vec2::new(column as f32, row as f32)
                            + *row_offset * row as f32;
                        repeated.extend(original.iter().cloned().map(|mut object| {
                            object.path = transform_morph_path(
                                &object.path,
                                panko::Mat3::from_translation(offset),
                            );
                            object
                        }));
                    }
                }
                scene.objects = repeated;
            }
            VectorOperation::ShakyPath { .. }
            | VectorOperation::MotionBlur(_)
            | VectorOperation::TextMask(_) => return None,
        }
    }
    Some(scene)
}

pub fn skia_path_to_morph(path: &skia_safe::Path) -> panko_geometry::MorphPath {
    let mut contours = Vec::new();
    let mut curves = Vec::new();
    let mut current = panko::Vec2::ZERO;
    let mut start = panko::Vec2::ZERO;
    let mut closed = false;
    let flush = |contours: &mut Vec<panko_geometry::MorphContour>,
                 curves: &mut Vec<[panko::Vec2; 4]>,
                 closed: bool| {
        if !curves.is_empty() {
            contours.push(panko_geometry::MorphContour {
                curves: std::mem::take(curves),
                closed,
            });
        }
    };
    for record in path.iter() {
        let points = record.points();
        match record.verb() {
            PathVerb::Move => {
                flush(&mut contours, &mut curves, closed);
                current = point(points[0]);
                start = current;
                closed = false;
            }
            PathVerb::Line => {
                let end = point(points[1]);
                curves.push([
                    current,
                    current.lerp(end, 1.0 / 3.0),
                    current.lerp(end, 2.0 / 3.0),
                    end,
                ]);
                current = end;
            }
            PathVerb::Quad | PathVerb::Conic => {
                let control = point(points[1]);
                let end = point(points[2]);
                curves.push([
                    current,
                    current + (control - current) * (2.0 / 3.0),
                    end + (control - end) * (2.0 / 3.0),
                    end,
                ]);
                current = end;
            }
            PathVerb::Cubic => {
                let first = point(points[1]);
                let second = point(points[2]);
                let end = point(points[3]);
                curves.push([current, first, second, end]);
                current = end;
            }
            PathVerb::Close => {
                if current.distance_squared(start) > f32::EPSILON {
                    curves.push([
                        current,
                        current.lerp(start, 1.0 / 3.0),
                        current.lerp(start, 2.0 / 3.0),
                        start,
                    ]);
                }
                current = start;
                closed = true;
            }
        }
    }
    flush(&mut contours, &mut curves, closed);
    let fill_type = match path.fill_type() {
        PathFillType::Winding => panko_geometry::MorphFillType::Winding,
        PathFillType::EvenOdd => panko_geometry::MorphFillType::EvenOdd,
        PathFillType::InverseWinding => panko_geometry::MorphFillType::InverseWinding,
        PathFillType::InverseEvenOdd => panko_geometry::MorphFillType::InverseEvenOdd,
    };
    panko_geometry::MorphPath {
        contours,
        fill_type,
    }
}

fn path_for_morph(path: &panko_geometry::MorphPath, inverse_bounds: Option<Vec2>) -> Path {
    let mut builder = Path::builder();
    if let Some(bounds) = inverse_bounds {
        builder.begin([0., 0.].into());
        builder.line_to([bounds.x, 0.].into());
        builder.line_to(bounds.to_array().into());
        builder.line_to([0., bounds.y].into());
        builder.close();
    }
    for contour in &path.contours {
        let Some(first) = contour.curves.first() else {
            continue;
        };
        builder.begin(first[0].to_array().into());
        for curve in &contour.curves {
            builder.cubic_bezier_to(
                curve[1].to_array().into(),
                curve[2].to_array().into(),
                curve[3].to_array().into(),
            );
        }
        builder.end(contour.closed);
    }
    builder.build()
}

fn draw_object(
    canvas: &IkaCanvas,
    path: &panko_geometry::MorphPath,
    appearance: &[MorphPaintLayer],
    native: Vec2,
    scale: Vec2,
) -> Result<(), String> {
    let inverse = matches!(
        path.fill_type,
        MorphFillType::InverseEvenOdd | MorphFillType::InverseWinding
    );
    let rule = match path.fill_type {
        MorphFillType::Winding => FillRule::NonZero,
        _ => FillRule::EvenOdd,
    };
    let outline = path_for_morph(path, None);
    let inverted = inverse.then(|| path_for_morph(path, Some(native)));
    let fill = inverted.as_ref().unwrap_or(&outline);
    for layer in appearance.iter().filter(|layer| layer.color.a > 0.) {
        canvas.save();
        canvas.translate(layer.offset);
        for &effect in layer.effects.iter().rev() {
            canvas.save_layer_with(1., effect);
        }
        if layer.blur > 0. {
            canvas.save_layer_with(
                1.,
                LayerEffect::Blur {
                    sigma: layer.blur * scale.y,
                    horizontal: false,
                },
            );
            canvas.save_layer_with(
                1.,
                LayerEffect::Blur {
                    sigma: layer.blur * scale.x,
                    horizontal: true,
                },
            );
        }
        let mut color = layer.color;
        let translucent_outline = layer.fill && layer.stroke > 0. && color.a < 1.;
        if translucent_outline {
            canvas.save_layer(color.a);
            color.a = 1.;
        }
        let result = if let Some(pattern) = &layer.pattern {
            draw::tessellate(fill, None, rule, 0.2 / scale.max_element(), &mut 1_048_576)
                .map(|mesh| canvas.mesh(mesh, Brush::solid(color), Some(pattern.clone())))
        } else {
            if layer.fill {
                canvas.fill(fill, color, rule);
            }
            if layer.stroke > 0. {
                canvas.stroke(
                    &outline,
                    color,
                    StrokeOptions::default().with_line_width(layer.stroke),
                );
            }
            Ok(())
        };
        if translucent_outline {
            canvas.restore();
        }
        if layer.blur > 0. {
            canvas.restore();
            canvas.restore();
        }
        for _ in &layer.effects {
            canvas.restore();
        }
        canvas.restore();
        result?;
    }
    Ok(())
}

fn scene_center(scene: &MorphScene) -> panko::Vec2 {
    let mut points = scene.objects.iter().flat_map(|object| {
        object
            .path
            .contours
            .iter()
            .flat_map(|contour| contour.curves.iter().flatten().copied())
    });
    let Some(first) = points.next() else {
        return panko::Vec2::new(
            scene.canvas_size.width as f32 * 0.5,
            scene.canvas_size.height as f32 * 0.5,
        );
    };
    let (minimum, maximum) = points.fold((first, first), |(minimum, maximum), point| {
        (minimum.min(point), maximum.max(point))
    });
    (minimum + maximum) * 0.5
}

fn transform_morph_path(
    path: &panko_geometry::MorphPath,
    matrix: panko::Mat3,
) -> panko_geometry::MorphPath {
    panko_geometry::MorphPath {
        contours: path
            .contours
            .iter()
            .map(|contour| panko_geometry::MorphContour {
                curves: contour
                    .curves
                    .iter()
                    .map(|curve| curve.map(|point| matrix.transform_point2(point)))
                    .collect(),
                closed: contour.closed,
            })
            .collect(),
        fill_type: path.fill_type,
    }
}

fn point(point: Point) -> panko::Vec2 {
    panko::Vec2::new(point.x, point.y)
}
