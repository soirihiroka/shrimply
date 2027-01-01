use std::borrow::Cow;

use crate::generated::{
    self, CanvasContentKey, GeneratedTransition, GeneratedVisual, VectorOperation,
};
use crate::vector_effects as effects;
use crate::vector_modifiers::Eval;
use ika::draw::{self, FillRule, Path, Rect};
use ika::gpu::canvas::Canvas;
use shrimply_project_document::project::{CanvasSize, Color, ShapeItem, VisualTransitionKind};
use shrimply_project_evaluation::{
    TransformEvaluation, TransformExpressionCache, VisualEvaluation, resolve,
};

mod geometry;
use geometry::{Primitive, ShapeDraw};

pub fn prepare(
    canvas_size: CanvasSize,
    item: &shrimply_project_document::project::VideoItem,
    evaluation: VisualEvaluation,
    transition: Option<GeneratedTransition>,
    expressions: &mut TransformExpressionCache,
) -> PreparedShape {
    let shrimply_project_document::project::VideoItemContent::Shape(shape) = &item.content else {
        panic!("shape preparation received non-shape item")
    };
    let rotation_degrees = resolve(&item.transform.rotation_degrees, &evaluation, expressions);
    let shape = resolve_shape_draw(shape, rotation_degrees, &evaluation, expressions);
    let mut decoration = panko_media::decoration_outset(
        shape.outline_width,
        shape.shadow_offset,
        shape.shadow_width,
        shape.shadow_blur,
    );
    generated::apply_transition_outset(&mut decoration, canvas_size, transition, false);
    PreparedShape {
        canvas_size,
        content_offset: panko::Vec2::new(decoration[3], decoration[0]),
        shape,
        evaluation,
        transition,
    }
}

pub struct PreparedShape {
    pub canvas_size: CanvasSize,
    pub content_offset: panko::Vec2,
    shape: ShapeDraw,
    pub evaluation: VisualEvaluation,
    transition: Option<GeneratedTransition>,
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct RasterKey {
    kind: u32,
    rounding: u32,
    star_points: u32,
    geometry: [u32; 16],
    colors: [u32; 3],
}

impl GeneratedVisual for PreparedShape {
    fn cache_key(&self) -> Option<CanvasContentKey> {
        if self.transition.is_some() {
            return None;
        }
        let s = self.shape;
        Some(CanvasContentKey::Shape(RasterKey {
            kind: s.shape as u32,
            rounding: s.rounding_strategy as u32,
            star_points: s.star_points,
            geometry: [
                s.size.x,
                s.size.y,
                s.star_inner_radius,
                s.arrow_shaft_width,
                s.arrow_head_length,
                s.cross_arm_thickness,
                s.ellipse_inner_radius,
                s.ellipse_completion_degrees,
                s.outline_width,
                s.corner_radius,
                s.shadow_offset.x,
                s.shadow_offset.y,
                s.shadow_width,
                s.shadow_blur,
                self.content_offset.x,
                self.content_offset.y,
            ]
            .map(f32::to_bits),
            colors: [s.fill, s.outline_color, s.shadow_color].map(|c| c.to_rgba_u32()),
        }))
    }

    fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String> {
        let shaky = effects::shaky_paths(operations);
        if self.transition.is_none()
            && shaky.is_empty()
            && let Some(primitive) = self.shape.primitive()
        {
            return self.draw_primitive(canvas, operations, primitive);
        }

        let mut work = effects::SHAKY_WORK_BUDGET;
        let base_path = geometry::path(&self.shape);
        let path = draw::shake(&base_path, &shaky, &mut work)?;
        generated::draw_ika_operations(canvas, operations, &mut || {
            canvas.save();
            canvas.translate(self.content_offset);
            let result = if let Some(transition) = self.transition {
                let s = &self.shape;
                let trace_color = if s.outline_width > 0. {
                    s.outline_color
                } else {
                    s.fill
                };
                draw_vector_transition(
                    canvas,
                    &[Cow::Borrowed(path.as_ref())],
                    Some(draw::rect([0., 0., s.size.x, s.size.y])),
                    transition,
                    trace_color,
                    effects::trace_width(self.canvas_size.height as f32),
                    s.outline_width,
                    |path, opacity| draw_shape(canvas, s, path, opacity),
                    |path, style, stroke_width| {
                        draw_shadow(canvas, s, path, style);
                        canvas.fill(
                            path,
                            Color::<f32>::from(s.fill).alpha_multiply(style),
                            FillRule::NonZero,
                        );
                        canvas.stroke(path, trace_color.into(), effects::stroke_opts(stroke_width));
                    },
                    &mut work,
                )
            } else {
                draw_shape(canvas, &self.shape, &path, 1.);
                Ok(())
            };
            canvas.restore();
            result
        })
    }
}

impl PreparedShape {
    fn draw_primitive(
        &self,
        canvas: &Canvas,
        operations: &[VectorOperation],
        primitive: Primitive,
    ) -> Result<(), String> {
        let shape = &self.shape;
        let origin = self.content_offset;
        let shadow = shape.shadow_color.into();
        let fill = shape.fill.into();
        let outline = shape.outline_color.into();
        let bounds = draw::rect_size(shape.size.to_array()).translate(origin.to_array().into());
        let radius = shape.size * 0.5;
        let center = origin + radius;
        // Scaling a circle outline would vary its width around a nonuniform ellipse.
        let path = std::cell::OnceCell::new();
        let stroke_path = || path.get_or_init(|| draw::ellipse(center, radius));
        let disk = |color: Color<f32>| {
            if !color.is_transparent() {
                canvas.save();
                canvas.transform(panko::Affine2::from_scale_angle_translation(
                    radius, 0., center,
                ));
                canvas.circle(panko::Vec2::ZERO, 1., color);
                canvas.restore();
            }
        };
        generated::draw_ika_operations(canvas, operations, &mut || {
            generated::with_shadow(
                canvas,
                shadow,
                shape.shadow_offset,
                shape.shadow_width,
                shape.shadow_blur,
                || match primitive {
                    Primitive::Box(corners) => {
                        let half = shape.shadow_width * 0.5;
                        canvas.rect(
                            bounds.inflate(half, half),
                            corners.outset(half).antialiased(),
                            shadow,
                        );
                    }
                    Primitive::Ellipse if shape.shadow_width > 0. => effects::silhouette(
                        canvas,
                        stroke_path(),
                        shadow,
                        Some(FillRule::NonZero),
                        shape.shadow_width,
                    ),
                    Primitive::Ellipse => disk(shadow),
                },
            );
            match primitive {
                Primitive::Box(corners) => {
                    let corners = corners.antialiased();
                    canvas.rect(bounds, corners, fill);
                    canvas.outline(bounds, corners, shape.outline_width, outline);
                }
                Primitive::Ellipse => {
                    disk(fill);
                    if shape.outline_width > 0. && shape.outline_color.a != 0 {
                        canvas.stroke(
                            stroke_path(),
                            outline,
                            effects::stroke_opts(shape.outline_width),
                        );
                    }
                }
            }
            Ok(())
        })
    }

