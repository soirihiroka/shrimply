use crate::effects::{composite_into, rgba_counts};
use crate::gpu::{Buffer, Renderer, Submission};
use crate::sources::LruCache;
use shrimply_project_document::project::CanvasSize;
use shrimply_visual_core::{
    generated::GeneratedFrame,
    layered_image::{self, LayerContent, Prepared},
};
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::Arc,
};

const DOC_CACHE_ENTRIES: usize = 8;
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

pub(crate) struct SourceCache {
    docs: LruCache<Arc<str>, HashMap<usize, (Buffer, u64)>>,
    flattened: LruCache<FlatKey, Buffer>,
    budget_gen: u64,
}

impl Default for SourceCache {
    fn default() -> Self {
        let b = ika_video_render::device::gpu_cache_budget();
        Self {
            docs: LruCache::new(b.layered_doc_bytes, DOC_CACHE_ENTRIES),
            flattened: LruCache::new(b.layered_flat_bytes, FLAT_CACHE_ENTRIES),
            budget_gen: ika_video_render::device::gpu_cache_budget_generation(),
        }
    }
}

impl SourceCache {
    pub(crate) fn clear(&mut self) {
        self.docs.clear();
        self.flattened.clear();
    }

    pub(crate) fn sync_budget(&mut self) {
        let generation = ika_video_render::device::gpu_cache_budget_generation();
        if self.budget_gen != generation {
            let b = ika_video_render::device::gpu_cache_budget();
            self.docs.configure(b.layered_doc_bytes, DOC_CACHE_ENTRIES);
            self.flattened
                .configure(b.layered_flat_bytes, FLAT_CACHE_ENTRIES);
            self.budget_gen = generation;
        }
    }
}

fn ensure_layers(
    renderer: &mut Renderer,
    plan: &Prepared,
    cache: &mut HashMap<usize, (Buffer, u64)>,
    submissions: &mut Vec<Submission>,
    render_svg: &mut impl FnMut(
        &mut Renderer,
        &GeneratedFrame,
        &mut Vec<Submission>,
    ) -> Result<(Buffer, usize), String>,
) -> Result<usize, String> {
    let width = plan.document.width.max(1);
    let height = plan.document.height.max(1);
    let (_, _, byte_count) = rgba_counts((width, height), "Layered image")?;
    let pitch = u64::from(width) * size_of::<u32>() as u64;
    let mut added_bytes = 0usize;
    for index in plan
        .layers
        .iter()
        .flat_map(|layer| std::iter::once(layer.source).chain(layer.clipping_base.map(|(i, _)| i)))
    {
        if let std::collections::hash_map::Entry::Vacant(entry) = cache.entry(index) {
            let layer = plan
                .document
                .layers
                .get(index)
                .ok_or("Layered image plan references a missing source")?;
            let source = match &layer.content {
                LayerContent::Rgba(rgba) => {
                    if rgba.len() != byte_count {
                        return Err(format!(
                            "Layered image layer {} has {} RGBA bytes, expected {byte_count}",
                            layer.name,
                            rgba.len()
                        ));
                    }
                    (renderer.upload(rgba)?, pitch)
                }
                LayerContent::Svg(svg) => {
                    let frame = layered_image::svg_layer(svg.clone(), CanvasSize { width, height });
                    let (buffer, pitch) = render_svg(renderer, &frame, submissions)?;
                    (buffer, pitch as u64)
                }
            };
            added_bytes = added_bytes.saturating_add(source.0.len());
            entry.insert(source);
        }
    }
    Ok(added_bytes)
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

    let (pixel_count, output_count, _) = rgba_counts((width, height), "Layered image")?;

    let mut fallback = HashMap::new();
    let cache = if let Some(existing) = sources.docs.get_mut(&plan.source_key) {
        ensure_layers(renderer, plan, existing, submissions, &mut render_svg)?;
        existing
    } else {
        let bytes = ensure_layers(renderer, plan, &mut fallback, submissions, &mut render_svg)?;
        if bytes <= ika_video_render::device::gpu_cache_budget().layered_doc_bytes {
            sources
                .docs
                .insert(plan.source_key.clone(), fallback, bytes);
            sources
                .docs
                .get_mut(&plan.source_key)
                .expect("inserted layered image cache entry")
        } else {
            &mut fallback
        }
    };

    let output = composite_into(renderer, &[], (width, height), 0, submissions)?;
    for layer in &plan.layers {
        let (source, source_pitch) = cache
            .get(&layer.source)
            .ok_or("Shared LayeredImage plan references a missing source layer")?;
        let clipping = layer
            .clipping_base
            .map(|(index, opacity)| {
                cache
                    .get(&index)
                    .map(|(buffer, pitch)| (buffer, *pitch, opacity))
                    .ok_or("Shared LayeredImage plan references a missing clipping base")
            })
            .transpose()?;
        let mut args = renderer.arguments("composite_layered_image_layer")?;
        args.set_buffer("source_buf", source)?
            .set_opt_buffer("clipping_base_buf", clipping.map(|(b, _, _)| b))?
            .set_val("params.source_pitch", *source_pitch as u32)?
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
