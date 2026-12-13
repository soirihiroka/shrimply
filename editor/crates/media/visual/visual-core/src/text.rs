use std::{borrow::Cow, rc::Rc};

use crate::generated::{
    self, CanvasContentKey, GeneratedTransition, GeneratedVisual, TextMaskOperation,
    VectorOperation,
};
use crate::vector_effects as effects;
use ika::draw::{self, Corners, FillRule, Path, Rect, ResolvedShakyPath, StrokeOptions};
use ika::gpu::canvas::Canvas;
#[cfg(not(target_arch = "wasm32"))]
use ika::gpu::scene::LayerEffect;
#[cfg(not(target_arch = "wasm32"))]
use panko::Vec2;
use shrimply_project_document::project::{
    CanvasSize, Color, TextItem, TransitionSide, VideoItem, VisualTransitionKind,
};
use shrimply_project_evaluation::{
    TransformEvaluation, TransformExpressionCache, resolve_color, resolve_scalar, resolve_vec2,
};
use shrimply_visual_modifiers::text_mask::{
    SNAP_THRESHOLD, TextMaskDirection, TextMaskPartialMode,
};

pub fn prepare(
    canvas_size: CanvasSize,
    item: &VideoItem,
    evaluation: shrimply_project_evaluation::VisualEvaluation,
    transition: Option<GeneratedTransition>,
    expressions: &mut TransformExpressionCache,
) -> PreparedText {
    let shrimply_project_document::project::VideoItemContent::Text(text) = &item.content else {
        panic!("text preparation received non-text item")
    };
    let rotation_degrees =
        resolve_scalar(&item.transform.rotation_degrees, &evaluation, expressions);
    let content = shrimply_project_evaluation::resolve_text(&text.text, &evaluation, expressions);
    let draw = resolve_text_draw(text, &content, rotation_degrees, &evaluation, expressions);
    let layout_anchor = crate::text_layout::anchor(
        draw.layout.size,
        text.h_align.value_at(evaluation.local_time()),
        text.v_align.value_at(evaluation.local_time()),
    );
    let outset = panko_media::decoration_outset(
        draw.outline_width,
        draw.shadow_offset,
        draw.shadow_width,
        draw.shadow_blur,
    );
    let mut decoration = [
        outset[0].max(draw.padding.y),
        outset[1].max(draw.padding.x),
        outset[2].max(draw.padding.y),
        outset[3].max(draw.padding.x),
    ];
    generated::apply_transition_outset(&mut decoration, canvas_size, transition, true);
    let decoration_offset = panko::Vec2::new(decoration[3], decoration[0]);
    PreparedText {
        canvas_size,
        source_offset: panko_geometry::ComposedTransform2D {
            matrix: panko::Mat3::from_translation(-(layout_anchor + decoration_offset)),
        },
        content_offset: decoration_offset,
        draw,
        evaluation,
        transition,
    }
}

pub struct PreparedText {
    pub canvas_size: CanvasSize,
    pub source_offset: panko_geometry::ComposedTransform2D,
    content_offset: panko::Vec2,
    draw: TextDraw,
    pub evaluation: shrimply_project_evaluation::VisualEvaluation,
    transition: Option<GeneratedTransition>,
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct RasterKey {
    layout: u64,
    geometry: [u32; 10],
    colors: [u32; 4],
}

impl GeneratedVisual for PreparedText {
    fn supports_local_raster(&self) -> bool {
        let text = &self.draw;
        #[cfg(not(target_arch = "wasm32"))]
        if text.color_glyphs.is_some() {
            return false;
        }
        text.shadow_color.a == 0
            || !generated::has_shadow(text.shadow_offset, text.shadow_width, text.shadow_blur)
    }

    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Canvas, String> {
        self.record_with_masks(render_size, canvas_size, operations, &[])
    }