    pub fn morph_scene(&self) -> Option<crate::vector_morph::MorphScene> {
        let s = &self.shape;
        let path = crate::vector_morph::translated_morph_path(
            &geometry::path(s),
            panko_geometry::MorphFillType::Winding,
            self.content_offset,
        );
        use crate::vector_morph::MorphPaintLayer;
        let mut appearance = Vec::new();
        if generated::has_shadow(s.shadow_offset, s.shadow_width, s.shadow_blur) {
            appearance.push(MorphPaintLayer::shadow(
                s.shadow_color.into(),
                s.shadow_offset,
                s.shadow_width,
                s.shadow_blur,
            ));
        }
        appearance.push(MorphPaintLayer::fill(s.fill.into()));
        if s.outline_width > 0.0 {
            appearance.push(MorphPaintLayer::stroke(
                s.outline_color.into(),
                s.outline_width,
            ));
        }
        Some(crate::vector_morph::MorphScene {
            objects: vec![crate::vector_morph::MorphObject { path, appearance }],
            evaluation: self.evaluation.clone(),
            canvas_size: self.canvas_size,
        })
    }
}

fn resolve_shape_draw(
    item: &ShapeItem,
    rotation: f32,
    evaluation: &TransformEvaluation,
    expressions: &mut TransformExpressionCache,
) -> ShapeDraw {
    let mut e = Eval::new(evaluation, expressions);
    let pct = |e: &mut Eval<'_, '_>, v, lo: f32| e.sc(v, lo, 95.0) / 100.0;
    ShapeDraw {
        shape: e.resolve(&item.shape),
        size: e.resolve(&item.size).max(panko::Vec2::splat(1.0)),
        star_points: e.resolve(&item.star_points).clamp(3, 32),
        star_inner_radius: pct(&mut e, &item.star_inner_radius_percent, 5.0),
        arrow_shaft_width: pct(&mut e, &item.arrow_shaft_width_percent, 5.0),
        arrow_head_length: pct(&mut e, &item.arrow_head_length_percent, 5.0),
        cross_arm_thickness: pct(&mut e, &item.cross_arm_thickness_percent, 5.0),
        ellipse_inner_radius: pct(&mut e, &item.ellipse_inner_radius_percent, 0.0),
        ellipse_completion_degrees: e.sc(&item.ellipse_completion_degrees, 0.0, 360.0),
        fill: e.resolve(&item.fill),
        outline_color: e.resolve(&item.outline_color),
        outline_width: e.resolve(&item.outline_width).max(0.0),
        corner_radius: e.resolve(&item.corner_radius).max(0.0),
        rounding_strategy: e.resolve(&item.rounding_strategy),
        shadow_color: e.resolve(&item.shadow_color),
        shadow_offset: generated::shadow_offset(
            e.resolve(&item.shadow_distance),
            e.resolve(&item.shadow_direction_degrees),
            rotation,
        ),
        shadow_width: e.resolve(&item.shadow_width).max(0.0),
        shadow_blur: e.resolve(&item.shadow_blur).max(0.0),
    }
}

fn draw_shadow(canvas: &Canvas, shape: &ShapeDraw, path: &Path, opacity: f32) {
    generated::draw_shadow(
        canvas,
        path,
        Color::<f32>::from(shape.shadow_color).alpha_multiply(opacity),
        shape.shadow_offset,
        shape.shadow_width,
        shape.shadow_blur,
    );
}

fn draw_shape(canvas: &Canvas, shape: &ShapeDraw, path: &Path, opacity: f32) {
    if opacity <= 0. {
        return;
    }
    draw_shadow(canvas, shape, path, opacity);
    canvas.fill(
        path,
        Color::<f32>::from(shape.fill).alpha_multiply(opacity),
        FillRule::NonZero,
    );
    canvas.stroke(
        path,
        Color::<f32>::from(shape.outline_color).alpha_multiply(opacity),
        effects::stroke_opts(shape.outline_width),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_vector_transition(
    canvas: &Canvas,
    paths: &[Cow<'_, Path>],
    fixed_bounds: Option<Rect>,
    transition: GeneratedTransition,
    trace_color: Color<u8>,
    trace_width: f32,
    outline_width: f32,
    paint: impl Fn(&Path, f32),
    write_fade: impl Fn(&Path, f32, f32),
    work: &mut usize,
) -> Result<(), String> {
    use VisualTransitionKind::*;
    let progress = |index| effects::submobject_progress(transition, index, paths.len());
    let tolerance = effects::trim_tolerance(canvas);
    if transition.kind == Create {
        if let [only] = paths {
            paint(&draw::trim(only, 0. ..progress(0), tolerance)?, 1.);
        } else {
            let mut partial = Path::builder();
            for (index, path) in paths.iter().enumerate() {
                partial.extend_from_paths(&[
                    draw::trim(path, 0. ..progress(index), tolerance)?.as_slice()
                ]);
            }
            paint(&partial.build(), 1.);
        }
        return Ok(());
    }
    for (index, path) in paths.iter().enumerate() {
        let progress = progress(index);
        if transition.kind == Write {
            let width = trace_width.max(1.);
            if progress < 0.5 {
                let range = effects::write_range(transition.side, progress);
                canvas.stroke(
                    &draw::trim(path, range, tolerance)?,
                    trace_color.into(),
                    effects::stroke_opts(width),
                );
            } else {
                let style = (progress * 2. - 1.).clamp(0., 1.);
                write_fade(path, style, panko_media::lerp(width, outline_width, style));
            }
            continue;
        }
        let applied = effects::EffectPath {
            path,
            bounds: fixed_bounds.unwrap_or_else(|| draw::bounds(path)),
            transition,
            progress,
            trace_width,
            draw_finished_facet: true,
        }
        .draw(canvas, &paint, work)?;
        if !applied {
            paint(path, 1.);
        }
    }
    Ok(())
}
