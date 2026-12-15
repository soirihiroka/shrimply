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
    pub canvas_size: CanvasSize,
}

pub struct PreparedVectorMorph {
    source: MorphScene,
    target: MorphScene,
    matching: panko_geometry::MorphMatching,
    source_center: Vec2,
    target_center: Vec2,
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
        let paths = |scene: &MorphScene| {
            scene
                .objects
                .iter()
                .map(|o| o.path.clone())
                .collect::<Vec<_>>()
        };
        let matching = panko_geometry::match_morph_paths(&paths(&source), &paths(&target));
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
        let progress = progress.clamp(0.0, 1.0);
        let target_side = progress >= 0.5;
        MorphPresentation {
            scene: if target_side {
                &self.target
            } else {
                &self.source
            },
            target_side,
            opacity: panko_media::lerp(source_opacity, target_opacity, progress),
        }
    }
}

impl GeneratedVisual for MorphFrame {
    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<IkaCanvas, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        generated::VectorDrawing::draw_on(self, &canvas, operations)?;
        Ok(canvas)
    }
}

impl generated::VectorDrawing for MorphFrame {
    fn draw_on(&self, canvas: &IkaCanvas, operations: &[VectorOperation]) -> Result<(), String> {
        generated::draw_ika_operations(canvas, operations, &mut || {
            let matched: Vec<_> = self
                .morph
                .matching
                .pairs
                .iter()
                .map(|pair| {
                    let mp = panko_geometry::interpolate_morph_path(
                        &pair.source_path,
                        &pair.target_path,
                        self.progress,
                    );
                    (path_for_morph(&mp), mp.fill_type, pair.source, pair.target)
                })
                .collect();
            for (source, opacity, effect) in [
                (true, 1. - self.progress, LayerEffect::Normal),
                (false, self.progress, LayerEffect::Add),
            ] {
                if opacity > 0. {
                    canvas.save_layer_with(opacity, effect);
                    self.draw_side(canvas, source, &matched);
                    canvas.restore();
                }
            }
            Ok(())
        })
    }
}

impl MorphFrame {
    fn draw_side(
        &self,
        canvas: &IkaCanvas,
        source: bool,
        matched: &[(Path, MorphFillType, usize, usize)],
    ) {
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
        for (outline, fill_type, src_idx, dst_idx) in matched {
            let idx = if source { *src_idx } else { *dst_idx };
            draw_outline(canvas, outline, *fill_type, &scene.objects[idx].appearance);
        }
        for &index in unmatched {
            let object = &scene.objects[index];
            let mp = panko_geometry::collapse_morph_path(&object.path, toward, collapse);
            draw_outline(
                canvas,
                &path_for_morph(&mp),
                mp.fill_type,
                &object.appearance,
            );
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
                    map_morph_points(&mut object.path, |p| transform.transform_point2(p));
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
                for layer in scene.objects.iter_mut().flat_map(|o| &mut o.appearance) {
                    layer.color.a *= opacity;
                }
            }
            Operation::Hsv {
                hue_turns,
                saturation,
                value,
            } => {
                let effect = LayerEffect::Hsv {
                    hue_turns: *hue_turns,
                    saturation: *saturation,
                    value: *value,
                };
                for layer in scene.objects.iter_mut().flat_map(|o| &mut o.appearance) {
                    layer.effects.push(effect.clone());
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
                    repeated.extend(original.iter().cloned().map(|mut object| {
                        map_morph_points(&mut object.path, |p| p + offset);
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

pub(crate) fn translated_morph_path(
    path: &Path,
    fill_type: MorphFillType,
    offset: Vec2,
) -> panko_geometry::MorphPath {
    let mut morphed = panko_geometry::morph_path(path, fill_type);
    map_morph_points(&mut morphed, |p| p + offset);
    morphed
}

fn map_morph_points(path: &mut panko_geometry::MorphPath, f: impl Fn(Vec2) -> Vec2) {
    for contour in &mut path.contours {
        for curve in &mut contour.curves {
            for point in curve {
                *point = f(*point);
            }
        }
    }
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

fn draw_outline(
    canvas: &IkaCanvas,
    outline: &Path,
    fill_type: MorphFillType,
    appearance: &[MorphPaintLayer],
) {
    let inverse = matches!(
        fill_type,
        MorphFillType::InverseEvenOdd | MorphFillType::InverseWinding
    );
    let rule = match fill_type {
        MorphFillType::Winding | MorphFillType::InverseWinding => FillRule::NonZero,
        _ => FillRule::EvenOdd,
    };
    for layer in appearance.iter().filter(|l| l.color.a > 0.) {
        canvas.save();
        canvas.translate(layer.offset);
        for effect in layer.effects.iter().rev() {
            canvas.save_layer_with(1., effect.clone());
        }
        canvas.blur(layer.blur, || {
            let mut color = layer.color;
            let translucent = layer.fill && layer.stroke > 0. && color.a < 1.;
            if translucent {
                canvas.save_layer(color.a);
                color.a = 1.;
            }
            if layer.fill {
                let (brush, pattern) = (Brush::solid(color), layer.pattern.clone());
                if inverse {
                    canvas.fill_inverse(outline, brush, rule, pattern);
                } else {
                    canvas.fill_brush(outline, brush, rule, pattern);
                }
            }
            if layer.stroke > 0. {
                canvas.stroke(
                    outline,
                    color,
                    StrokeOptions::default().with_line_width(layer.stroke),
                );
            }
            if translucent {
                canvas.restore();
            }
        });
        for _ in &layer.effects {
            canvas.restore();
        }
        canvas.restore();
    }
}

fn scene_center(scene: &MorphScene) -> Vec2 {
    let mut points = scene
        .objects
        .iter()
        .flat_map(|o| &o.path.contours)
        .flat_map(|c| c.curves.iter().flatten().copied());
    let Some(first) = points.next() else {
        return Vec2::new(
            scene.canvas_size.width as f32 * 0.5,
            scene.canvas_size.height as f32 * 0.5,
        );
    };
    let (min, max) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    (min + max) * 0.5
}
