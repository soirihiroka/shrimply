//! Rasterization of retained native vectors through the Ika canvas.
use ika::gpu::canvas::{Canvas, Operation};
pub use ika::gpu::scene::Region;
use shrimply_project_document::project::{
    CanvasSize, DrawingFillMode, Interpolation, MorphUnit, Time, TransitionSide, VideoItem,
    VideoItemContent, VisualTransitionKind, WriteOrdering,
};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_visual_modifiers::text_mask::{TextMaskDirection, TextMaskPartialMode};
#[cfg(not(target_arch = "wasm32"))]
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
    ) -> Result<Canvas, String>;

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
        self.canvas_key_at(extent, self.canvas_transform()?)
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
        Some(CanvasKey {
            content: visual.cache_key()?,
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
        let bounds = canvas.size();
        // A transparent texel around the complete source protects filtering.
        // Fall back to the original vector when the local raster would crop it.
        if (0..2).any(|a| region.origin[a] == 0 || region.origin[a] + region.size[a] >= bounds[a]) {
            return Ok(None);
        }
        Ok(Some((
            canvas,
            Region {
                origin: region.origin.map(|v| v - 1),
                size: region.size.map(|v| v + 2),
            },
        )))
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
    pub kind: VisualTransitionKind,
    pub side: TransitionSide,
    pub progress: f32,
    pub interpolation: Interpolation,
    pub ordering: WriteOrdering,
    pub drawing_stroke_overlap: f32,
    pub drawing_stroke_length_weight: f32,
    pub drawing_fill_mode: DrawingFillMode,
    pub morph_unit: MorphUnit,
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
        crate::vector_effects::silhouette(
            canvas,
            path,
            color,
            Some(ika::draw::FillRule::NonZero),
            width,
        )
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
    let max_side = canvas_size.width.max(canvas_size.height).max(1) as f32;
    let trace_outset = match kind {
        FacetAssembly => max_side * 0.3,
        Coalesce | SoftRefraction | MorphologicalResolve | Diffusion | ReverseDiffusion => {
            max_side * 0.05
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

pub(crate) fn ika_canvas(render: CanvasSize, logical: CanvasSize) -> Canvas {
    use panko::{Affine2, Vec2};
    let dimensions = size(render);
    let scale = Vec2::from_array(dimensions.map(|s| s as f32))
        / Vec2::from_array(size(logical).map(|s| s as f32));
    let canvas = Canvas::new(dimensions);
    canvas.transform(Affine2::from_scale(scale));
    canvas
}

pub(crate) fn draw_ika_operations(
    canvas: &Canvas,
    operations: &[VectorOperation],
    draw: &mut impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    if operations.is_empty() {
        return draw();
    }
    let ops = operations
        .iter()
        .filter_map(|op| match op {
            VectorOperation::Canvas(op) => Some(Ok(op.clone())),
            VectorOperation::ShakyPath { .. } => None,
            VectorOperation::TextMask(_) => Some(Err("TextMask requires a text source".into())),
        })
        .collect::<Result<Vec<_>, String>>()?;
    if ops.is_empty() {
        draw()
    } else {
        canvas.draw_operations(&ops, draw)
    }
}

pub fn transition(item: &VideoItem, position: Time, scene_3d: bool) -> Option<GeneratedTransition> {
    use VisualTransitionKind::*;
    let (side, tr, _, progress) =
        (!scene_3d).then(|| crate::transition::active_visual_transition(item, position))??;
    matches!(
        tr.kind,
        Morph
            | Write
            | Drawing
            | Create
            | FacetAssembly
            | Coalesce
            | ContourCurrent
            | SoftRefraction
            | MorphologicalResolve
            | LivingFill
            | Diffusion
            | ReverseDiffusion
    )
    .then_some(GeneratedTransition {
        kind: tr.kind,
        side,
        progress,
        interpolation: tr.interpolation,
        ordering: tr.write_ordering,
        drawing_stroke_overlap: tr.drawing_stroke_overlap,
        drawing_stroke_length_weight: tr.drawing_stroke_length_weight,
        drawing_fill_mode: tr.drawing_fill_mode,
        morph_unit: tr.morph_unit,
        effect_amount: tr.effect_amount,
        effect_detail: tr.effect_detail,
        effect_angle_degrees: tr.effect_angle_degrees,
        effect_fade: tr.effect_fade,
        effect_seed: if tr.effect_evolve_seed {
            let start = match side {
                TransitionSide::Intro => item.start,
                TransitionSide::Outro => item.end.saturating_sub(tr.duration),
            };
            panko_media::seed_at_frequency(position.saturating_sub(start), tr.effect_seed_frequency)
        } else {
            19
        },
    })
}

pub fn render_canvas(
    item: &VideoItem,
    native: CanvasSize,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> CanvasSize {
    const MAX_RENDER_DIMENSION: f32 = 16_384.0;
    let dim = |v: f32, fallback| {
        if v > 0.0 {
            v.round().clamp(1.0, MAX_RENDER_DIMENSION) as u32
        } else {
            fallback
        }
    };
    item.modifiers
        .iter()
        .filter(|m| m.enabled)
        .find_map(|m| match &m.effect {
            shrimply_visual_modifiers::ModifierEffect::Rasterize(effect) => Some(effect),
            _ => None,
        })
        .map(|effect| {
            let s =
                shrimply_project_evaluation::resolve_vec2(effect.size(), evaluation, expressions);
            CanvasSize {
                width: dim(s.x, native.width),
                height: dim(s.y, native.height),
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

pub struct VectorOptions<F> {
    pub masks: Vec<TextMaskOperation>,
    pub morph_endpoint: bool,
    pub paint_cache: F,
}

pub fn prepare_vector(
    native: CanvasSize,
    item: &VideoItem,
    evaluation: VisualEvaluation,
    transition: Option<GeneratedTransition>,
    expressions: &mut TransformExpressionCache,
    options: VectorOptions<impl FnOnce() -> crate::paint::Cache>,
) -> Result<PreparedVector, String> {
    let VectorOptions {
        masks,
        morph_endpoint,
        paint_cache,
    } = options;
    if !masks.is_empty() && !matches!(item.content, VideoItemContent::Text(_)) {
        return Err("TextMask requires a text source".into());
    }
    let (visual, offset, morph_scene): (Box<dyn VectorDrawing>, _, _) = match &item.content {
        VideoItemContent::Shape(_) => {
            let shape = crate::shape::prepare(native, item, evaluation, transition, expressions);
            let offset = panko_geometry::ComposedTransform2D {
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
        VideoItemContent::Paint(_) => {
            let paint = crate::paint::prepare(
                native,
                item,
                evaluation,
                transition,
                expressions,
                paint_cache(),
            )?;
            let morph_scene = morph_endpoint.then(|| paint.morph_scene()).flatten();
            let offset = panko_geometry::ComposedTransform2D {
                matrix: panko::Mat3::IDENTITY,
            };
            (Box::new(paint), offset, morph_scene)
        }
        _ => return Err("Expected a shape, paint or text item".into()),
    };
    Ok(PreparedVector {
        visual,
        offset,
        morph_scene,
    })
}