    fn cache_key(&self) -> Option<CanvasContentKey> {
        if self.transition.is_some() {
            return None;
        }
        let draw = &self.draw;
        Some(CanvasContentKey::Text(RasterKey {
            layout: draw.layout.revision,
            geometry: [
                draw.outline_width,
                draw.shadow_width,
                draw.shadow_blur,
                draw.shadow_offset.x,
                draw.shadow_offset.y,
                draw.background_roundness,
                draw.padding.x,
                draw.padding.y,
                self.content_offset.x,
                self.content_offset.y,
            ]
            .map(f32::to_bits),
            colors: [
                draw.fill_color,
                draw.background_color,
                draw.outline_color,
                draw.shadow_color,
            ]
            .map(|color| color.to_rgba_u32()),
        }))
    }
}

impl PreparedText {
    pub fn record_with_masks(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
        masks: &[TextMaskOperation],
    ) -> Result<Canvas, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        self.draw_with_masks(&canvas, operations, masks)?;
        Ok(canvas)
    }

    fn draw_with_masks(
        &self,
        canvas: &Canvas,
        operations: &[VectorOperation],
        masks: &[TextMaskOperation],
    ) -> Result<(), String> {
        let effects = effects::shaky_paths(operations);
        let mut work = 1_048_576;
        let trace = self.canvas_size.height.max(1) as f32 * (2. / 1080.);
        generated::draw_ika_operations(canvas, operations, &mut || {
            canvas.save();
            canvas.translate(self.content_offset);
            let result = TextRendering {
                canvas,
                text: &self.draw,
                transition: self.transition,
                trace,
            }
            .record(&effects, masks, &mut work);
            canvas.restore();
            result
        })
    }

    pub fn morph_scene(&self) -> Option<crate::vector_morph::MorphScene> {
        if self.draw.empty {
            return Some(crate::vector_morph::MorphScene {
                objects: Vec::new(),
                evaluation: self.evaluation.clone(),
                canvas_size: self.canvas_size,
            });
        }
        let draw = &self.draw;
        let to_morph = |path: &Path| {
            let mut morphed =
                panko_geometry::morph_path(path, panko_geometry::MorphFillType::Winding);
            for point in morphed
                .contours
                .iter_mut()
                .flat_map(|contour| contour.curves.iter_mut().flatten())
            {
                *point += self.content_offset;
            }
            morphed
        };
        use crate::vector_morph::MorphPaintLayer;
        let mut base_appearance = Vec::with_capacity(3);
        if generated::has_shadow(draw.shadow_offset, draw.shadow_width, draw.shadow_blur) {
            base_appearance.push(MorphPaintLayer::shadow(
                draw.shadow_color.into(),
                draw.shadow_offset,
                draw.shadow_width,
                draw.shadow_blur,
            ));
        }
        if draw.outline_width > 0.0 {
            base_appearance.push(MorphPaintLayer::stroke(
                draw.outline_color.into(),
                draw.outline_width,
            ));
        }
        base_appearance.push(MorphPaintLayer::fill(draw.fill_color.into()));

        let mut objects = Vec::with_capacity(draw.layout.subpaths.len() + 1);
        if draw.background_color.a > 0 {
            objects.push(crate::vector_morph::MorphObject {
                path: to_morph(&draw::box_path(
                    draw.background_bounds(),
                    Corners::Round(draw.background_roundness),
                )),
                appearance: vec![MorphPaintLayer::fill(draw.background_color.into())],
            });
        }
        objects.extend(
            draw.layout
                .subpaths
                .iter()
                .map(|path| crate::vector_morph::MorphObject {
                    path: to_morph(path),
                    appearance: base_appearance.clone(),
                }),
        );
        Some(crate::vector_morph::MorphScene {
            objects,
            evaluation: self.evaluation.clone(),
            canvas_size: self.canvas_size,
        })
    }
}

pub struct MaskedTextFrame<T, M> {
    pub frame: T,
    pub masks: M,
}

impl generated::VectorDrawing for MaskedTextFrame<PreparedText, Vec<TextMaskOperation>> {
    fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String> {
        self.frame.draw_with_masks(canvas, operations, &self.masks)
    }
}

impl<T: std::borrow::Borrow<PreparedText>, M: AsRef<[TextMaskOperation]>> GeneratedVisual
    for MaskedTextFrame<T, M>
{
    fn supports_local_raster(&self) -> bool {
        self.masks.as_ref().is_empty() && self.frame.borrow().supports_local_raster()
    }

    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Canvas, String> {
        self.frame.borrow().record_with_masks(
            render_size,
            canvas_size,
            operations,
            self.masks.as_ref(),
        )
    }

    fn cache_key(&self) -> Option<CanvasContentKey> {
        if !self.masks.as_ref().is_empty() {
            return None;
        }
        self.frame.borrow().cache_key()
    }
}

