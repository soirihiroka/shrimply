//! Rasterization of retained native vectors through the Ika canvas.
use ika::gpu::canvas::{Canvas, Operation};
pub use ika::gpu::scene::Region;
use shrimply_project_document::project::CanvasSize;
use shrimply_project_evaluation::TransformExpressionCache;
use shrimply_visual_modifiers::text_mask::{TextMaskDirection, TextMaskPartialMode};
use std::num::NonZeroU32;

/// Notification that a prepared visual source revision is available.
pub type SourceWake = std::sync::Arc<dyn Fn() + Send + Sync>;

#[cfg(not(target_arch = "wasm32"))]
pub fn sampling(
    configured: shrimply_render_core::VideoSampleMethod,
    content_accurate: bool,
) -> shrimply_render_core::VideoSampleMethod {
    use shrimply_render_core::VideoSampleMethod;
    if content_accurate || configured == VideoSampleMethod::Nearest {
        configured
    } else {
        VideoSampleMethod::Bilinear
    }
}

pub trait GeneratedVisual {
    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<ika::gpu::canvas::Canvas, String>;

    fn cache_key(&self) -> Option<CanvasContentKey> {
        None
    }

    fn supports_local_raster(&self) -> bool {
        false
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub enum Source {
    Canvas(Box<dyn GeneratedVisual>),
    Ebi(crate::ebi::RecordedVisual),
}

#[cfg(not(target_arch = "wasm32"))]
pub struct GeneratedFrame {
    pub visual: Source,
    pub operations: Vec<VectorOperation>,
    pub render_size: CanvasSize,
    pub canvas_size: CanvasSize,
    pub viewport_raster: bool,
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub enum CanvasContentKey {
    Text(crate::text::RasterKey),
    Shape(crate::shape::RasterKey),
    Svg(u64, [u32; 2]),
    Paint(u64, Box<[u32]>),
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct CanvasKey {
    content: CanvasContentKey,
    dimensions: [[u32; 2]; 2],
    transform: [u32; 9],
    extent: CanvasExtent,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum CanvasExtent {
    Full,
    Tight,
    Tiled,
    LocalRaster,
}

pub type CanvasRecording = (Canvas, Region);
pub type CanvasCache<T> = ika::gpu::scene::RetainedLayers<CanvasKey, T>;

#[cfg(not(target_arch = "wasm32"))]
impl GeneratedFrame {
    pub fn canvas_bounds_supported(&self) -> bool {
        matches!(self.visual, Source::Canvas(_))
    }

    pub fn canvas_key(&self, extent: CanvasExtent) -> Option<CanvasKey> {
        let transform = self.canvas_transform()?;
        self.canvas_key_at(extent, transform)
    }

    pub fn canvas_transform(&self) -> Option<panko::Mat3> {
        match self.operations.as_slice() {
            [] => Some(panko::Mat3::IDENTITY),
            [VectorOperation::Canvas(Operation::Transform(matrix))] => Some(*matrix),
            _ => None,
        }
    }

    pub fn canvas_key_at(&self, extent: CanvasExtent, transform: panko::Mat3) -> Option<CanvasKey> {
        let Source::Canvas(visual) = &self.visual else {
            return None;
        };
        if extent == CanvasExtent::LocalRaster && !visual.supports_local_raster() {
            return None;
        }
        let content = visual.cache_key()?;
        Some(CanvasKey {
            content,
            dimensions: [size(self.render_size), size(self.canvas_size)],
            transform: transform.to_cols_array().map(f32::to_bits),
            extent,
        })
    }

    pub fn record_local_canvas(
        &self,
        transform: panko::Mat3,
    ) -> Result<Option<CanvasRecording>, String> {
        let Source::Canvas(visual) = &self.visual else {
            return Ok(None);
        };
        let canvas = visual.record(
            self.render_size,
            self.canvas_size,
            &[Operation::Transform(transform).into()],
        )?;
        let Some(region) = canvas.content_region()? else {
            return Ok(None);
        };
        let size = canvas.size();
        // A transparent texel around the complete source protects filtering.
        // Fall back to the original vector when the local raster would crop it.
        if (0..2).any(|axis| {
            region.origin[axis] == 0 || region.origin[axis] + region.size[axis] >= size[axis]
        }) {
            return Ok(None);
        }
        let region = Region {
            origin: region.origin.map(|value| value - 1),
            size: region.size.map(|value| value + 2),
        };
        Ok(Some((canvas, region)))
    }

    pub fn record_canvas(&self, extent: CanvasExtent) -> Result<Option<CanvasRecording>, String> {
        let Source::Canvas(visual) = &self.visual else {
            return Ok(None);
        };
        let canvas = visual.record(self.render_size, self.canvas_size, &self.operations)?;
        let region = canvas_region(&canvas, extent)?;
        Ok(Some((canvas, region)))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn canvas_region(canvas: &Canvas, extent: CanvasExtent) -> Result<Region, String> {
    const TARGET_ALIGNMENT: NonZeroU32 = NonZeroU32::new(64).unwrap();
    if extent == CanvasExtent::Full {
        return Ok(Region::full(canvas.size()));
    }
    let Some(region) = canvas.content_region()? else {
        // Empty, transparent recordings have no native surface of their own.
        return Ok(Region::full([1, 1]));
    };
    Ok(if extent == CanvasExtent::Tiled {
        region.padded_to(TARGET_ALIGNMENT, canvas.size())
    } else {
        region
    })
}

#[derive(Clone, PartialEq)]
pub enum VectorOperation {
    Canvas(Operation),
    ShakyPath {
        amplitude: f32,
        step_size: f32,
        seed: u32,
    },
    TextMask(TextMaskOperation),
}

impl From<Operation> for VectorOperation {
    fn from(operation: Operation) -> Self {
        Self::Canvas(operation)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct TextMaskOperation {
    pub amount: f32,
    pub partial_mode: TextMaskPartialMode,
    pub direction: TextMaskDirection,
}

#[derive(Clone, Copy)]
pub struct GeneratedTransition {
    pub kind: shrimply_project_document::project::VisualTransitionKind,
    pub side: shrimply_project_document::project::TransitionSide,
    pub progress: f32,
    pub interpolation: shrimply_project_document::project::Interpolation,
    pub ordering: shrimply_project_document::project::WriteOrdering,
    pub drawing_stroke_overlap: f32,
    pub drawing_stroke_length_weight: f32,
    pub drawing_fill_mode: shrimply_project_document::project::DrawingFillMode,
    pub morph_unit: shrimply_project_document::project::MorphUnit,
    pub effect_amount: f32,
    pub effect_detail: f32,
    pub effect_angle_degrees: f32,
    pub effect_fade: bool,
    pub effect_seed: u32,
}

pub(crate) fn has_shadow(offset: panko::Vec2, width: f32, blur: f32) -> bool {
    !(offset.length_squared() <= f32::EPSILON && width <= 0. && blur <= 0.)
}

pub(crate) fn draw_shadow(
    canvas: &Canvas,
    path: &ika::draw::Path,
    color: panko::Color,
    offset: panko::Vec2,
    width: f32,
    blur: f32,
) {
    if color.a <= 0. || !has_shadow(offset, width, blur) {
        return;
    }
    canvas.save();
    canvas.translate(offset);
    canvas.blur(blur, || {
        crate::vector_effects::silhouette(canvas, path, color, width)
    });
    canvas.restore();
}

pub(crate) fn apply_transition_outset(
    decoration: &mut [f32; 4],
    canvas_size: CanvasSize,
    transition: Option<GeneratedTransition>,
    include_morph: bool,
) {
    use VisualTransitionKind::*;
    let Some(kind) = transition.map(|t| t.kind) else {
        return;
    };
    let trace_outset = match kind {
        FacetAssembly => canvas_size.width.max(canvas_size.height).max(1) as f32 * 0.3,
        Coalesce | SoftRefraction | MorphologicalResolve | Diffusion | ReverseDiffusion => {
            canvas_size.width.max(canvas_size.height).max(1) as f32 * 0.05
        }
        Write | Create | ContourCurrent | LivingFill => canvas_size.height.max(1) as f32 / 1080.0,
        Morph if include_morph => canvas_size.height.max(1) as f32 / 1080.0,
        _ => return,
    };
    for edge in decoration {
        *edge = edge.max(trace_outset);
    }
}

pub(crate) fn shadow_offset(distance: f32, direction: f32, rotation_degrees: f32) -> panko::Vec2 {
    panko_media::rotate_degrees(
        panko_media::polar_degrees(distance.max(0.0), direction),
        -rotation_degrees,
    )
}

pub(crate) fn size(size: CanvasSize) -> [u32; 2] {
    [size.width.max(1), size.height.max(1)]
}

pub(crate) fn ika_canvas(render: CanvasSize, logical: CanvasSize) -> ika::gpu::canvas::Canvas {
    use panko::{Affine2, Vec2};
    let dimensions = size(render);
    let render = Vec2::from_array(dimensions.map(|side| side as f32));
    let logical = Vec2::from_array(size(logical).map(|side| side as f32));
    let canvas = ika::gpu::canvas::Canvas::new(dimensions);
    canvas.transform(Affine2::from_scale(render / logical));
    canvas
}

pub(crate) fn draw_ika_operations(
    canvas: &ika::gpu::canvas::Canvas,
    operations: &[VectorOperation],
    draw: &mut impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let operations = operations
        .iter()
        .filter_map(|operation| match operation {
            VectorOperation::Canvas(operation) => Some(Ok(operation.clone())),
            VectorOperation::ShakyPath { .. } => None,
            VectorOperation::TextMask(_) => Some(Err("TextMask requires a text source".into())),
        })
        .collect::<Result<Vec<_>, String>>()?;
    canvas.draw_operations(&operations, draw)
}

use shrimply_project_document::project::{Time, TransitionSide, VideoItem, VisualTransitionKind};

pub fn transition(item: &VideoItem, position: Time, scene_3d: bool) -> Option<GeneratedTransition> {
    (!scene_3d)
        .then(|| crate::transition::active_visual_transition(item, position))
        .flatten()
        .and_then(|(side, transition, _, progress)| {
            matches!(
                transition.kind,
                VisualTransitionKind::Morph
                    | VisualTransitionKind::Write
                    | VisualTransitionKind::Drawing
                    | VisualTransitionKind::Create
                    | VisualTransitionKind::FacetAssembly
                    | VisualTransitionKind::Coalesce
                    | VisualTransitionKind::ContourCurrent
                    | VisualTransitionKind::SoftRefraction
                    | VisualTransitionKind::MorphologicalResolve
                    | VisualTransitionKind::LivingFill
                    | VisualTransitionKind::Diffusion
                    | VisualTransitionKind::ReverseDiffusion
            )
            .then_some(GeneratedTransition {
                kind: transition.kind,
                side,
                progress,
                interpolation: transition.interpolation,
                ordering: transition.write_ordering,
                drawing_stroke_overlap: transition.drawing_stroke_overlap,
                drawing_stroke_length_weight: transition.drawing_stroke_length_weight,
                drawing_fill_mode: transition.drawing_fill_mode,
                morph_unit: transition.morph_unit,
                effect_amount: transition.effect_amount,
                effect_detail: transition.effect_detail,
                effect_angle_degrees: transition.effect_angle_degrees,
                effect_fade: transition.effect_fade,
                effect_seed: if transition.effect_evolve_seed {
                    let start = match side {
                        TransitionSide::Intro => item.start,
                        TransitionSide::Outro => item.end.saturating_sub(transition.duration),
                    };
                    panko_media::seed_at_frequency(
                        position.saturating_sub(start),
                        transition.effect_seed_frequency,
                    )
                } else {
                    19
                },
            })
        })
}

pub fn render_canvas(
    item: &VideoItem,
    native: CanvasSize,
    evaluation: &shrimply_project_evaluation::VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> CanvasSize {
    const MAX_RENDER_DIMENSION: f32 = 16_384.0;
    item.modifiers
        .iter()
        .filter(|modifier| modifier.enabled)
        .find_map(|modifier| match &modifier.effect {
            shrimply_visual_modifiers::ModifierEffect::Rasterize(effect) => Some(effect),
            _ => None,
        })
        .map(|effect| {
            let size =
                shrimply_project_evaluation::resolve_vec2(effect.size(), evaluation, expressions);
            shrimply_project_document::project::CanvasSize {
                width: if size.x > 0.0 {
                    size.x.round().clamp(1.0, MAX_RENDER_DIMENSION) as u32
                } else {
                    native.width
                },
                height: if size.y > 0.0 {
                    size.y.round().clamp(1.0, MAX_RENDER_DIMENSION) as u32
                } else {
                    native.height
                },
            }
        })
        .unwrap_or_else(|| item.rendered_canvas_size(native))
}

pub trait VectorDrawing: GeneratedVisual {
    fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String>;
}

pub struct PreparedVector {
    pub visual: Box<dyn VectorDrawing>,
    pub offset: panko_geometry::ComposedTransform2D,
    pub morph_scene: Option<crate::vector_morph::MorphScene>,
}

pub fn prepare_vector(
    native: CanvasSize,
    item: &VideoItem,
    evaluation: shrimply_project_evaluation::VisualEvaluation,
    transition: Option<GeneratedTransition>,
    expressions: &mut TransformExpressionCache,
    masks: Vec<TextMaskOperation>,
    morph_endpoint: bool,
) -> Result<PreparedVector, String> {
    use panko_geometry::ComposedTransform2D;
    use shrimply_project_document::project::VideoItemContent;
    let (visual, offset, morph_scene): (Box<dyn VectorDrawing>, _, _) = match &item.content {
        VideoItemContent::Shape(_) => {
            if !masks.is_empty() {
                return Err("TextMask requires a text source".into());
            }
            let shape = crate::shape::prepare(native, item, evaluation, transition, expressions);
            let offset = ComposedTransform2D {
                matrix: panko::Mat3::from_translation(-shape.content_offset),
            };
            let morph_scene = morph_endpoint.then(|| shape.morph_scene()).flatten();
            (Box::new(shape), offset, morph_scene)
        }
        VideoItemContent::Text(_) => {
            let text = crate::text::prepare(native, item, evaluation, transition, expressions);
            let offset = text.source_offset;
            let morph_scene = (morph_endpoint && masks.is_empty())
                .then(|| text.morph_scene())
                .flatten();
            (
                Box::new(crate::text::MaskedTextFrame { frame: text, masks }),
                offset,
                morph_scene,
            )
        }

        _ => return Err("Expected a shape or text item".into()),
    };
    Ok(PreparedVector {
        visual,
        offset,
        morph_scene,
    })
}
