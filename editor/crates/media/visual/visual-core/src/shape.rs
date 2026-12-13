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
    TransformEvaluation, TransformExpressionCache, VisualEvaluation,
};
use shrimply_property_model::timeline_value::*;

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
    let rotation_degrees = shrimply_project_evaluation::resolve_scalar(
        &item.transform.rotation_degrees,
        &evaluation,
        expressions,
    );
    let mut decoration = decoration_outset(shape, &evaluation, expressions, rotation_degrees);
    if transition.is_some_and(|transition| {
        matches!(
            transition.kind,
            shrimply_project_document::project::VisualTransitionKind::Write
                | shrimply_project_document::project::VisualTransitionKind::Create
                | shrimply_project_document::project::VisualTransitionKind::FacetAssembly
                | shrimply_project_document::project::VisualTransitionKind::Coalesce
                | shrimply_project_document::project::VisualTransitionKind::ContourCurrent
                | shrimply_project_document::project::VisualTransitionKind::SoftRefraction
                | shrimply_project_document::project::VisualTransitionKind::MorphologicalResolve
                | shrimply_project_document::project::VisualTransitionKind::LivingFill
                | shrimply_project_document::project::VisualTransitionKind::Diffusion
                | shrimply_project_document::project::VisualTransitionKind::ReverseDiffusion
        )
    }) {
        let canvas_extent = canvas_size.width.max(canvas_size.height).max(1) as f32;
        let trace_outset = match transition.map(|value| value.kind) {
            Some(shrimply_project_document::project::VisualTransitionKind::FacetAssembly) => {
                canvas_extent * 0.3
            }
            Some(
                shrimply_project_document::project::VisualTransitionKind::Coalesce
                | shrimply_project_document::project::VisualTransitionKind::SoftRefraction
                | shrimply_project_document::project::VisualTransitionKind::MorphologicalResolve
                | shrimply_project_document::project::VisualTransitionKind::Diffusion
                | shrimply_project_document::project::VisualTransitionKind::ReverseDiffusion,
            ) => canvas_extent * 0.05,
            _ => canvas_size.height.max(1) as f32 / 1080.0,
        };
        for edge in &mut decoration {
            *edge = edge.max(trace_outset);
        }
    }
    let decoration_offset = panko::Vec2::new(decoration[3], decoration[0]);
    // Resolve before the audio-readiness gate so drawing cannot request analysis.
    let shape = resolve_shape_draw(shape, rotation_degrees, &evaluation, expressions);
    PreparedShape {
        canvas_size,
        content_offset: decoration_offset,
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
    let outline_width = number_value(&shape.outline_width, evaluation, expressions).max(0.0);
    let shadow_distance = number_value(&shape.shadow_distance, evaluation, expressions).max(0.0);
    let shadow_direction = number_value(&shape.shadow_direction_degrees, evaluation, expressions);
    let shadow_width = number_value(&shape.shadow_width, evaluation, expressions).max(0.0);
    let shadow_blur = number_value(&shape.shadow_blur, evaluation, expressions).max(0.0);
    let shadow_offset = panko_media::rotate_degrees(
        panko_media::polar_degrees(shadow_distance, shadow_direction),
        -rotation_degrees,
    );
    panko_media::decoration_outset(outline_width, shadow_offset, shadow_width, shadow_blur)
}

pub struct PreparedShape {
    pub canvas_size: CanvasSize,
    pub content_offset: panko::Vec2,
    shape: ShapeDraw,
    pub evaluation: shrimply_project_evaluation::VisualEvaluation,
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
        let shape = &self.shape;
        shape.shadow_color.a == 0
            || !generated::has_shadow(shape.shadow_offset, shape.shadow_width, shape.shadow_blur)
    }

    fn cache_key(&self) -> Option<CanvasContentKey> {
        if self.transition.is_some() {
            return None;
        }
        let ShapeDraw {
            shape,
            size,
            star_points,
            star_inner_radius,
            arrow_shaft_width,
            arrow_head_length,
            cross_arm_thickness,
            ellipse_inner_radius,
            ellipse_completion_degrees,
            fill,
            outline_color,
            outline_width,
            corner_radius,
            rounding_strategy,
            shadow_color,
            shadow_offset,
            shadow_width,
            shadow_blur,
        } = self.shape;
        Some(CanvasContentKey::Shape(RasterKey {
            kind: shape as u32,
            rounding: rounding_strategy as u32,
            star_points,
            geometry: [
                size.x,
                size.y,
                star_inner_radius,
                arrow_shaft_width,
                arrow_head_length,
                cross_arm_thickness,
                ellipse_inner_radius,
                ellipse_completion_degrees,
                outline_width,
                corner_radius,
                shadow_offset.x,
                shadow_offset.y,
                shadow_width,
                shadow_blur,
                self.content_offset.x,
                self.content_offset.y,
            ]
            .map(f32::to_bits),
            colors: [fill, outline_color, shadow_color].map(|color| color.to_rgba_u32()),
        }))
    }

    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<ika::gpu::canvas::Canvas, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        generated::VectorDrawing::draw_on(self, &canvas, operations)?;
        Ok(canvas)
    }
}

