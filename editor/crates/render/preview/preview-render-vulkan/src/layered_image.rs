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

const LAYER_CACHE_ENTRIES: usize = 512;
const FLAT_CACHE_ENTRIES: usize = 64;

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
    tasks: Vec<(LayerKey, ProcessTask<DecodedLayer>)>,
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

fn spawn_layer_decode(
    plan: &Prepared,
    layer: &shrimply_visual_core::layered_image::Layer,
    predecode: bool,
) -> ProcessTask<DecodedLayer> {
    let document = plan.document.clone();
    let (index, cel) = (layer.source, layer.cel);
    let label = if predecode {
        "Prepare image layer"
    } else {
        "Decode image layer"
    };
    shrimply_dependency_queue::enqueue_cpu(label, move |_| {
        let _decode =
            predecode.then(|| shrimply_profiling::measure("Video media / Predecode image layer"));
        document.layers[index].decode(cel)
    })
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

// Decode all uncached layers of an upcoming layered document in parallel on the
// CPU queue, waking the GPU worker as soon as decoded pixels arrive.
pub(super) fn warm_next(
    compositor: &mut Compositor,
    project: &Project,
) -> Result<Option<u128>, String> {
    compositor.layered_sources.sync_budget();
    if compositor
        .layered_sources
        .warm
        .as_ref()
        .is_some_and(|w| !compositor.scene.still_upcoming(w.id))
    {
        compositor.layered_sources.warm = None;
    }
    let has_warm = compositor.layered_sources.warm.is_some();
    if let Some((id, source)) = compositor.scene.next_upload(project, has_warm) {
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
                let mut tasks = Vec::new();
                for layer in &plan.layers {
                    let key = LayerKey::new(&plan, layer);
                    if compositor.layered_sources.layers.contains_key(&key)
                        || tasks.iter().any(|(k, _)| k == &key)
                    {
                        continue;
                    }
                    tasks.push((key, spawn_layer_decode(&plan, layer, true)));
                }
                compositor.layered_sources.warm = Some(Warm { id, plan, tasks });
            }
            _ => unreachable!("only still images queued for upload"),
        }
    }
    let Some(mut warm) = compositor.layered_sources.warm.take() else {
        return Ok(None);
    };
    let wake = compositor.scene.source_waker().cloned();
    let mut remaining = Vec::with_capacity(warm.tasks.len());
    let mut uploaded_any = false;
    for (key, task) in warm.tasks {
        if compositor.layered_sources.layers.contains_key(&key) {
            continue;
        }
        match task.poll_with_wake(wake.as_ref()) {
            std::task::Poll::Ready(Ok(decoded)) => {
                if let DecodedLayer::Pixels(pixels) = &decoded
                    && !compositor
                        .layered_sources
                        .layers
                        .can_fit(pixels.bytes.len())
                {
                    return Ok(None);
                }
                upload(compositor, key, &warm.plan, decoded, &mut Vec::new())?;
                uploaded_any = true;
            }
            std::task::Poll::Ready(Err(error)) => return Err(error),
            std::task::Poll::Pending => remaining.push((key, task)),
        }
    }
    if uploaded_any {
        compositor.renderer.queue().submit([]);
    }
    if !remaining.is_empty() {
        warm.tasks = remaining;
        compositor.layered_sources.warm = Some(warm);
        return Ok(None);
    }
    // Eviction during preparation must never turn into an idle synchronous decode.
    if !warm.plan.layers.iter().all(|l| {
        compositor
            .layered_sources
            .layers
            .contains_key(&LayerKey::new(&warm.plan, l))
    }) {
        return Ok(None);
    }
    composite(compositor, &warm.plan, &mut Vec::new())?;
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

    // Parallel-decode any missing layers when entering a cold layered image synchronously.
    let mut pending_sync: Vec<(LayerKey, ProcessTask<DecodedLayer>)> = Vec::new();
    for layer in &plan.layers {
        let key = LayerKey::new(plan, layer);
        if compositor.layered_sources.layers.contains_key(&key)
            || pending_sync.iter().any(|(k, _)| k == &key)
        {
            continue;
        }
        let existing = compositor.layered_sources.warm.as_mut().and_then(|warm| {
            let pos = warm.tasks.iter().position(|(k, _)| k == &key)?;
            Some(warm.tasks.remove(pos).1)
        });
        let task = existing.unwrap_or_else(|| spawn_layer_decode(plan, layer, false));
        pending_sync.push((key, task));
    }
    let wait_task = |task: ProcessTask<DecodedLayer>| -> Result<DecodedLayer, String> {
        let current = std::thread::current();
        let wake: shrimply_resource_pipeline::process::Wake = Arc::new(move || current.unpark());
        loop {
            match task.poll_with_wake(Some(&wake)) {
                std::task::Poll::Ready(result) => return result,
                std::task::Poll::Pending => std::thread::park(),
            }
        }
    };
    for (key, task) in pending_sync {
        let _decode =
            shrimply_profiling::measure("Vulkan rendering / Decode and upload image layer");
        let decoded = wait_task(task)?;
        upload(compositor, key, plan, decoded, submissions)?;
    }

    let mut layers = Vec::with_capacity(plan.layers.len());
    for layer in &plan.layers {
        let key = LayerKey::new(plan, layer);
        let (source, layout) = if let Some(cached) = compositor.layered_sources.layers.get(&key) {
            cached.clone()
        } else {
            let _decode =
                shrimply_profiling::measure("Vulkan rendering / Decode and upload image layer");
            let decoded = plan.document.layers[layer.source].decode(layer.cel)?;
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
