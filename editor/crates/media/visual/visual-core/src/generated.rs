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
pub use shrimply_resource_pipeline::process::Wake as SourceWake;

pub fn sampling(
    configured: shrimply_render_core::VideoSampleMethod,
    content_accurate: bool,
) -> shrimply_render_core::VideoSampleMethod {
    use shrimply_render_core::VideoSampleMethod::*;
    if content_accurate || matches!(configured, Nearest | Bilinear | Bicubic | Mitchell) {
        configured
    } else {
        Bilinear
    }
}

pub trait GeneratedVisual {
    fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String>;

    fn cache_key(&self) -> Option<CanvasContentKey> {
        None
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
    Asciinema(crate::asciinema::RasterKey),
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
}

#[cfg(not(target_arch = "wasm32"))]
impl GeneratedFrame {
    pub fn canvas_bounds_supported(&self) -> bool {
        matches!(self.visual, Source::Canvas(_))
    }

    pub fn canvas_key(&self, extent: CanvasExtent) -> Option<CanvasKey> {
        let Source::Canvas(visual) = &self.visual else {
            return None;
        };
        let transform = match self.operations.as_slice() {
            [] => panko::Mat3::IDENTITY,
            [VectorOperation::Canvas(Operation::Transform(matrix))] => *matrix,
            _ => return None,
        };
        Some(CanvasKey {
            content: visual.cache_key()?,
            dimensions: [size(self.render_size), size(self.canvas_size)],
            transform: transform.to_cols_array().map(f32::to_bits),
            extent,
        })
    }

    pub fn draw_on(&self, canvas: &Canvas, opacity: f32) -> Result<(), String> {
        let Source::Canvas(visual) = &self.visual else {
            return Err("Ebi requires a GPU render target".into());
        };
        if opacity < 1. {
            canvas.save_layer(opacity);
        } else {
            canvas.save();
        }
        let result = visual.draw_on(canvas, &self.operations);
        canvas.restore();
        result
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn canvas_region(canvas: &Canvas, extent: CanvasExtent) -> Result<Region, String> {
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
    with_shadow(canvas, color, offset, width, blur, || {
        crate::vector_effects::silhouette(
            canvas,
            path,
            color,
            Some(ika::draw::FillRule::NonZero),
            width,
        )
    });
}

pub(crate) fn with_shadow(
    canvas: &Canvas,
    color: panko::Color,
    offset: panko::Vec2,
    width: f32,
    blur: f32,
    draw: impl FnOnce(),
) {
    if color.a <= 0. || !has_shadow(offset, width, blur) {
        return;
    }
    canvas.save();
    canvas.translate(offset);
    canvas.blur(blur, draw);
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn size(size: CanvasSize) -> [u32; 2] {
    [size.width.max(1), size.height.max(1)]
}

#[cfg(not(target_arch = "wasm32"))]
pub fn scale_canvas(canvas: &Canvas, logical: CanvasSize) {
    use panko::{Affine2, Vec2};
    let scale = Vec2::from_array(canvas.size().map(|s| s as f32))
        / Vec2::from_array(size(logical).map(|s| s as f32));
    canvas.transform(Affine2::from_scale(scale));
}

pub fn canvas_operations(
    operations: &[VectorOperation],
) -> Result<Vec<ika::gpu::canvas::Operation>, String> {
    operations
        .iter()
        .filter_map(|op| match op {
            VectorOperation::Canvas(op) => Some(Ok(op.clone())),
            VectorOperation::ShakyPath { .. } => None,
            VectorOperation::TextMask(_) => Some(Err("TextMask requires a text source".into())),
        })
        .collect()
}

pub fn draw_ika_operations(
    canvas: &Canvas,
    operations: &[VectorOperation],
    draw: &mut impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    if operations.is_empty() {
        return draw();
    }
    let ops = canvas_operations(operations)?;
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

pub struct PreparedVector {
    pub visual: Box<dyn GeneratedVisual>,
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
    let (visual, offset, morph_scene): (Box<dyn GeneratedVisual>, _, _) = match &item.content {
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