struct TextDraw {
    empty: bool,
    layout: Rc<crate::text_layout::TextLayout>,
    outline_width: f32,
    shadow_width: f32,
    shadow_blur: f32,
    shadow_offset: panko::Vec2,
    background_roundness: f32,
    padding: panko::Vec2,
    fill_color: Color<u8>,
    background_color: Color<u8>,
    outline_color: Color<u8>,
    shadow_color: Color<u8>,
    #[cfg(not(target_arch = "wasm32"))]
    color_glyphs: Option<crate::text_layout::ColorGlyphImage>,
}

// Resolve properties while the frame can still defer pending audio analysis.
// The destination canvas only consumes this immutable appearance/layout.
fn resolve_text_draw(
    text: &TextItem,
    content: &str,
    rotation: f32,
    evaluation: &TransformEvaluation,
    expressions: &mut TransformExpressionCache,
) -> TextDraw {
    let s = |expr: &mut TransformExpressionCache, v| resolve_scalar(v, evaluation, expr);
    let font_size = s(expressions, &text.font_size).max(1.0);
    let font_weight = s(expressions, &text.font_weight);
    let tracking = s(expressions, &text.tracking);
    let line_height = s(expressions, &text.line_height).max(f32::EPSILON);
    let outline_width = s(expressions, &text.outline_width).max(0.0);
    let shadow_offset = generated::shadow_offset(
        s(expressions, &text.shadow_distance),
        s(expressions, &text.shadow_direction_degrees),
        rotation,
    );
    let shadow_width = s(expressions, &text.shadow_width).max(0.0);
    let shadow_blur = s(expressions, &text.shadow_blur).max(0.0);
    let layout = crate::text_layout::layout(
        text,
        content,
        font_size,
        font_weight,
        tracking,
        line_height,
        evaluation.local_time(),
    );
    let empty = content.is_empty();
    let background_roundness = if empty {
        0.0
    } else {
        s(expressions, &text.background_roundness).max(0.0)
    };
    let padding =
        resolve_vec2(&text.background_padding, evaluation, expressions).max(panko::Vec2::ZERO);

    // Empty text has no glyph or background pixels, so unused appearance
    // expressions must not request analysis or fail an otherwise empty frame.
    let mut color = |value| {
        if empty {
            Color::TRANSPARENT
        } else {
            resolve_color(value, evaluation, expressions)
        }
    };
    let fill_color = color(&text.color);
    let background_color = color(&text.background_color);
    let outline_color = color(&text.outline_color);
    let shadow_color = color(&text.shadow_color);
    #[cfg(not(target_arch = "wasm32"))]
    let color_glyphs = (!empty).then(|| layout.color_glyphs(fill_color)).flatten();

    TextDraw {
        empty,
        layout,
        outline_width,
        shadow_width,
        shadow_blur,
        shadow_offset,
        background_roundness,
        padding,
        fill_color,
        background_color,
        outline_color,
        shadow_color,
        #[cfg(not(target_arch = "wasm32"))]
        color_glyphs,
    }
}

/// Text masks act inside the glyph layer rather than as outer canvas operations.
pub fn take_masks(operations: &mut Vec<VectorOperation>) -> Vec<TextMaskOperation> {
    let mut masks = Vec::new();
    operations.retain(|operation| {
        if let VectorOperation::TextMask(mask) = operation {
            masks.push(*mask);
            false
        } else {
            true
        }
    });
    masks
}

impl TextDraw {
    fn background_bounds(&self) -> Rect {
        let min = -self.padding;
        let max = self.layout.size + self.padding;
        Rect::new(min.to_array().into(), max.to_array().into())
    }
}

struct MaskDraw<'a> {
    path: Cow<'a, Path>,
    clip: Option<Rect>,
    alpha: f32,
}

struct TextRendering<'a> {
    canvas: &'a Canvas,
    text: &'a TextDraw,
    transition: Option<GeneratedTransition>,
    trace: f32,
}

