use std::sync::Arc;

use hashbrown::HashMap;
use panko::{Mat3, math::noise::MURMUR3_FIRST_MULTIPLIER};
use shrimply_layered_image_parser::{BlendMode, LayeredImage, Node, VectorLayer};
use shrimply_project_document::project::{CanvasSize, LayeredImageItem};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_bool, resolve_transform,
};

pub use shrimply_layered_image_parser::{Cel, DecodedLayer, LayerEntry, LayerLayout};

use crate::generated::{GeneratedFrame, GeneratedVisual, Source, VectorOperation};

impl GeneratedVisual for VectorLayer {
    fn draw_on(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        _: &[VectorOperation],
    ) -> Result<(), String> {
        match self {
            VectorLayer::Svg(Some(svg)) => {
                let [w, h] = canvas.size();
                svg.draw(canvas, ika::draw::rect([0., 0., w as f32, h as f32]), 1.)
            }
            VectorLayer::Svg(None) => Ok(()),
            VectorLayer::Sai(artwork) => artwork.draw(canvas),
        }
    }
}

pub fn vector_layer(layer: VectorLayer, size: CanvasSize) -> GeneratedFrame {
    GeneratedFrame {
        visual: Source::Canvas(Box::new(layer)),
        operations: Vec::new(),
        render_size: size,
        canvas_size: size,
        viewport_raster: false,
    }
}

pub type LayerMetadata = (Vec<LayerEntry>, Option<panko_core::Time>, [u32; 2]);

/// Portable source hierarchy used by the inspector without a renderer dependency.
pub fn entries(snapshot: &shrimply_asset::AssetSnapshot) -> Result<LayerMetadata, String> {
    let document = shrimply_layered_image_parser::load(snapshot)?;
    Ok((
        document.entries,
        document.animation.as_ref().map(|a| a.duration()),
        [document.width, document.height],
    ))
}

pub struct Prepared {
    pub document: Arc<LayeredImage>,
    pub source_key: Arc<str>,
    pub layers: Vec<Layer>,
    pub groups: Vec<GroupPass>,
}

/// Collapse the last child draws after processing this many paint layers.
/// Nested passes close before their parents, even at the same layer.
pub struct GroupPass {
    pub end: usize,
    pub children: usize,
    pub params: shrimply_render::Nv12LayerParams,
}

pub struct Layer {
    pub source: usize,
    pub cel: Cel,
    pub params: shrimply_render::Nv12LayerParams,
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
    // Pass-through groups draw into their parent's target. Isolated groups
    // apply their own opacity once when the finished group is composited.
    #[derive(Clone, Copy)]
    struct State {
        target: usize,
        opacity: f32,
        matrix: Mat3,
        group_opacity: f32,
    }
    let root = State {
        target: document.groups.len(),
        opacity: 1.,
        matrix: Mat3::IDENTITY,
        group_opacity: 1.,
    };
    let mut states: Vec<State> = Vec::with_capacity(document.groups.len());
    for (id, group) in document.groups.iter().enumerate() {
        let mut state = group.parent.map_or(root, |p| states[p as usize]);
        let entry = overrides.get(group.path.as_str()).copied();
        if !entry
            .and_then(|e| e.visibility.as_ref())
            .map_or(group.visible, |v| resolve_bool(v, evaluation, expressions))
        {
            state.opacity = 0.;
        }
        state.opacity *= f32::from(group.opacity.at(frame)) / 255.;
        if let Some(t) = entry.and_then(|e| e.transform.as_ref()) {
            state.matrix *= resolve_transform(t, evaluation, expressions).matrix();
        }
        state.matrix = group.transforms.at(frame, state.matrix);
        state.group_opacity = state.opacity;
        if group.blend_mode != BlendMode::PassThrough {
            state.target = id;
            if state.opacity > 0. {
                state.opacity = 1.;
            }
        }
        states.push(state);
    }

    #[derive(Clone, Copy, Default)]
    struct Target {
        draws: usize,
        base: Option<Option<u32>>,
    }
    let mut targets = vec![Target::default(); states.len() + 1];
    let mut layers = Vec::with_capacity(document.layers.len());
    let mut groups = Vec::new();
    for &node in document.nodes.iter().rev() {
        let (parent, clipped, blend_mode) = match node {
            Node::Layer(i) => {
                let l = &document.layers[i];
                (l.parent, l.clipped, l.blend_mode)
            }
            Node::Group(id) => {
                let g = &document.groups[id as usize];
                (g.parent, g.clipped, g.blend_mode)
            }
        };
        let state = parent.map_or(root, |p| states[p as usize]);
        let target = &mut targets[state.target];
        if !clipped {
            target.base = None;
        }
        let missing_base = clipped && target.base != Some(parent);
        let mut params = crate::raster_modifiers::rgba_params(
            document.width,
            document.height,
            document.width,
            Mat3::IDENTITY,
            state.opacity,
            blend_mode,
            shrimply_render::VideoSampleMethod::Bilinear,
        );
        params.clip_to_base = u32::from(clipped && !missing_base);
        match node {
            Node::Layer(index) => {
                if state.opacity == 0. || missing_base {
                    continue;
                }
                let layer = &document.layers[index];
                let entry = overrides.get(layer.path.as_str()).copied();
                if !entry
                    .and_then(|o| o.visibility.as_ref())
                    .map_or(layer.visible, |v| resolve_bool(v, evaluation, expressions))
                {
                    continue;
                }
                params.opacity *= f32::from(layer.opacity.at(frame)) / 255.;
                if params.opacity == 0. {
                    continue;
                }
                let Some(cel) = layer.cel_at(frame) else {
                    continue;
                };
                let mut matrix = state.matrix;
                if let Some(t) = entry.and_then(|o| o.transform.as_ref()) {
                    matrix *= resolve_transform(t, evaluation, expressions).matrix();
                }
                let transform = layer.transforms.at(frame, matrix);
                if transform != Mat3::IDENTITY {
                    params.inverse = transform.inverse();
                    if !params.inverse.is_finite() {
                        continue;
                    }
                }
                if matches!(cel, Cel::Paint(_)) && matrix == Mat3::IDENTITY {
                    params.address_mode = shrimply_render::TextureAddressMode::DefaultPixel;
                }
                params.noise_seed = (index as u32).wrapping_mul(MURMUR3_FIRST_MULTIPLIER);
                layers.push(Layer {
                    source: index,
                    cel,
                    params,
                });
            }
            Node::Group(id) => {
                let id = id as usize;
                let children = targets[id].draws;
                if children == 0 {
                    continue;
                }
                params.opacity = if missing_base {
                    0.
                } else {
                    states[id].group_opacity
                };
                params.noise_seed = (id as u32).wrapping_mul(MURMUR3_FIRST_MULTIPLIER);
                groups.push(GroupPass {
                    end: layers.len(),
                    children,
                    params,
                });
            }
        }
        let target = &mut targets[state.target];
        target.draws += 1;
        if !clipped {
            target.base = Some(parent);
        }
    }
    Prepared {
        document,
        source_key,
        layers,
        groups,
    }
}
