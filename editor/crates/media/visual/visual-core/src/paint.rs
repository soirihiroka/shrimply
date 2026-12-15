use std::cell::RefCell;
use std::rc::Rc;

use crate::generated::{
    self, CanvasContentKey, GeneratedTransition, GeneratedVisual, VectorOperation,
};
use panko_geometry::MorphFillType;
use shrimply_paint_render as render;
use shrimply_project_document::project::{
    CanvasSize, DrawingFillMode, TransitionSide, VideoItem, VideoItemContent, VisualTransitionKind,
};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_paint_fill_options,
    resolve_paint_stroke_options, resolve_paint_texture_options,
};

const DRAWING_STROKE_PHASE: f32 = 0.8;

pub type Cache = Rc<RefCell<render::PaintCache>>;

pub fn prepare(
    canvas_size: CanvasSize,
    item: &VideoItem,
    evaluation: VisualEvaluation,
    transition: Option<GeneratedTransition>,
    expressions: &mut TransformExpressionCache,
    cache: Cache,
) -> Result<PreparedPaint, String> {
    let VideoItemContent::Paint(paint) = &item.content else {
        return Err("paint renderer received a non-paint visual".into());
    };
    let stroke_transform = shrimply_project_evaluation::resolve_transform(
        &paint.stroke_transform,
        &evaluation,
        expressions,
    );
    let palette: Vec<_> = paint
        .palette
        .iter()
        .map(|entry| render::ResolvedPaintPaletteEntry {
            color: shrimply_project_evaluation::resolve_color(
                &entry.color,
                &evaluation,
                expressions,
            ),
            texture: entry
                .texture
                .as_ref()
                .map(|texture| render::ResolvedPaintTexture {
                    image_path: texture.image_path.clone(),
                    options: resolve_paint_texture_options(texture, &evaluation, expressions),
                }),
        })
        .collect();
    let stroke_options = resolve_paint_stroke_options(&paint.stroke, &evaluation, expressions);
    let fill_options = resolve_paint_fill_options(&paint.fill, &evaluation, expressions);
    let drawing = shrimply_project_evaluation::resolve_paint_drawing(
        &paint.drawing,
        &evaluation,
        expressions,
        paint.palette.len(),
    );
    let path_offsets: Vec<_> = item
        .modifiers
        .iter()
        .filter(|m| m.enabled)
        .filter_map(|m| match &m.effect {
            shrimply_visual_modifiers::ModifierEffect::Vector(v) => match &**v {
                shrimply_visual_modifiers::VectorModifierEffect::PathOffset(effect) => {
                    Some(shrimply_project_evaluation::resolve_path_offset_modifier(
                        effect,
                        &evaluation,
                        expressions,
                    ))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();

    let canvas = panko::Vec2::new(
        canvas_size.width.max(1) as f32,
        canvas_size.height.max(1) as f32,
    );
    let prepared = {
        let mut cache = cache.borrow_mut();
        for entry in &palette {
            if let Some(texture) = &entry.texture {
                render::prepare_texture(&mut cache, texture)?;
            }
        }
        render::prepare_frame(
            &mut cache,
            (&drawing, paint.revision),
            &stroke_options,
            fill_options,
            &path_offsets,
            stroke_transform,
            canvas,
        )
    };

    let reveal = transition
        .filter(|t| t.kind == VisualTransitionKind::Drawing)
        .map(|t| drawing_reveal(&prepared, t));

    Ok(PreparedPaint {
        canvas_size,
        cache,
        prepared,
        evaluation,
        palette,
        reveal,
    })
}

pub struct PreparedPaint {
    pub canvas_size: CanvasSize,
    cache: Cache,
    prepared: render::PreparedPaintFrame,
    pub evaluation: VisualEvaluation,
    palette: Vec<render::ResolvedPaintPaletteEntry>,
    reveal: Option<PaintReveal>,
}

struct PaintReveal {
    stroke_progress: Vec<f32>,
    fill_opacity: Vec<f32>,
}

impl GeneratedVisual for PreparedPaint {
    fn cache_key(&self) -> Option<CanvasContentKey> {
        if self.reveal.is_some() || self.palette.iter().any(|entry| entry.texture.is_some()) {
            return None;
        }
        Some(CanvasContentKey::Paint(
            self.prepared.revision,
            self.palette.iter().map(|e| e.color.to_rgba_u32()).collect(),
        ))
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

impl generated::VectorDrawing for PreparedPaint {
    fn draw_on(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        operations: &[VectorOperation],
    ) -> Result<(), String> {
        let shaky = crate::vector_effects::shaky_paths(operations);
        generated::draw_ika_operations(canvas, operations, &mut || {
            render::draw(
                &mut self.cache.borrow_mut(),
                canvas,
                &self.prepared,
                render::ResolvedPaintAppearance {
                    palette: &self.palette,
                    reveal: self.reveal.as_ref().map(|r| render::PaintReveal {
                        stroke_progress: &r.stroke_progress,
                        fill_opacity: &r.fill_opacity,
                    }),
                },
                &shaky,
            )
        })
    }
}

impl PreparedPaint {
    pub fn morph_scene(&self) -> Option<crate::vector_morph::MorphScene> {
        let mut cache = self.cache.borrow_mut();
        let fill_paths = render::prepare_fill_paths(&mut cache, &self.prepared.geometry);
        let stroke_paths = render::prepare_stroke_paths(&mut cache, &self.prepared.outlines);
        let items = self
            .prepared
            .geometry
            .fills
            .iter()
            .zip(fill_paths.iter())
            .map(|(fill, path)| (fill.color_index, path, MorphFillType::EvenOdd))
            .chain(
                self.prepared
                    .outlines
                    .outlines
                    .iter()
                    .zip(stroke_paths.iter())
                    .map(|(outline, path)| (outline.color_index, path, MorphFillType::Winding)),
            );
        let mut objects = Vec::with_capacity(fill_paths.len() + stroke_paths.len());
        for (color_index, path, fill_type) in items {
            let entry = self.palette.get(color_index)?;
            let mut paint = crate::vector_morph::MorphPaintLayer::fill(entry.color.into());
            paint.pattern = entry
                .texture
                .as_ref()
                .map(|t| render::prepare_texture(&mut cache, t).map(|t| t.pattern()))
                .transpose()
                .ok()?;
            objects.push(crate::vector_morph::MorphObject {
                path: panko_geometry::morph_path(path, fill_type),
                appearance: vec![paint],
            });
        }
        Some(crate::vector_morph::MorphScene {
            objects,
            evaluation: self.evaluation.clone(),
            canvas_size: self.canvas_size,
        })
    }
}

fn drawing_reveal(
    frame: &render::PreparedPaintFrame,
    transition: GeneratedTransition,
) -> PaintReveal {
    let reveal_progress = match transition.side {
        TransitionSide::Intro => transition.progress,
        TransitionSide::Outro => 1.0 - transition.progress,
    }
    .clamp(0.0, 1.0);
    let has_strokes = !frame.geometry.centerlines.is_empty();
    let fill_count = frame.geometry.fills.len();
    let has_fills = fill_count > 0;
    let ease = |p: f32| transition.interpolation.value(f64::from(p)) as f32;
    let stroke_phase_end =
        if has_strokes && has_fills && transition.drawing_fill_mode != DrawingFillMode::Direct {
            DRAWING_STROKE_PHASE
        } else {
            1.0
        };
    let lengths: Vec<_> = frame
        .geometry
        .centerlines
        .iter()
        .map(|c| {
            c.stroke_points
                .last()
                .map_or(0.0, |p| p.running_length)
                .max(c.width.abs())
        })
        .collect();
    let stroke_progress = panko_media::drawing_stroke_progresses(
        (reveal_progress / stroke_phase_end).clamp(0.0, 1.0),
        &lengths,
        transition.drawing_stroke_length_weight,
        transition.drawing_stroke_overlap,
    )
    .into_iter()
    .map(ease)
    .collect();

    let fill_start = if has_strokes && has_fills {
        DRAWING_STROKE_PHASE
    } else {
        0.0
    };
    let fill_progress = ((reveal_progress - fill_start) / (1.0 - fill_start)).clamp(0.0, 1.0);
    let fill_opacity = match transition.drawing_fill_mode {
        DrawingFillMode::Direct => {
            vec![f32::from(u8::from(!has_strokes || reveal_progress >= 1.0)); fill_count]
        }
        DrawingFillMode::FadeTogether => vec![ease(fill_progress); fill_count],
        DrawingFillMode::FadeSequentially => (0..fill_count)
            .map(|index| {
                ease(
                    panko_media::lagged_transition_progress(fill_progress, index, fill_count, 1.0)
                        .clamp(0.0, 1.0),
                )
            })
            .collect(),
    };
    PaintReveal {
        stroke_progress,
        fill_opacity,
    }
}
