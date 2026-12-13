use shrimply_project_document::project::{AlphaMaskShape, CanvasSize, VideoItem, VisualAlphaMask};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_scalar, resolve_vec2,
};
use shrimply_render_core::ShapeAlphaMaskKind;

#[derive(Clone)]
pub struct ResolvedShapeAlphaMask {
    pub center: panko::Vec2,
    pub size: panko::Vec2,
    pub rotation_degrees: f32,
    pub feather: f32,
    pub rounding: f32,
    pub shape: ShapeAlphaMaskKind,
    pub vertices: Vec<panko::Vec2>,
    pub invert: bool,
}

pub struct Branch {
    pub canvas_to_local: panko::Mat3,
    pub affected_opacity: f32,
}

/// The alpha plane selects another stream of the same source, with identical
/// trim/speed timing. It is sampled in source coordinates before item modifiers.
pub fn video_source(item: &VideoItem, stream: u32, canvas: CanvasSize) -> (VideoItem, CanvasSize) {
    let mut source = item.clone();
    source.track_id = stream;
    source.alpha_mask_video = None;
    source.stabilize_video = false;
    let dim = |src: u32, fallback: u32| if src > 0 { src } else { fallback.max(1) };
    let size = CanvasSize {
        width: dim(source.source_width, canvas.width),
        height: dim(source.source_height, canvas.height),
    };
    (source, size)
}

/// Mask coordinates belong to the original raster. Bake only the modifier's
/// opacity change into its branch; the original layer opacity is applied later.
pub fn branch(
    transform: panko::Mat3,
    original_opacity: f32,
    affected_opacity: f32,
) -> Result<Branch, String> {
    Ok(Branch {
        canvas_to_local: shrimply_render_core::math::inverse_affine(transform)
            .ok_or("alpha mask transform is not invertible")?,
        affected_opacity: if original_opacity.abs() > f32::EPSILON {
            affected_opacity / original_opacity
        } else {
            1.0
        },
    })
}

pub fn resolve(
    mask: &VisualAlphaMask,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> ResolvedShapeAlphaMask {
    let size = resolve_vec2(&mask.size, evaluation, expressions).max(panko::Vec2::ZERO);
    let center = resolve_vec2(&mask.center, evaluation, expressions);
    let mut s = |v| resolve_scalar(v, evaluation, expressions);
    ResolvedShapeAlphaMask {
        center,
        size,
        rotation_degrees: s(&mask.rotation_degrees),
        feather: s(&mask.feather).clamp(0.0, 1.0),
        rounding: s(&mask.rounding).clamp(0.0, 1.0),
        shape: match mask.shape {
            AlphaMaskShape::Rectangle => ShapeAlphaMaskKind::Rectangle,
            AlphaMaskShape::Ellipse => ShapeAlphaMaskKind::Ellipse,
            AlphaMaskShape::Polygon => ShapeAlphaMaskKind::Polygon,
        },
        vertices: if mask.shape == AlphaMaskShape::Polygon {
            mask.vertices.iter().map(|&point| point * size).collect()
        } else {
            Vec::new()
        },
        invert: mask.invert,
    }
}