impl generated::VectorDrawing for PreparedShape {
    fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String> {
        let mut work = 1_048_576;
        let path = geometry::path(&self.shape);
        let path = draw::shake(&path, &effects::shaky_paths(operations), &mut work)?;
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
        let shape = &self.shape;
        let mut path = panko_geometry::morph_path(
            &geometry::path(shape),
            panko_geometry::MorphFillType::Winding,
        );
        for point in path
            .contours
            .iter_mut()
            .flat_map(|contour| contour.curves.iter_mut().flatten())
        {
            *point += self.content_offset;
        }
        use crate::vector_morph::MorphPaintLayer;
        let mut appearance = Vec::new();
        if shape.shadow_offset.length_squared() > f32::EPSILON
            || shape.shadow_width > 0.0
            || shape.shadow_blur > 0.0
        {
            appearance.push(MorphPaintLayer::shadow(
                shape.shadow_color.into(),
                shape.shadow_offset,
                shape.shadow_width,
                shape.shadow_blur,
            ));
        }
        appearance.push(MorphPaintLayer::fill(shape.fill.into()));
        if shape.outline_width > 0.0 {
            appearance.push(MorphPaintLayer::stroke(
                shape.outline_color.into(),
                shape.outline_width,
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
    shape_item: &ShapeItem,
    rotation: f32,
    eval: &TransformEvaluation,
    expression_cache: &mut TransformExpressionCache,
) -> ShapeDraw {
    ShapeDraw {
        shape: shape_item.shape.value_at(eval.local_time()),
        size: vec2_value(&shape_item.size, eval, expression_cache).max(panko::Vec2::splat(1.0)),
        star_points: shrimply_project_evaluation::resolve(
            &shape_item.star_points,
            eval,
            expression_cache,
        )
        .clamp(3, 32),
        star_inner_radius: number_value(
            &shape_item.star_inner_radius_percent,
            eval,
            expression_cache,
        )
        .clamp(5.0, 95.0)
            / 100.0,
        arrow_shaft_width: number_value(
            &shape_item.arrow_shaft_width_percent,
            eval,
            expression_cache,
        )
        .clamp(5.0, 95.0)
            / 100.0,
        arrow_head_length: number_value(
            &shape_item.arrow_head_length_percent,
            eval,
            expression_cache,
        )
        .clamp(5.0, 95.0)
            / 100.0,
        cross_arm_thickness: number_value(
            &shape_item.cross_arm_thickness_percent,
            eval,
            expression_cache,
        )
        .clamp(5.0, 95.0)
            / 100.0,
        ellipse_inner_radius: number_value(
            &shape_item.ellipse_inner_radius_percent,
            eval,
            expression_cache,
        )
        .clamp(0.0, 95.0)
            / 100.0,
        ellipse_completion_degrees: number_value(
            &shape_item.ellipse_completion_degrees,
            eval,
            expression_cache,
        )
        .clamp(0.0, 360.0),
        fill: shrimply_project_evaluation::resolve_color(&shape_item.fill, eval, expression_cache),
        outline_color: shrimply_project_evaluation::resolve_color(
            &shape_item.outline_color,
            eval,
            expression_cache,
        ),
        outline_width: number_value(&shape_item.outline_width, eval, expression_cache).max(0.0),
        corner_radius: number_value(&shape_item.corner_radius, eval, expression_cache).max(0.0),
        rounding_strategy: shape_item.rounding_strategy.value_at(eval.local_time()),
        shadow_color: shrimply_project_evaluation::resolve_color(
            &shape_item.shadow_color,
            eval,
            expression_cache,
        ),
        shadow_offset: panko_media::rotate_degrees(
            panko_media::polar_degrees(
                number_value(&shape_item.shadow_distance, eval, expression_cache).max(0.0),
                number_value(&shape_item.shadow_direction_degrees, eval, expression_cache),
            ),
            -rotation,
        ),
        shadow_width: number_value(&shape_item.shadow_width, eval, expression_cache).max(0.0),
        shadow_blur: number_value(&shape_item.shadow_blur, eval, expression_cache).max(0.0),
    }
}

fn draw_shadow(canvas: &Canvas, shape: &ShapeDraw, path: &Path, opacity: f32) {
    if shape.shadow_color.a == 0
        || opacity <= 0.
        || !generated::has_shadow(shape.shadow_offset, shape.shadow_width, shape.shadow_blur)
    {
        return;
    }
    let color = Color::<f32>::from(shape.shadow_color).alpha_multiply(opacity);
    canvas.save();
    canvas.translate(shape.shadow_offset);
    canvas.blur(shape.shadow_blur, || {
        effects::silhouette(canvas, path, color, shape.shadow_width)
    });
    canvas.restore();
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
                let partial = draw::trim(path, range, tolerance)?;
                canvas.stroke(&partial, trace.into(), line(width));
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
            let partial = draw::trim(path, 0. ..progress, tolerance)?;
            draw_shape(canvas, shape, &partial, 1.);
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

fn number_value(
    number: &TimelineValue<f32>,
    eval: &TransformEvaluation,
    expression_cache: &mut TransformExpressionCache,
) -> f32 {
    shrimply_project_evaluation::resolve_scalar(number, eval, expression_cache)
}

fn vec2_value(
    value: &TimelineValue<panko::Vec2>,
    eval: &TransformEvaluation,
    expression_cache: &mut TransformExpressionCache,
) -> panko::Vec2 {
    shrimply_project_evaluation::resolve_vec2(value, eval, expression_cache)
}
