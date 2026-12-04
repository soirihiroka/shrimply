use std::rc::Rc;

use ika::draw::{FillRule, Path, StrokeOptions};
use ika::gpu::{
    canvas::{AlphaPattern, Canvas as IkaCanvas},
    scene::{Brush, LayerEffect},
};
use panko::{Affine2, Color, Vec2};
use panko_geometry::MorphFillType;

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
    fn rasterize(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Vec<u8>, String> {
        MorphFrame::rasterize(self, render_size, canvas_size, operations)
    }
}

impl MorphFrame {
    pub fn rasterize(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Vec<u8>, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        generated::draw_ika_operations(&canvas, operations, &mut || {
            for (source, opacity, effect) in [
                (true, 1. - self.progress, LayerEffect::Normal),
                (false, self.progress, LayerEffect::Add),
            ] {
                if opacity > 0. {
                    canvas.save_layer_with(opacity, effect);
                    self.draw_side(&canvas, source);
                    canvas.restore();
                }
            }
            Ok(())
        })?;
        canvas.read_straight_rgba(panko::Color::TRANSPARENT)
    }

    fn draw_side(&self, canvas: &IkaCanvas, source: bool) {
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
            draw_object(canvas, &path, &scene.objects[index].appearance);
        }
        for &index in unmatched {
            let object = &scene.objects[index];
            let path = panko_geometry::collapse_morph_path(&object.path, toward, collapse);
            draw_object(canvas, &path, &object.appearance);
        }
    }
}

pub fn apply_vector_operations(
    mut scene: MorphScene,
    operations: &[VectorOperation],
) -> Option<MorphScene> {
    use ika::gpu::canvas::{Operation, repeat_offsets};
    for operation in operations {
        let VectorOperation::Canvas(operation) = operation else {
            return None;
        };
        match operation {
            Operation::Transform(transform) => {
                let [a, b, _, c, d, _, tx, ty, _] = transform.to_cols_array();
                let inverse = Affine2::from_cols_array(&[a, b, c, d, tx, ty]).inverse();
                let scale = transform
                    .x_axis
                    .truncate()
                    .length()
                    .max(transform.y_axis.truncate().length());
                for object in &mut scene.objects {
                    object.path = transform_morph_path(&object.path, *transform);
                    for layer in &mut object.appearance {
                        layer.offset = transform.transform_vector2(layer.offset);
                        layer.stroke *= scale;
                        if let Some(pattern) = &mut layer.pattern {
                            pattern.uv *= inverse;
                        }
                    }
                }
            }
            Operation::Opacity(opacity) => {
                for object in &mut scene.objects {
                    for layer in &mut object.appearance {
                        layer.color.a *= opacity;
                    }
                }
            }
            Operation::Hsv {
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
            Operation::Repeat {
                copies_x,
                copies_y,
                step,
                row_offset,
            } => {
                let original = scene.objects;
                let mut repeated =
                    Vec::with_capacity(original.len() * *copies_x as usize * *copies_y as usize);
                for offset in repeat_offsets(*copies_x, *copies_y, *step, *row_offset) {
                    let translation = panko::Mat3::from_translation(offset);
                    repeated.extend(original.iter().cloned().map(|mut object| {
                        object.path = transform_morph_path(&object.path, translation);
                        object
                    }));
                }
                scene.objects = repeated;
            }
            Operation::MotionBlur(_) => return None,
        }
    }
    Some(scene)
}

fn path_for_morph(path: &panko_geometry::MorphPath) -> Path {
    let mut builder = Path::builder();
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
) {
    let inverse = matches!(
        path.fill_type,
        MorphFillType::InverseEvenOdd | MorphFillType::InverseWinding
    );
    let rule = match path.fill_type {
        MorphFillType::Winding | MorphFillType::InverseWinding => FillRule::NonZero,
        _ => FillRule::EvenOdd,
    };
    let outline = path_for_morph(path);
    for layer in appearance.iter().filter(|layer| layer.color.a > 0.) {
        canvas.save();
        canvas.translate(layer.offset);
        for effect in layer.effects.iter().rev() {
            canvas.save_layer_with(1., effect.clone());
        }
        canvas.blur(layer.blur, || {
            let mut color = layer.color;
            let translucent_outline = layer.fill && layer.stroke > 0. && color.a < 1.;
            if translucent_outline {
                canvas.save_layer(color.a);
                color.a = 1.;
            }
            if layer.fill {
                let brush = Brush::solid(color);
                let pattern = layer.pattern.clone();
                if inverse {
                    canvas.fill_inverse(&outline, brush, rule, pattern);
                } else {
                    canvas.fill_brush(&outline, brush, rule, pattern);
                }
            }
            if layer.stroke > 0. {
                canvas.stroke(
                    &outline,
                    color,
                    StrokeOptions::default().with_line_width(layer.stroke),
                );
            }
            if translucent_outline {
                canvas.restore();
            }
        });
        for _ in &layer.effects {
            canvas.restore();
        }
        canvas.restore();
    }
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
