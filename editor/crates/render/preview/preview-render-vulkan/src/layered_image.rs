use crate::effects::composite_into;
use crate::gpu::{Buffer, Renderer, Submission};
use crate::sources::LruCache;
use shrimply_project_document::project::CanvasSize;
use shrimply_render_core::{LayerKind, Region, place_canvas_region};
use shrimply_visual_core::{
    generated::GeneratedFrame,
    layered_image::{self, Cel, DecodedLayer, LayerLayout, Prepared},
};
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

const LAYER_CACHE_ENTRIES: usize = 128;
const FLAT_CACHE_ENTRIES: usize = 16;

#[derive(Clone, PartialEq, Eq, Hash)]
struct FlatKey {
    source_key: Arc<str>,
    width: u32,
    height: u32,
    plan_hash: u64,
}

fn hash_plan(plan: &Prepared) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    plan.layers.len().hash(&mut h);
    for layer in &plan.layers {
        layer.source.hash(&mut h);
        layer
            .params
            .inverse
            .to_cols_array()
            .map(f32::to_bits)
            .hash(&mut h);
        layer.cel.hash(&mut h);
        layer.params.opacity.to_bits().hash(&mut h);
        (layer.params.blend_mode as u32).hash(&mut h);
        (layer.params.address_mode as u32).hash(&mut h);
        layer.params.noise_seed.hash(&mut h);
        layer.params.clipping_base.hash(&mut h);
    }
    h.finish()
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct LayerKey {
    source_key: Arc<str>,
    layer: usize,
    cel: Cel,
}

pub(crate) struct SourceCache {
    layers: LruCache<LayerKey, (Buffer, LayerLayout)>,
    flattened: LruCache<FlatKey, Buffer>,
    budget_gen: u64,
}

impl Default for SourceCache {
    fn default() -> Self {
        let b = ika_video_render::device::gpu_cache_budget();
        Self {
            layers: LruCache::new(b.layered_doc_bytes, LAYER_CACHE_ENTRIES),
            flattened: LruCache::new(b.layered_flat_bytes, FLAT_CACHE_ENTRIES),
            budget_gen: ika_video_render::device::gpu_cache_budget_generation(),
        }
    }
}

impl SourceCache {
    pub(crate) fn clear(&mut self) {
        self.layers.clear();
        self.flattened.clear();
    }

    pub(crate) fn sync_budget(&mut self) {
        let generation = ika_video_render::device::gpu_cache_budget_generation();
        if self.budget_gen != generation {
            let b = ika_video_render::device::gpu_cache_budget();
            self.layers
                .configure(b.layered_doc_bytes, LAYER_CACHE_ENTRIES);
            self.flattened
                .configure(b.layered_flat_bytes, FLAT_CACHE_ENTRIES);
            self.budget_gen = generation;
        }
    }
}

pub(crate) fn composite(
    renderer: &mut Renderer,
    plan: &Prepared,
    sources: &mut SourceCache,
    submissions: &mut Vec<Submission>,
    mut render_svg: impl FnMut(
        &mut Renderer,
        &GeneratedFrame,
        &mut Vec<Submission>,
    ) -> Result<(Buffer, usize), String>,
) -> Result<Buffer, String> {
    let width = plan.document.width.max(1);
    let height = plan.document.height.max(1);
    let flat_key = FlatKey {
        source_key: plan.source_key.clone(),
        width,
        height,
        plan_hash: hash_plan(plan),
    };
    sources.sync_budget();
    if let Some(cached) = sources.flattened.get(&flat_key) {
        return Ok(cached.clone());
    }

    let mut layers = Vec::with_capacity(plan.layers.len());
    for layer in &plan.layers {
        let key = LayerKey {
            source_key: plan.source_key.clone(),
            layer: layer.source,
            cel: layer.cel,
        };
        let (source, layout) = if let Some(cached) = sources.layers.get(&key) {
            cached.clone()
        } else {
            let image = &plan.document.layers[layer.source];
            let uploaded = match image.decode(layer.cel)? {
                DecodedLayer::Pixels(pixels) => (renderer.upload(&pixels.bytes)?, pixels.layout),
                DecodedLayer::Svg(svg) => {
                    let frame = layered_image::svg_layer(svg, CanvasSize { width, height });
                    let (buffer, pitch) = render_svg(renderer, &frame, submissions)?;
                    (
                        buffer,
                        LayerLayout::Rgba {
                            region: Region::full([width, height]),
                            pitch: pitch as u32,
                        },
                    )
                }
            };
            sources
                .layers
                .insert(key, uploaded.clone(), uploaded.0.len());
            uploaded
        };
        let mut p = layer.params;
        match layout {
            LayerLayout::Rgba { region, pitch } => {
                place_canvas_region(&mut p, region);
                p.rgba_pitch = pitch;
            }
            LayerLayout::Tiles => p.kind = LayerKind::RgbaTiles,
        }
        layers.push((p, source));
    }
    let output = composite_into(renderer, &layers, (width, height), 0, submissions)?;
    let bytes = output.len();
    sources.flattened.insert(flat_key, output.clone(), bytes);
    Ok(output)
}
