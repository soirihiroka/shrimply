use std::sync::Arc;

use hashbrown::HashMap;
use panko::Mat3;
use shrimply_layered_image_loader::LayeredImage;
use shrimply_project_document::project::{CanvasSize, LayeredImageItem};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_bool, resolve_transform,
};

pub use shrimply_layered_image_loader::{Cel, DecodedLayer, LayerEntry, LayerLayout};

use crate::generated::{GeneratedFrame, GeneratedVisual, Source, VectorOperation};

const LAYER_NOISE_MULTIPLIER: u32 = 0x85eb_ca6b;

struct SvgLayer(Option<Arc<ika::svg::Svg>>);

impl GeneratedVisual for SvgLayer {
    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        _: &[VectorOperation],
    ) -> Result<ika::gpu::canvas::Canvas, String> {
        let canvas = crate::generated::ika_canvas(render_size, canvas_size);
        if let Some(svg) = &self.0 {
            let bounds =
                ika::draw::rect([0., 0., canvas_size.width as f32, canvas_size.height as f32]);
            svg.draw(&canvas, bounds, 1.)?;
        }
        Ok(canvas)
    }
}

pub fn svg_layer(svg: Option<Arc<ika::svg::Svg>>, size: CanvasSize) -> GeneratedFrame {
    GeneratedFrame {
        visual: Source::Canvas(Box::new(SvgLayer(svg))),
        operations: Vec::new(),
        render_size: size,
        canvas_size: size,
        viewport_raster: false,
    }
}

pub type LayerMetadata = (Vec<LayerEntry>, Option<panko_core::Time>, [u32; 2]);

/// Portable source hierarchy used by the inspector without a renderer dependency.
pub fn entries(snapshot: &shrimply_asset::AssetSnapshot) -> Result<LayerMetadata, String> {
    let document = shrimply_layered_image_loader::load(snapshot)?;
    Ok((
        document.entries,
        document.animation.map(|a| a.duration()),
        [document.width, document.height],
    ))
}

pub struct Prepared {
    pub document: Arc<LayeredImage>,
    pub source_key: Arc<str>,
    pub layers: Vec<Layer>,
}

pub struct Layer {
    pub source: usize,
    pub cel: Cel,
    pub params: shrimply_render_core::Nv12LayerParams,
}

pub fn prepare(
    document: Arc<LayeredImage>,
    source_key: Arc<str>,
    item: &LayeredImageItem,
    frame: u32,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Prepared {
    let overrides: HashMap<&str, _> = item
        .layers
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect();
    let group_idx: HashMap<u32, usize> = document
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.id, i))
        .collect();
    let mut group_cache: HashMap<u32, (bool, f32, Mat3)> =
        HashMap::with_capacity(document.groups.len());
    let mut chain = Vec::new();
    let mut resolve_group =
        |parent: Option<u32>, expressions: &mut TransformExpressionCache| -> (bool, f32, Mat3) {
            chain.clear();
            let mut cur = parent;
            let (mut vis, mut op, mut matrix) = (true, 1.0_f32, Mat3::IDENTITY);
            while let Some(id) = cur {
                if let Some(&cached) = group_cache.get(&id) {
                    (vis, op, matrix) = cached;
                    break;
                }
                let Some(&idx) = group_idx.get(&id) else {
                    break;
                };
                chain.push((id, idx));
                cur = document.groups[idx].parent;
            }
            for &(id, idx) in chain.iter().rev() {
                let g = &document.groups[idx];
                let entry = overrides.get(g.path.as_str()).copied();
                vis = vis
                    && entry
                        .and_then(|o| o.visibility.as_ref())
                        .map_or(g.visible, |v| resolve_bool(v, evaluation, expressions));
                op *= f32::from(g.opacity.at(frame)) / f32::from(u8::MAX);
                if let Some(t) = entry.and_then(|o| o.transform.as_ref()) {
                    matrix *= resolve_transform(t, evaluation, expressions).matrix();
                }
                matrix = g.transforms.at(frame, matrix);
                group_cache.insert(id, (vis, op, matrix));
            }
            (vis, op, matrix)
        };

    let mut layers = Vec::with_capacity(document.layers.len());
    let mut clipping_base = None::<(Option<u32>, usize)>;
    for (index, layer) in document.layers.iter().enumerate().rev() {
        let entry = overrides.get(layer.path.as_str()).copied();
        let self_vis = entry
            .and_then(|o| o.visibility.as_ref())
            .map_or(layer.visible, |v| resolve_bool(v, evaluation, expressions));
        let (parents_vis, parent_op, parent_matrix) = if self_vis {
            resolve_group(layer.parent, expressions)
        } else {
            (false, 1.0, Mat3::IDENTITY)
        };
        let opacity = f32::from(layer.opacity.at(frame)) / f32::from(u8::MAX) * parent_op;
        if !layer.clipped {
            clipping_base = None;
        }
        if !parents_vis || opacity == 0.0 {
            continue;
        }
        let clipped_to = clipping_base
            .filter(|(parent, _)| *parent == layer.parent)
            .map(|(_, idx)| idx);
        if layer.clipped && clipped_to.is_none() {
            continue;
        }
        let Some(cel) = layer.cel_at(frame) else {
            continue;
        };
        let layer_parent = if let Some(t) = entry.and_then(|o| o.transform.as_ref()) {
            parent_matrix * resolve_transform(t, evaluation, expressions).matrix()
        } else {
            parent_matrix
        };
        let transform = layer.transforms.at(frame, layer_parent);
        let inverse = if transform == Mat3::IDENTITY {
            transform
        } else {
            transform.inverse()
        };
        if !inverse.is_finite() {
            // An animated scale can pass through zero.
            continue;
        }
        if !layer.clipped {
            clipping_base = Some((layer.parent, layers.len()));
        }
        let mut params = crate::raster_modifiers::rgba_params(
            document.width,
            document.height,
            document.width,
            inverse,
            opacity,
            layer.blend_mode,
            shrimply_render_core::VideoSampleMethod::Bilinear,
        );
        // A paint device extends its default pixel indefinitely. A group or
        // layer transform instead moves the finite projection.
        if matches!(cel, Cel::Paint(_)) && layer_parent == Mat3::IDENTITY {
            params.address_mode = shrimply_render_core::TextureAddressMode::DefaultPixel;
        }
        params.noise_seed = (index as u32).wrapping_mul(LAYER_NOISE_MULTIPLIER);
        params.clipping_base = clipped_to.map_or(0, |idx| idx as u32 + 1);
        layers.push(Layer {
            source: index,
            cel,
            params,
        });
    }
    Prepared {
        document,
        source_key,
        layers,
    }
}
