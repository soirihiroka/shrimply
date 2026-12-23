use crate::effects::composite_into;
use crate::gpu::{Buffer, Submission};
use crate::sources::LruCache;
use crate::{Compositor, ebi};
use shrimply_preview_render_core::Source;
use shrimply_project_document::project::{CanvasSize, Project};
use shrimply_render_core::{LayerKind, Region, place_canvas_region};
use shrimply_resource_pipeline::process::ProcessTask;
use shrimply_visual_core::{
    generated::CanvasExtent,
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

struct Warm {
    id: u128,
    plan: Box<Prepared>,
    next: usize,
    decoding: Option<ProcessTask<DecodedLayer>>,
}

impl FlatKey {
    fn new(plan: &Prepared) -> Self {
        Self {
            source_key: plan.source_key.clone(),
            width: plan.document.width.max(1),
            height: plan.document.height.max(1),
            plan_hash: hash_plan(plan),
        }
    }
}

impl LayerKey {
    fn new(plan: &Prepared, layer: &layered_image::Layer) -> Self {
        Self {
            source_key: plan.source_key.clone(),
            layer: layer.source,
            cel: layer.cel,
        }
    }
}

pub(crate) struct SourceCache {
    layers: LruCache<LayerKey, (Buffer, LayerLayout)>,
    flattened: LruCache<FlatKey, Buffer>,
    budget_gen: u64,
    warm: Option<Warm>,
}

impl Default for SourceCache {
    fn default() -> Self {
        let b = ika_video_render::device::gpu_cache_budget();
        Self {
            layers: LruCache::new(b.layered_doc_bytes, LAYER_CACHE_ENTRIES),
            flattened: LruCache::new(b.layered_flat_bytes, FLAT_CACHE_ENTRIES),
            warm: None,
            budget_gen: ika_video_render::device::gpu_cache_budget_generation(),
        }
    }
}

impl SourceCache {
    pub(crate) fn clear(&mut self) {
        self.warm = None;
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

fn upload(
    compositor: &mut Compositor,
    key: LayerKey,
    plan: &Prepared,
    decoded: DecodedLayer,
    submissions: &mut Vec<Submission>,
) -> Result<(Buffer, LayerLayout), String> {
    let uploaded = match decoded {
        DecodedLayer::Pixels(pixels) => (compositor.renderer.upload(&pixels.bytes)?, pixels.layout),
        DecodedLayer::Svg(svg) => {
            let size = CanvasSize {
                width: plan.document.width.max(1),
                height: plan.document.height.max(1),
            };
            let frame = layered_image::svg_layer(svg, size);
            let (buffer, region, _) = ebi::render_generated(
                &mut compositor.renderer,
                &mut compositor.ebi_gpu,
                ebi::Drawing::Frame(&frame),
                CanvasExtent::Full,
                submissions,
            )?;
            (
                buffer,
                LayerLayout::Rgba {
                    region: Region::full([size.width, size.height]),
                    pitch: region.size[0] * size_of::<u32>() as u32,
                },
            )
        }
    };
    compositor
        .layered_sources
        .layers
        .insert(key, uploaded.clone(), uploaded.0.len());
    Ok(uploaded)
}

// One CPU decode in flight and at most one layer upload per idle turn.
// Drop stale work on seek and let ready raster uploads pass a long document.
pub(super) fn warm_next(
    compositor: &mut Compositor,
    project: &Project,
) -> Result<Option<u128>, String> {
    compositor.layered_sources.sync_budget();
    let pending = &mut compositor.layered_sources.warm;
    if pending
        .as_ref()
        .is_some_and(|w| !compositor.scene.still_upcoming(w.id))
    {
        *pending = None;
    }
    if let Some((id, source)) = compositor.scene.next_upload(project, pending.is_some()) {
        match source {
            Source::Image(image) => {
                return Ok(compositor
                    .sources
                    .warm_image(&compositor.renderer, &image)?
                    .then_some(id));
            }
            Source::LayeredImage(plan) => {
                let flat = FlatKey::new(&plan);
                if compositor.layered_sources.flattened.get(&flat).is_some() {
                    return Ok(Some(id));
                }
                let (_, _, bytes) =
                    crate::effects::rgba_counts((flat.width, flat.height), "Layered image")?;
                if !compositor.layered_sources.flattened.can_fit(bytes)
                    || plan.layers.len() > LAYER_CACHE_ENTRIES
                {
                    return Ok(None);
                }
                *pending = Some(Warm {
                    id,
                    plan,
                    next: 0,
                    decoding: None,
                });
            }
            _ => unreachable!("only still images queued for upload"),
        }
    }
    let Some(mut warm) = pending.take() else {
        return Ok(None);
    };
    let plan = &warm.plan;
    let mut uploaded = false;
    while let Some(layer) = plan.layers.get(warm.next) {
        let key = LayerKey::new(plan, layer);
        if !compositor.layered_sources.layers.contains_key(&key) {
            let task = warm.decoding.get_or_insert_with(|| {
                let document = plan.document.clone();
                let (index, cel) = (layer.source, layer.cel);
                shrimply_dependency_queue::enqueue_cpu("Prepare image layer", move |_| {
                    let _decode =
                        shrimply_profiling::measure("Video media / Predecode image layer");
                    document.layers[index].decode(cel)
                })
            });
            let Some(decoded) = (!uploaded).then(|| task.try_take()).flatten() else {
                compositor.layered_sources.warm = Some(warm);
                return Ok(None);
            };
            let decoded = decoded?;
            if let DecodedLayer::Pixels(pixels) = &decoded
                && !compositor
                    .layered_sources
                    .layers
                    .can_fit(pixels.bytes.len())
            {
                return Ok(None);
            }
            upload(compositor, key, plan, decoded, &mut Vec::new())?;
            compositor.renderer.queue().submit([]);
            uploaded = true;
        }
        warm.decoding = None;
        warm.next += 1;
    }
    // Eviction during preparation must never turn into an idle synchronous decode.
    if !plan.layers.iter().all(|l| {
        compositor
            .layered_sources
            .layers
            .contains_key(&LayerKey::new(plan, l))
    }) {
        return Ok(None);
    }
    composite(compositor, plan, &mut Vec::new())?;
    shrimply_profiling::increment("Preview / Layered images prepared");
    Ok(Some(warm.id))
}

pub(crate) fn composite(
    compositor: &mut Compositor,
    plan: &Prepared,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let flat_key = FlatKey::new(plan);
    compositor.layered_sources.sync_budget();
    if let Some(cached) = compositor.layered_sources.flattened.get(&flat_key) {
        shrimply_profiling::increment("Preview / Flattened images reused");
        return Ok(cached.clone());
    }

    let mut layers = Vec::with_capacity(plan.layers.len());
    for layer in &plan.layers {
        let key = LayerKey::new(plan, layer);
        let (source, layout) = if let Some(cached) = compositor.layered_sources.layers.get(&key) {
            cached.clone()
        } else {
            let _decode =
                shrimply_profiling::measure("Vulkan rendering / Decode and upload image layer");
            let ready = compositor.layered_sources.warm.as_ref().and_then(|warm| {
                let pending = warm.plan.layers.get(warm.next)?;
                if LayerKey::new(&warm.plan, pending) != key {
                    return None;
                }
                warm.decoding.as_ref()?.try_take()
            });
            let decoded =
                ready.unwrap_or_else(|| plan.document.layers[layer.source].decode(layer.cel))?;
            upload(compositor, key, plan, decoded, submissions)?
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
    let output = composite_into(
        &mut compositor.renderer,
        &layers,
        (flat_key.width, flat_key.height),
        0,
        submissions,
    )?;
    let bytes = output.len();
    compositor
        .layered_sources
        .flattened
        .insert(flat_key, output.clone(), bytes);
    Ok(output)
}
