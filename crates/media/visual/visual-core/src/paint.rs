use std::cell::RefCell;
use std::rc::Rc;

use crate::generated::{self, GeneratedTransition, GeneratedVisual, VectorOperation};
use ika::gpu::canvas::Canvas as IkaCanvas;
use panko::{Affine2, Vec2};
use panko_geometry::MorphFillType;
use shrimply_paint_render::{ResolvedPaintAppearance, ResolvedShakyPath};
use shrimply_project_document::project::{
    CanvasSize, DrawingFillMode, PaintTextureOptions, TransitionSide, VideoItem, VideoItemContent,
    VisualTransitionKind,
};
use shrimply_project_evaluation::{
    TransformEvaluation, TransformExpressionCache, VisualEvaluation, resolve_paint_fill_options,
    resolve_paint_stroke_options, resolve_paint_texture_options,
};
use skia_safe::Canvas;

const DRAWING_STROKE_PHASE: f32 = 0.8;

pub fn prepare(
    canvas_size: CanvasSize,
    surface_size: CanvasSize,
    item: &VideoItem,
    evaluation: VisualEvaluation,
    transition: Option<GeneratedTransition>,
    expressions: &mut TransformExpressionCache,
    cache: Rc<RefCell<shrimply_paint_render::PaintCache>>,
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
        .map(|entry| {
            let color =
                shrimply_project_evaluation::resolve_color(&entry.color, &evaluation, expressions);
            let texture = resolve_texture(entry.texture.as_ref(), &evaluation, expressions);
            shrimply_paint_render::ResolvedPaintPaletteEntry { color, texture }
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
        .filter(|modifier| modifier.enabled)
        .filter_map(|modifier| {
            let shrimply_visual_modifiers::ModifierEffect::Vector(effect) = &modifier.effect else {
                return None;
            };
            let shrimply_visual_modifiers::VectorModifierEffect::PathOffset(effect) = &**effect
            else {
                return None;
            };
            Some(shrimply_project_evaluation::resolve_path_offset_modifier(
                effect,
                &evaluation,
                expressions,
            ))
        })
        .collect();

    let canvas = panko::Vec2::new(
        canvas_size.width.max(1) as f32,
        canvas_size.height.max(1) as f32,
    );
    let prepared = {
        let mut cache = cache.borrow_mut();
        for entry in &palette {
            preflight_texture(&mut cache, entry.texture.as_ref())?;
        }
        shrimply_paint_render::prepare_frame(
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
        .filter(|transition| transition.kind == VisualTransitionKind::Drawing)
        .map(|transition| drawing_reveal(&prepared, transition));

    Ok(PreparedPaint {
        canvas_size,
        surface_size,
        cache,
        prepared,
        evaluation,
        palette,
        reveal,
        draw_error: RefCell::new(None),
    })
}

pub struct PreparedPaint {
    pub canvas_size: CanvasSize,
    pub surface_size: CanvasSize,
    cache: Rc<RefCell<shrimply_paint_render::PaintCache>>,
    prepared: shrimply_paint_render::PreparedPaintFrame,
    pub evaluation: VisualEvaluation,
    palette: Vec<shrimply_paint_render::ResolvedPaintPaletteEntry>,
    reveal: Option<PaintReveal>,
    draw_error: RefCell<Option<String>>,
}

struct PaintReveal {
    stroke_progress: Vec<f32>,
    fill_opacity: Vec<f32>,
}

impl GeneratedVisual for PreparedPaint {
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
        _evaluation: &TransformEvaluation,
        _expressions: &mut TransformExpressionCache,
        _path_effect: Option<&skia_safe::PathEffect>,
    ) {
        // The transition host still exposes a Skia canvas. Present the
        // prepared bitmap there while its caller migrates to rasterize_ika.
        if let Err(error) = self.draw_legacy_canvas(canvas) {
            *self.draw_error.borrow_mut() = Some(error.to_string());
        }
    }
}

impl PreparedPaint {
    pub fn rasterize(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Vec<u8>, String> {
        let [width, height] = generated::size(render_size);
        let [canvas_width, canvas_height] = generated::size(canvas_size);
        let canvas = IkaCanvas::new([width, height]);
        canvas.transform(Affine2::from_scale(Vec2::new(
            width as f32 / canvas_width as f32,
            height as f32 / canvas_height as f32,
        )));
        let shaky = operations
            .iter()
            .filter_map(|operation| match *operation {
                VectorOperation::ShakyPath {
                    amplitude,
                    step_size,
                    seed,
                } => Some(ResolvedShakyPath {
                    amplitude,
                    step_size,
                    seed,
                }),
                _ => None,
            })
            .collect::<Vec<_>>();
        generated::draw_ika_operations(&canvas, operations, &mut || self.draw_on(&canvas, &shaky))?;
        generated::read_ika_canvas(&canvas)
    }

    fn draw_on(&self, canvas: &IkaCanvas, effects: &[ResolvedShakyPath]) -> Result<(), String> {
        shrimply_paint_render::draw(
            &mut self.cache.borrow_mut(),
            canvas,
            &self.prepared,
            ResolvedPaintAppearance {
                palette: &self.palette,
                reveal: self
                    .reveal
                    .as_ref()
                    .map(|reveal| shrimply_paint_render::PaintReveal {
                        stroke_progress: &reveal.stroke_progress,
                        fill_opacity: &reveal.fill_opacity,
                    }),
            },
            effects,
        )
    }

    fn draw_legacy_canvas(&self, canvas: &Canvas) -> Result<(), String> {
        let pixels = self.rasterize(self.canvas_size, self.canvas_size, &[])?;
        generated::present_ika_pixels(canvas, self.canvas_size, &pixels)
    }

    pub fn morph_scene(&self) -> Option<crate::vector_morph::MorphScene> {
        let mut cache = self.cache.borrow_mut();
        let fill_paths =
            shrimply_paint_render::prepare_fill_paths(&mut cache, &self.prepared.geometry);
        let stroke_paths =
            shrimply_paint_render::prepare_stroke_paths(&mut cache, &self.prepared.outlines);
        let mut objects = Vec::with_capacity(fill_paths.len() + stroke_paths.len());
        for (fill, path) in self.prepared.geometry.fills.iter().zip(fill_paths.iter()) {
            let paint = morph_paint(&mut cache, self.palette.get(fill.color_index)?).ok()?;
            objects.push(crate::vector_morph::MorphObject {
                path: shrimply_paint_render::morph_path(path, MorphFillType::EvenOdd),
                appearance: vec![paint],
            });
        }
        for (outline, path) in self
            .prepared
            .outlines
            .outlines
            .iter()
            .zip(stroke_paths.iter())
        {
            let paint = morph_paint(&mut cache, self.palette.get(outline.color_index)?).ok()?;
            objects.push(crate::vector_morph::MorphObject {
                path: shrimply_paint_render::morph_path(path, MorphFillType::Winding),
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

fn morph_paint(
    cache: &mut shrimply_paint_render::PaintCache,
    entry: &shrimply_paint_render::ResolvedPaintPaletteEntry,
) -> Result<crate::vector_morph::MorphPaintLayer, String> {
    let mut paint = crate::vector_morph::MorphPaintLayer::fill(entry.color.into());
    paint.pattern = entry
        .texture
        .as_ref()
        .map(|texture| {
            shrimply_paint_render::prepare_texture(cache, texture).map(|texture| texture.pattern())
        })
        .transpose()?;
    Ok(paint)
}

fn drawing_reveal(
    frame: &shrimply_paint_render::PreparedPaintFrame,
    transition: GeneratedTransition,
) -> PaintReveal {
    let reveal_progress = match transition.side {
        TransitionSide::Intro => transition.progress,
        TransitionSide::Outro => 1.0 - transition.progress,
    }
    .clamp(0.0, 1.0);
    let has_strokes = !frame.geometry.centerlines.is_empty();
    let has_fills = !frame.geometry.fills.is_empty();
    let fades = transition.drawing_fill_mode != DrawingFillMode::Direct;
    let stroke_phase_end = if has_strokes && has_fills && fades {
        DRAWING_STROKE_PHASE
    } else {
        1.0
    };
    let stroke_phase = (reveal_progress / stroke_phase_end).clamp(0.0, 1.0);
    let lengths: Vec<_> = frame
        .geometry
        .centerlines
        .iter()
        .map(|centerline| {
            centerline
                .stroke_points
                .last()
                .map_or(0.0, |point| point.running_length)
                .max(centerline.width.abs())
        })
        .collect();
    let stroke_progress = panko_media::drawing_stroke_progresses(
        stroke_phase,
        &lengths,
        transition.drawing_stroke_length_weight,
        transition.drawing_stroke_overlap,
    )
    .into_iter()
    .map(|progress| transition.interpolation.value(f64::from(progress)) as f32)
    .collect();

    let fill_opacity = match transition.drawing_fill_mode {
        DrawingFillMode::Direct => {
            let threshold = if has_strokes { 1.0 } else { 0.0 };
            let opacity = if reveal_progress >= threshold {
                1.0
            } else {
                0.0
            };
            vec![opacity; frame.geometry.fills.len()]
        }
        DrawingFillMode::FadeTogether | DrawingFillMode::FadeSequentially => {
            let fill_start = if has_strokes && has_fills {
                DRAWING_STROKE_PHASE
            } else {
                0.0
            };
            let fill_progress =
                ((reveal_progress - fill_start) / (1.0 - fill_start)).clamp(0.0, 1.0);
            (0..frame.geometry.fills.len())
                .map(|index| {
                    let progress = match transition.drawing_fill_mode {
                        DrawingFillMode::FadeTogether => fill_progress,
                        DrawingFillMode::FadeSequentially => {
                            panko_media::lagged_transition_progress(
                                fill_progress,
                                index,
                                frame.geometry.fills.len(),
                                1.0,
                            )
                            .clamp(0.0, 1.0)
                        }
                        DrawingFillMode::Direct => unreachable!(),
                    };
                    transition.interpolation.value(f64::from(progress)) as f32
                })
                .collect()
        }
    };
    PaintReveal {
        stroke_progress,
        fill_opacity,
    }
}

fn resolve_texture(
    texture: Option<&PaintTextureOptions>,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Option<shrimply_paint_render::ResolvedPaintTexture> {
    texture.map(|texture| shrimply_paint_render::ResolvedPaintTexture {
        image_path: texture.image_path.clone(),
        options: resolve_paint_texture_options(texture, evaluation, expressions),
    })
}

fn preflight_texture(
    cache: &mut shrimply_paint_render::PaintCache,
    texture: Option<&shrimply_paint_render::ResolvedPaintTexture>,
) -> Result<(), String> {
    if let Some(texture) = texture {
        shrimply_paint_render::prepare_texture(cache, texture)?;
    }
    Ok(())
}