impl TextRendering<'_> {
    fn record(
        &self,
        shaky: &[ResolvedShakyPath],
        masks: &[TextMaskOperation],
        work: &mut usize,
    ) -> Result<(), String> {
        let canvas = self.canvas;
        let text = self.text;
        if text.empty {
            return Ok(());
        }
        if text.background_color.a > 0 {
            canvas.rect(
                text.background_bounds(),
                Corners::Round(text.background_roundness),
                text.background_color.into(),
            );
        }
        if masks.is_empty() {
            return self.record_glyphs(shaky, work);
        }
        let mask = self.mask(masks, shaky, work)?;
        canvas.mask(
            || self.record_glyphs(shaky, work),
            || {
                for MaskDraw { path, clip, alpha } in mask {
                    let draw_mask = || {
                        canvas.save_layer(alpha);
                        self.shadow(&path, Color::WHITE);
                        self.stroke(&path, Color::WHITE, text.outline_width);
                        canvas.fill(&path, Color::WHITE, FillRule::NonZero);
                        canvas.restore();
                    };
                    if let Some(clip) = clip {
                        canvas.mask(draw_mask, || {
                            canvas.rect(clip, Corners::Round(0.), Color::WHITE)
                        });
                    } else {
                        draw_mask();
                    }
                }
            },
        )
    }

    fn record_glyphs(&self, shaky: &[ResolvedShakyPath], work: &mut usize) -> Result<(), String> {
        let layout = &self.text.layout;
        let Some(transition) = self.transition else {
            let path = draw::shake(&layout.path, shaky, work)?;
            self.paint(&path, 1.);
            return Ok(());
        };
        let paths = if transition.kind == VisualTransitionKind::Morph
            && transition.morph_unit == shrimply_project_document::project::MorphUnit::Word
        {
            &layout.word_subpaths
        } else {
            &layout.subpaths
        };
        let affected = paths
            .iter()
            .map(|path| draw::shake(path, shaky, work))
            .collect::<Result<Vec<_>, _>>()?;
        if transition.kind == VisualTransitionKind::Morph {
            return self.morph(transition, &affected);
        }
        let text = self.text;
        let trace_color = if text.outline_width > 0. {
            text.outline_color
        } else {
            text.fill_color
        };
        crate::shape::draw_vector_transition(
            self.canvas,
            &affected,
            None,
            transition,
            trace_color,
            self.trace,
            text.outline_width,
            |path, opacity| self.paint(path, opacity),
            |path, style, stroke_width| {
                self.shadow(path, text.shadow_color.alpha_multiply(style).into());
                self.stroke(path, trace_color.into(), stroke_width);
                self.fill(path, style);
            },
            work,
        )
    }

    fn mask<'a>(
        &'a self,
        masks: &[TextMaskOperation],
        shaky: &[ResolvedShakyPath],
        work: &mut usize,
    ) -> Result<Vec<MaskDraw<'a>>, String> {
        let text = self.text;
        let count = text.layout.mask_units.len();
        let [top, right, bottom, left] = panko_media::decoration_outset(
            text.outline_width,
            text.shadow_offset,
            text.shadow_width,
            text.shadow_blur,
        );
        let mut draws = Vec::new();
        for (index, unit) in text.layout.mask_units.iter().enumerate() {
            if unit.as_slice().is_empty() {
                continue;
            }
            let path = draw::shake(unit, shaky, work)?;
            let geometry = draw::bounds(&path);
            let bounds = draw::rect([
                geometry.min.x - left,
                geometry.min.y - top,
                geometry.max.x + right,
                geometry.max.y + bottom,
            ]);
            if let Some((clip, alpha)) = mask_coverage(masks, index, count, bounds) {
                draws.push(MaskDraw { path, clip, alpha });
            }
        }
        Ok(draws)
    }

    fn paint(&self, path: &Path, opacity: f32) {
        if opacity <= 0. {
            return;
        }
        let text = self.text;
        self.shadow(path, text.shadow_color.alpha_multiply(opacity).into());
        self.stroke(
            path,
            text.outline_color.alpha_multiply(opacity).into(),
            text.outline_width,
        );
        self.fill(path, opacity);
    }

    fn shadow(&self, path: &Path, color: Color) {
        let t = self.text;
        generated::draw_shadow(
            self.canvas,
            path,
            color,
            t.shadow_offset,
            t.shadow_width,
            t.shadow_blur,
        );
    }

    fn stroke(&self, path: &Path, color: Color, width: f32) {
        self.canvas
            .stroke(path, color, StrokeOptions::default().with_line_width(width));
    }

    fn fill(&self, path: &Path, opacity: f32) {
        let canvas = self.canvas;
        let color = self.text.fill_color.alpha_multiply(opacity);
        #[cfg(target_arch = "wasm32")]
        canvas.fill(path, color.into(), FillRule::NonZero);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(glyphs) = &self.text.color_glyphs else {
                canvas.fill(path, color.into(), FillRule::NonZero);
                return;
            };
            if color.a == 0 {
                return;
            }
            canvas.save_layer(1.);
            canvas.fill(path, color.into(), FillRule::NonZero);
            canvas.save_layer_with(1., LayerEffect::DestinationOut);
            canvas.fill(&glyphs.silhouette, Color::WHITE, FillRule::NonZero);
            canvas.restore();
            let [width, height] = glyphs.image.size().map(|side| side as f32);
            let end = glyphs.offset + Vec2::new(width, height);
            let bounds = Rect::new(glyphs.offset.to_array().into(), end.to_array().into());
            canvas.mask(
                || {
                    canvas.image(
                        bounds,
                        &glyphs.image,
                        f32::from(self.text.fill_color.a) / 255. * opacity,
                    )
                },
                || canvas.fill(path, Color::WHITE, FillRule::NonZero),
            );
            canvas.restore();
        }
    }

    fn morph(
        &self,
        transition: GeneratedTransition,
        paths: &[Cow<'_, Path>],
    ) -> Result<(), String> {
        const MORPH_GAP: f32 = 0.15;
        let Some(first) = paths.first() else {
            return Ok(());
        };
        let progress = match transition.side {
            TransitionSide::Intro => transition.progress,
            TransitionSide::Outro => 1. - transition.progress,
        }
        .clamp(0., 1.);
        if progress >= 1. - f32::EPSILON {
            for path in paths {
                self.paint(path, 1.);
            }
            return Ok(());
        }
        let stage_progress = progress * paths.len() as f32;
        let stage = (stage_progress.floor() as usize).min(paths.len() - 1);
        let interpolate = |progress| transition.interpolation.value(f64::from(progress)) as f32;
        if stage == 0 {
            self.paint(first, interpolate(stage_progress.fract()));
        } else {
            for path in &paths[..stage] {
                self.paint(path, 1.);
            }
            let progress = ((stage_progress.fract() - MORPH_GAP) / (1. - MORPH_GAP)).clamp(0., 1.);
            let head =
                effects::morph_path(&paths[stage - 1], &paths[stage], interpolate(progress))?;
            self.paint(&head, 1.);
        }
        Ok(())
    }
}

