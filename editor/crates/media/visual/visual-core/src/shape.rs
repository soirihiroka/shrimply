use crate::generated::{
    self, CanvasContentKey, GeneratedTransition, GeneratedVisual, VectorOperation,
};
use crate::vector_effects as effects;
use ika::draw::{self, FillRule, Path, StrokeOptions};
use ika::gpu::canvas::Canvas;
use shrimply_project_document::project::{
    CanvasSize, Color, ShapeItem, TransitionSide, VisualTransitionKind,
};
use shrimply_project_evaluation::{
    TransformEvaluation, TransformExpressionCache, VisualEvaluation, resolve, resolve_color,
    resolve_scalar, resolve_vec2,
};

mod geometry;
use geometry::ShapeDraw;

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
    let rotation_degrees =
        resolve_scalar(&item.transform.rotation_degrees, &evaluation, expressions);
    let mut decoration = decoration_outset(shape, &evaluation, expressions, rotation_degrees);
    generated::apply_transition_outset(&mut decoration, canvas_size, transition, false);
    let shape = resolve_shape_draw(shape, rotation_degrees, &evaluation, expressions);
    PreparedShape {
        canvas_size,
        content_offset: panko::Vec2::new(decoration[3], decoration[0]),
        shape,
        evaluation,
        transition,
    }
}

pub fn decoration_outset(
    shape: &ShapeItem,
    evaluation: &TransformEvaluation,
    expressions: &mut TransformExpressionCache,
    rotation_degrees: f32,
) -> [f32; 4] {
    let mut s = |v| resolve_scalar(v, evaluation, expressions);
    let shadow_offset = generated::shadow_offset(
        s(&shape.shadow_distance),
        s(&shape.shadow_direction_degrees),
        rotation_degrees,
    );
    panko_media::decoration_outset(
        s(&shape.outline_width).max(0.0),
        shadow_offset,
        s(&shape.shadow_width).max(0.0),
        s(&shape.shadow_blur).max(0.0),
    )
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
    fn supports_local_raster(&self) -> bool {
        let s = &self.shape;
        s.shadow_color.a == 0
            || !generated::has_shadow(s.shadow_offset, s.shadow_width, s.shadow_blur)
    }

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

    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Canvas, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        generated::VectorDrawing::draw_on(self, &canvas, operations)?;
        Ok(canvas)
    }
}

impl generated::VectorDrawing for PreparedShape {
    fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String> {
        let mut work = 1_048_576;
        let base_path = geometry::path(&self.shape);
        let path = draw::shake(&base_path, &effects::shaky_paths(operations), &mut work)?;
        generated::draw_ika_operations(canvas, operations, &mut || {
            canvas.save();
            canvas.translate(self.content_offset);
            let result = if let Some(transition) = self.transition {
                draw_transition(
                    canvas,
                    &self.shape,
                    &path,
                    transition,
                    self.canvas_size.height.max(1) as f32 * (2. / 1080.),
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
    pub fn morph_scene(&self) -> Option<crate::vector_morph::MorphScene> {
        let s = &self.shape;
        let mut path =
            panko_geometry::morph_path(&geometry::path(s), panko_geometry::MorphFillType::Winding);
        for point in path
            .contours
            .iter_mut()
            .flat_map(|contour| contour.curves.iter_mut().flatten())
        {
            *point += self.content_offset;
        }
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
    eval: &TransformEvaluation,
    expr: &mut TransformExpressionCache,
) -> ShapeDraw {
    let s = |expr: &mut TransformExpressionCache, v| resolve_scalar(v, eval, expr);
    let pct = |expr: &mut TransformExpressionCache, v, lo: f32| s(expr, v).clamp(lo, 95.0) / 100.0;
    let c = |expr: &mut TransformExpressionCache, v| resolve_color(v, eval, expr);
    let time = eval.local_time();
    ShapeDraw {
        shape: item.shape.value_at(time),
        size: resolve_vec2(&item.size, eval, expr).max(panko::Vec2::splat(1.0)),
        star_points: resolve(&item.star_points, eval, expr).clamp(3, 32),
        star_inner_radius: pct(expr, &item.star_inner_radius_percent, 5.0),
        arrow_shaft_width: pct(expr, &item.arrow_shaft_width_percent, 5.0),
        arrow_head_length: pct(expr, &item.arrow_head_length_percent, 5.0),
        cross_arm_thickness: pct(expr, &item.cross_arm_thickness_percent, 5.0),
        ellipse_inner_radius: pct(expr, &item.ellipse_inner_radius_percent, 0.0),
        ellipse_completion_degrees: s(expr, &item.ellipse_completion_degrees).clamp(0.0, 360.0),
        fill: c(expr, &item.fill),
        outline_color: c(expr, &item.outline_color),
        outline_width: s(expr, &item.outline_width).max(0.0),
        corner_radius: s(expr, &item.corner_radius).max(0.0),
        rounding_strategy: item.rounding_strategy.value_at(time),
        shadow_color: c(expr, &item.shadow_color),
        shadow_offset: generated::shadow_offset(
            s(expr, &item.shadow_distance),
            s(expr, &item.shadow_direction_degrees),
            rotation,
        ),
        shadow_width: s(expr, &item.shadow_width).max(0.0),
        shadow_blur: s(expr, &item.shadow_blur).max(0.0),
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
        StrokeOptions::default().with_line_width(shape.outline_width),
    );
}

fn draw_transition(
    canvas: &Canvas,
    shape: &ShapeDraw,
    path: &Path,
    transition: GeneratedTransition,
    fallback_width: f32,
    work: &mut usize,
) -> Result<(), String> {
    use VisualTransitionKind::*;
    let progress = effects::submobject_progress(transition, 0, 1);
    let bounds = draw::rect([0., 0., shape.size.x, shape.size.y]);
    let tolerance = 0.2 / canvas.pixel_scale().max_element().max(1.);
    let line = |width| StrokeOptions::default().with_line_width(width);
    match transition.kind {
        Write => {
            let trace = if shape.outline_width > 0. {
                shape.outline_color
            } else {
                shape.fill
            };
            let width = fallback_width.max(1.);
            if progress < 0.5 {
                let visible = progress * 2.;
                let range = if transition.side == TransitionSide::Outro {
                    (1. - visible)..1.
                } else {
                    0. ..visible
                };
                canvas.stroke(
                    &draw::trim(path, range, tolerance)?,
                    trace.into(),
                    line(width),
                );
            } else {
                let style = (progress * 2. - 1.).clamp(0., 1.);
                draw_shadow(canvas, shape, path, style);
                canvas.fill(
                    path,
                    Color::<f32>::from(shape.fill).alpha_multiply(style),
                    FillRule::NonZero,
                );
                canvas.stroke(
                    path,
                    trace.into(),
                    line(panko_media::lerp(width, shape.outline_width, style)),
                );
            }
        }
        Create => {
            draw_shape(
                canvas,
                shape,
                &draw::trim(path, 0. ..progress, tolerance)?,
                1.,
            );
        }
        _ => {
            let applied = effects::EffectPath {
                path,
                bounds,
                transition,
                progress,
                trace_width: fallback_width,
                draw_finished_facet: true,
            }
            .draw(
                canvas,
                |path, opacity| draw_shape(canvas, shape, path, opacity),
                work,
            )?;
            if !applied {
                draw_shape(canvas, shape, path, 1.);
            }
        }
    }
    Ok(())
}
