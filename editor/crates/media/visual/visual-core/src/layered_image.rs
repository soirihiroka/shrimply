use std::sync::Arc;

use hashbrown::HashMap;
use shrimply_layered_image_loader::LayeredImage;
use shrimply_project_document::project::{CanvasSize, LayeredImageItem};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation, resolve_bool};

pub use shrimply_layered_image_loader::{Cel, LayerContent, LayerEntry};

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

/// Portable source hierarchy used by the inspector without a renderer dependency.
pub fn entries(
    snapshot: &shrimply_asset::AssetSnapshot,
) -> Result<(Vec<LayerEntry>, Option<panko_core::Time>), String> {
    let document = shrimply_layered_image_loader::load(snapshot)?;
    Ok((document.entries, document.animation.map(|a| a.duration())))
}

pub struct Prepared {
    pub document: Arc<LayeredImage>,
    pub source_key: Arc<str>,
    pub layers: Vec<Layer>,
}

pub struct Layer {
    pub source: usize,
    pub cel: Option<Cel>,
    pub clipping_base: Option<(usize, f32)>,
    pub mode: shrimply_render_core::LayerBlendMode,
    pub opacity: f32,
    pub noise_seed: u32,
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
        .filter_map(|e| Some((e.path.as_str(), e.visibility.as_ref()?)))
        .collect();
    let group_idx: HashMap<u32, usize> = document
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.id, i))
        .collect();
    let mut group_cache: HashMap<u32, (bool, f32)> = HashMap::with_capacity(document.groups.len());
    let mut chain = Vec::new();
    let mut resolve_group =
        |parent: Option<u32>, expressions: &mut TransformExpressionCache| -> (bool, f32) {
            chain.clear();
            let mut cur = parent;
            let (mut vis, mut op) = (true, 1.0_f32);
            while let Some(id) = cur {
                if let Some(&cached) = group_cache.get(&id) {
                    (vis, op) = cached;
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
                vis = vis
                    && overrides
                        .get(g.path.as_str())
                        .map_or(g.visible, |v| resolve_bool(v, evaluation, expressions));
                op *= f32::from(g.opacity.at(frame)) / f32::from(u8::MAX);
                group_cache.insert(id, (vis, op));
            }
            (vis, op)
        };

    let mut layers = Vec::with_capacity(document.layers.len());
    let mut clipping_base = None::<(Option<u32>, usize, f32)>;
    for (index, layer) in document.layers.iter().enumerate().rev() {
        let self_vis = overrides
            .get(layer.path.as_str())
            .map_or(layer.visible, |v| resolve_bool(v, evaluation, expressions));
        let (parents_vis, parent_op) = if self_vis {
            resolve_group(layer.parent, expressions)
        } else {
            (false, 1.0)
        };
        let opacity = f32::from(layer.opacity.at(frame)) / f32::from(u8::MAX) * parent_op;
        if !self_vis || !parents_vis || opacity == 0.0 {
            if !layer.clipped {
                clipping_base = None;
            }
            continue;
        }
        if !layer.clipped {
            clipping_base = Some((layer.parent, index, opacity));
        }
        let clipped_to = layer
            .clipped
            .then_some(clipping_base)
            .flatten()
            .filter(|(parent, _, _)| *parent == layer.parent)
            .map(|(_, idx, op)| (idx, op));
        if layer.clipped && clipped_to.is_none() {
            continue;
        }
        let cel = match &layer.content {
            LayerContent::Krita(raster) => {
                let Some(cel) = raster.cel_at(frame) else {
                    continue;
                };
                Some(cel)
            }
            _ => None,
        };
        layers.push(Layer {
            source: index,
            cel,
            clipping_base: clipped_to,
            mode: layer.blend_mode,
            opacity,
            noise_seed: (index as u32).wrapping_mul(LAYER_NOISE_MULTIPLIER),
        });
    }
    Prepared {
        document,
        source_key,
        layers,
    }
}