fn mask_coverage(
    masks: &[TextMaskOperation],
    index: usize,
    count: usize,
    bounds: Rect,
) -> Option<(Option<Rect>, f32)> {
    use TextMaskDirection::*;
    let mut alpha = 1.;
    let mut clip: Option<Rect> = None;
    for mask in masks {
        let index = if matches!(mask.direction, RightToLeft | BottomToTop) {
            count.saturating_sub(index + 1)
        } else {
            index
        };
        let progress =
            panko_media::lagged_transition_progress(mask.amount, index, count, 1.).clamp(0., 1.);
        match mask.partial_mode {
            TextMaskPartialMode::Fade => alpha *= progress,
            TextMaskPartialMode::Snap if progress < SNAP_THRESHOLD => return None,
            TextMaskPartialMode::Clip if progress <= 0. => return None,
            TextMaskPartialMode::Clip if progress < 1. => {
                let mut partial = bounds;
                let lerp = |a, b| panko_media::lerp(a, b, progress);
                match mask.direction {
                    LeftToRight => partial.max.x = lerp(bounds.min.x, bounds.max.x),
                    RightToLeft => partial.min.x = lerp(bounds.max.x, bounds.min.x),
                    TopToBottom => partial.max.y = lerp(bounds.min.y, bounds.max.y),
                    BottomToTop => partial.min.y = lerp(bounds.max.y, bounds.min.y),
                }
                clip = Some(match clip {
                    Some(previous) => previous.intersection(&partial)?,
                    None => partial,
                });
            }
            _ => {}
        }
    }
    (alpha > 0.).then_some((clip, alpha))
}
