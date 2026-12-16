use crate::vector_modifiers::Eval;
use shrimply_project_document::project::{AlphaMaskShape, CanvasSize, VideoItem, VisualAlphaMask};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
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
    let mut e = Eval::new(evaluation, expressions);
    let size = e.resolve(&mask.size).max(panko::Vec2::ZERO);
    ResolvedShapeAlphaMask {
        center: e.resolve(&mask.center),
        size,
        rotation_degrees: e.resolve(&mask.rotation_degrees),
        feather: e.s01(&mask.feather),
        rounding: e.s01(&mask.rounding),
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

impl ResolvedShapeAlphaMask {
    pub fn filter(
        &self,
        size: [u32; 2],
        state: shrimply_render_core::effects::SpatialState,
        device: panko::Affine2,
        has_base: bool,
    ) -> Result<shrimply_render_core::webgpu::compute::Filter, String> {
        let inverse = branch(state.transform, 1., 1.)?.canvas_to_local
            * crate::raster_modifiers::affine_matrix(device.inverse());
        let mut words = Vec::new();
        words.extend(self.center.to_array().map(f32::to_bits));
        words.extend(self.size.to_array().map(f32::to_bits));
        words.push(size[0]);
        words.extend(inverse.to_cols_array().map(f32::to_bits));
        words.extend(
            [
                state.parameters.source_width as f32,
                state.parameters.source_height as f32,
                self.rotation_degrees,
                self.feather,
                self.rounding,
            ]
            .map(f32::to_bits),
        );
        words.extend([
            self.vertices.len() as u32,
            self.shape as u32,
            u32::from(self.invert),
            u32::from(has_base),
        ]);
        let vertices = self
            .vertices
            .iter()
            .flat_map(|v| v.to_array())
            .flat_map(f32::to_ne_bytes)
            .collect();
        Ok(shrimply_render_core::filters::matte(
            "shape_alpha_mask",
            size,
            &words,
            vertices,
        ))
    }
}
