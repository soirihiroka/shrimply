use crate::effects::{composite_into, rgba_counts};
use crate::gpu::{Buffer, Renderer, Submission};
use crate::sources::LruCache;
use shrimply_project_document::project::CanvasSize;
use shrimply_visual_core::{
    generated::GeneratedFrame,
    layered_image::{self, Cel, LayerContent, Prepared},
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
        layer.cel.hash(&mut h);
        layer.opacity.to_bits().hash(&mut h);
        (layer.mode as u32).hash(&mut h);
        layer.noise_seed.hash(&mut h);
        layer
            .clipping_base
            .map(|(i, o)| (i, o.to_bits()))
            .hash(&mut h);
    }
    h.finish()
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct LayerKey {
    source_key: Arc<str>,
    layer: usize,
    cel: Option<Cel>,
}

pub(crate) struct SourceCache {
    layers: LruCache<LayerKey, (Buffer, u64)>,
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

    let (pixel_count, output_count, byte_count) = rgba_counts((width, height), "Layered image")?;
    let pitch = u64::from(width) * size_of::<u32>() as u64;
    let output = composite_into(renderer, &[], (width, height), 0, submissions)?;
    let mut base = None;
    for layer in &plan.layers {
        let key = LayerKey {
            source_key: plan.source_key.clone(),
            layer: layer.source,
            cel: layer.cel,
        };
        let (source, source_pitch) = if let Some(cached) = sources.layers.get(&key) {
            cached.clone()
        } else {
            let image = &plan.document.layers[layer.source];
            let uploaded = match &image.content {
                LayerContent::Rgba(rgba) => {
                    if rgba.len() != byte_count {
                        return Err(format!("Invalid RGBA size for layer {}", image.name));
                    }
                    (renderer.upload(rgba)?, pitch)
                }
                LayerContent::Krita(raster) => {
                    let rgba = raster.decode(layer.cel.expect("visible Krita cel"))?;
                    (renderer.upload(&rgba)?, pitch)
                }
                LayerContent::Svg(svg) => {
                    let frame = layered_image::svg_layer(svg.clone(), CanvasSize { width, height });
                    let (buffer, pitch) = render_svg(renderer, &frame, submissions)?;
                    (buffer, pitch as u64)
                }
            };
            sources
                .layers
                .insert(key, uploaded.clone(), uploaded.0.len());
            uploaded
        };
        let clipping = if let Some((index, opacity)) = layer.clipping_base {
            let (buffer, pitch) = base
                .as_ref()
                .filter(|(id, _, _)| *id == index)
                .map(|(_, buffer, pitch)| (buffer, *pitch))
                .ok_or("Layered image plan references a missing clipping base")?;
            Some((buffer, pitch, opacity))
        } else {
            base = Some((layer.source, source.clone(), source_pitch));
            None
        };
        let mut args = renderer.arguments("composite_layered_image_layer")?;
        args.set_buffer("source_buf", &source)?
            .set_opt_buffer("clipping_base_buf", clipping.map(|(b, _, _)| b))?
            .set_val("params.source_pitch", source_pitch as u32)?
            .set_val(
                "params.clipping_base_pitch",
                clipping.map_or(0u32, |(_, p, _)| p as u32),
            )?
            .set_val("params.width", width)?
            .set_val("params.opacity", layer.opacity)?
            .set_val(
                "params.clipping_base_opacity",
                clipping.map_or(1.0f32, |(_, _, o)| o),
            )?
            .set_val("params.noise_seed", layer.noise_seed)?
            .set_val("params.mode", layer.mode as u32)?
            .set_val("params.has_clipping_base", u32::from(clipping.is_some()))?
            .set_buffer("output", &output)?
            .set_val("output_count", output_count)?;
        submissions.push(renderer.dispatch(args, [pixel_count, 1, 1])?);
    }
    let bytes = output.len();
    sources.flattened.insert(flat_key, output.clone(), bytes);
    Ok(output)
}
