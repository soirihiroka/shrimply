use crate::effects::composite_into;
use crate::gpu::{Buffer, Submission};
use crate::sources::{CacheTag, TimelineCache};
use crate::{Compositor, ebi};
use shrimply_preview_render::{Source, worker::WarmProgress};
use shrimply_project_document::project::{CanvasSize, Project};
use shrimply_render::{LayerKind, Nv12LayerParams, place_canvas_region};
use shrimply_resource_pipeline::process::ProcessTask;
use shrimply_visual::{
    generated::CanvasExtent,
    layered_image::{self, Cel, DecodedLayer, LayerLayout, Prepared},
};
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

const LAYER_CACHE_ENTRIES: usize = 512;
const HOST_LAYER_CACHE_ENTRIES: usize = 1024;
const FLAT_CACHE_ENTRIES: usize = 64;

#[derive(Clone, PartialEq, Eq, Hash)]
struct FlatKey {
    source_key: Arc<str>,
    width: u32,
    height: u32,
    plan_hash: u64,
}

fn hash_params(p: &Nv12LayerParams, h: &mut impl Hasher) {
    p.inverse.to_cols_array().map(f32::to_bits).hash(h);
    p.opacity.to_bits().hash(h);
    (p.blend_mode as u32).hash(h);
    (p.address_mode as u32).hash(h);
    p.noise_seed.hash(h);
    p.clip_to_base.hash(h);
}

fn hash_plan(plan: &Prepared) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    plan.layers.len().hash(&mut h);
    for layer in &plan.layers {
        layer.source.hash(&mut h);
        layer.cel.hash(&mut h);
        hash_params(&layer.params, &mut h);
    }
    for group in &plan.groups {
        group.end.hash(&mut h);
        group.children.hash(&mut h);
        hash_params(&group.params, &mut h);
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
    span: (panko_core::Time, panko_core::Time),
    plan: Box<Prepared>,
    tasks: Vec<(LayerKey, Option<ProcessTask<DecodedLayer>>)>,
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
    layers: TimelineCache<LayerKey, (Buffer, LayerLayout)>,
    host_layers: TimelineCache<LayerKey, Arc<DecodedLayer>>,
    flattened: TimelineCache<FlatKey, Buffer>,
    budget_gen: u64,
    host_budget_gen: u64,
    warm: Option<Warm>,
}

impl Default for SourceCache {
    fn default() -> Self {
        let b = ika_video_render::device::gpu_cache_budget();
        let host = ika_video_render::device::host_cache_budget();
        Self {
            layers: TimelineCache::new(b.layered_doc_bytes, LAYER_CACHE_ENTRIES, false),
            host_layers: TimelineCache::new(
                host.layered_host_bytes,
                HOST_LAYER_CACHE_ENTRIES,
                false,
            ),
            flattened: TimelineCache::new(b.layered_flat_bytes, FLAT_CACHE_ENTRIES, true),
            warm: None,
            budget_gen: ika_video_render::device::gpu_cache_budget_generation(),
            host_budget_gen: ika_video_render::device::host_cache_budget_generation(),
        }
    }
}

impl SourceCache {
    fn cache_decoded(
        &mut self,
        key: &LayerKey,
        layer: DecodedLayer,
        tag: Option<CacheTag>,
        speculative: bool,
    ) -> Arc<DecodedLayer> {
        let decoded = Arc::new(layer);
        // Vector data already lives in the source document. Keeping a second cache
        // reference would retain the entire artwork after the document is evicted.
        if let DecodedLayer::Pixels(pixels) = decoded.as_ref() {
            self.host_layers.insert(
                key.clone(),
                decoded.clone(),
                pixels.bytes.len().max(1),
                tag,
                speculative,
            );
        }
        decoded
    }

    pub(crate) fn set_playhead(&mut self, time: panko_core::Time, forward: bool) {
        self.layers.set_playhead(time, forward);
        self.host_layers.set_playhead(time, forward);
        self.flattened.set_playhead(time, forward);
    }

    pub(crate) fn flattened_version(&self) -> u64 {
        self.flattened.version()
    }

    pub(crate) fn collect_cached_items(&self, out: &mut Vec<u128>) {
        self.flattened.collect_items(out);
    }

    pub(crate) fn prune_items(
        &mut self,
        mut keep: impl FnMut(
            u128,
            (panko_core::Time, panko_core::Time),
        ) -> Option<(panko_core::Time, panko_core::Time)>,
    ) {
        self.layers.prune_items(&mut keep);
        self.host_layers.prune_items(&mut keep);
        self.flattened.prune_items(&mut keep);
    }

    pub(crate) fn clear(&mut self) {
        self.warm = None;
        self.layers.clear();
        self.host_layers.clear();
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
        let host_generation = ika_video_render::device::host_cache_budget_generation();
        if self.host_budget_gen != host_generation {
            let host = ika_video_render::device::host_cache_budget();
            self.host_layers
                .configure(host.layered_host_bytes, HOST_LAYER_CACHE_ENTRIES);
            self.host_budget_gen = host_generation;
        }
    }
}

fn spawn_layer_decode(
    plan: &Prepared,
    layer: &shrimply_visual::layered_image::Layer,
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
    decoded: &DecodedLayer,
    tag: Option<CacheTag>,
    speculative: bool,
    submissions: &mut Vec<Submission>,
) -> Result<(Buffer, LayerLayout, bool), String> {
    let uploaded = match decoded {
        DecodedLayer::Pixels(pixels) => (compositor.renderer.upload(&pixels.bytes)?, pixels.layout),
        DecodedLayer::Vector(layer) => {
            let size = CanvasSize {
                width: plan.document.width.max(1),
                height: plan.document.height.max(1),
            };
            let frame = layered_image::vector_layer(layer.clone(), size);
            let (buffer, region, _) = ebi::render_generated(
                &mut compositor.renderer,
                &mut compositor.ebi_gpu,
                ebi::Drawing::Frame(&frame),
                CanvasExtent::Tight,
                submissions,
            )?;
            (
                buffer,
                LayerLayout::Rgba {
                    region,
                    pitch: region.size[0] * size_of::<u32>() as u32,
                },
            )
        }
    };
    let inserted = compositor.layered_sources.layers.insert(
        key,
        uploaded.clone(),
        uploaded.0.len(),
        tag,
        speculative,
    );
    Ok((uploaded.0, uploaded.1, inserted))
}

// Decode all uncached layers of an upcoming layered document in parallel on the
// CPU queue, uploading at most one ready layer per turn so incoming playback
// frames can preempt background warming immediately.
pub(super) fn warm_next(
    compositor: &mut Compositor,
    project: &Project,
) -> Result<WarmProgress, String> {
    let (vram, ram) = compositor.sync_memory_pressure();
    if vram != ika_video_render::device::MemoryPressure::None
        || ram == ika_video_render::device::MemoryPressure::Critical
    {
        compositor.layered_sources.warm = None;
        return Ok(WarmProgress::Idle);
    }
    if compositor
        .layered_sources
        .warm
        .as_ref()
        .is_some_and(|w| !compositor.scene.still_upcoming(w.id))
    {
        compositor.layered_sources.warm = None;
    }
    let has_warm = compositor.layered_sources.warm.is_some();
    if let Some((id, span, source)) = compositor.scene.next_upload(project, has_warm) {
        match source {
            Source::Image(image) => {
                let prepared =
                    compositor
                        .sources
                        .warm_image(&compositor.renderer, &image, (id, span))?;
                compositor.sync_gpu_cache_states();
                return Ok(if prepared {
                    WarmProgress::Prepared(id)
                } else {
                    WarmProgress::Stepped
                });
            }
            Source::LayeredImage(plan) => {
                let flat = FlatKey::new(&plan);
                if compositor
                    .layered_sources
                    .flattened
                    .get(&flat, Some((id, span)))
                    .is_some()
                {
                    compositor.sync_gpu_cache_states();
                    return Ok(WarmProgress::Prepared(id));
                }
                let (_, _, bytes) =
                    crate::effects::rgba_counts((flat.width, flat.height), "Layered image")?;
                if !compositor.layered_sources.flattened.can_admit(
                    &flat,
                    bytes,
                    Some((id, span)),
                    true,
                ) || plan.layers.len() > LAYER_CACHE_ENTRIES
                {
                    return Ok(WarmProgress::Stepped);
                }
                let mut tasks = Vec::new();
                for layer in &plan.layers {
                    let key = LayerKey::new(&plan, layer);
                    if compositor
                        .layered_sources
                        .layers
                        .get(&key, Some((id, span)))
                        .is_some()
                        || tasks.iter().any(|(k, _)| k == &key)
                    {
                        continue;
                    }
                    let task = if compositor
                        .layered_sources
                        .host_layers
                        .get(&key, Some((id, span)))
                        .is_some()
                    {
                        None
                    } else {
                        Some(spawn_layer_decode(&plan, layer, true))
                    };
                    tasks.push((key, task));
                }
                compositor.layered_sources.warm = Some(Warm {
                    id,
                    span,
                    plan,
                    tasks,
                });
                return Ok(WarmProgress::Stepped);
            }
            _ => unreachable!("only still images queued for upload"),
        }
    }
    let Some(mut warm) = compositor.layered_sources.warm.take() else {
        return Ok(WarmProgress::Idle);
    };
    let tag = Some((warm.id, warm.span));
    let wake = compositor.scene.source_waker().cloned();
    let mut remaining = Vec::with_capacity(warm.tasks.len());
    let mut uploaded_one = false;
    let mut iter = warm.tasks.into_iter();
    for (key, task) in iter.by_ref() {
        if compositor.layered_sources.layers.get(&key, tag).is_some() {
            continue;
        }
        let decoded = match task {
            None => {
                if let Some(cached) = compositor
                    .layered_sources
                    .host_layers
                    .get(&key, tag)
                    .cloned()
                {
                    cached
                } else if let Some(layer) = warm
                    .plan
                    .layers
                    .iter()
                    .find(|l| LayerKey::new(&warm.plan, l) == key)
                {
                    remaining.push((key, Some(spawn_layer_decode(&warm.plan, layer, true))));
                    continue;
                } else {
                    continue;
                }
            }
            Some(task) => match task.poll_with_wake(wake.as_ref()) {
                std::task::Poll::Ready(Ok(decoded)) => compositor
                    .layered_sources
                    .cache_decoded(&key, decoded, tag, true),
                std::task::Poll::Ready(Err(error)) => return Err(error),
                std::task::Poll::Pending => {
                    remaining.push((key, Some(task)));
                    continue;
                }
            },
        };
        let estimated_bytes = match decoded.as_ref() {
            DecodedLayer::Pixels(pixels) => pixels.bytes.len(),
            DecodedLayer::Vector(_) => {
                crate::effects::rgba_counts(
                    (
                        warm.plan.document.width.max(1),
                        warm.plan.document.height.max(1),
                    ),
                    "Layered image vector layer",
                )?
                .2
            }
        };
        if !compositor
            .layered_sources
            .layers
            .can_admit(&key, estimated_bytes, tag, true)
        {
            return Ok(WarmProgress::Stepped);
        }
        let (_, _, inserted) = upload(
            compositor,
            key,
            &warm.plan,
            &decoded,
            tag,
            true,
            &mut Vec::new(),
        )?;
        if !inserted {
            return Ok(WarmProgress::Stepped);
        }
        uploaded_one = true;
        break;
    }
    remaining.extend(iter);
    if uploaded_one {
        compositor.renderer.queue().submit([]);
        warm.tasks = remaining;
        compositor.layered_sources.warm = Some(warm);
        return Ok(WarmProgress::Stepped);
    }
    if !remaining.is_empty() {
        warm.tasks = remaining;
        compositor.layered_sources.warm = Some(warm);
        return Ok(WarmProgress::Idle);
    }
    // Eviction during preparation must never turn into an idle synchronous decode.
    if !warm.plan.layers.iter().all(|l| {
        compositor
            .layered_sources
            .layers
            .contains_key(&LayerKey::new(&warm.plan, l))
    }) {
        return Ok(WarmProgress::Stepped);
    }
    let flat_key = FlatKey::new(&warm.plan);
    let (_, _, flat_bytes) =
        crate::effects::rgba_counts((flat_key.width, flat_key.height), "Layered image")?;
    if !compositor
        .layered_sources
        .flattened
        .can_admit(&flat_key, flat_bytes, tag, true)
    {
        return Ok(WarmProgress::Stepped);
    }
    composite_with(compositor, &warm.plan, tag, true, &mut Vec::new())?;
    compositor.sync_gpu_cache_states();
    if !compositor.layered_sources.flattened.contains_key(&flat_key) {
        return Ok(WarmProgress::Stepped);
    }
    shrimply_profiling::increment("Preview / Layered images prepared");
    Ok(WarmProgress::Prepared(warm.id))
}

pub(crate) fn composite(
    compositor: &mut Compositor,
    plan: &Prepared,
    tag: Option<CacheTag>,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    composite_with(compositor, plan, tag, false, submissions)
}

fn composite_with(
    compositor: &mut Compositor,
    plan: &Prepared,
    tag: Option<CacheTag>,
    speculative: bool,
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let flat_key = FlatKey::new(plan);
    compositor.layered_sources.sync_budget();
    if let Some(cached) = compositor.layered_sources.flattened.get(&flat_key, tag) {
        shrimply_profiling::increment("Preview / Flattened images reused");
        return Ok(cached.clone());
    }

    // Start cold decodes in parallel, then upload once in paint order. A buffer
    // can be larger than the cache or be evicted before the next layer is ready.
    let sources = &mut compositor.layered_sources;
    let pending: Vec<_> = plan
        .layers
        .iter()
        .map(|layer| {
            let key = LayerKey::new(plan, layer);
            if sources.layers.get(&key, tag).is_some()
                || sources.host_layers.get(&key, tag).is_some()
            {
                return None;
            }
            let existing = sources.warm.as_mut().and_then(|warm| {
                let pos = warm.tasks.iter().position(|(k, _)| k == &key)?;
                warm.tasks.swap_remove(pos).1
            });
            Some(existing.unwrap_or_else(|| spawn_layer_decode(plan, layer, false)))
        })
        .collect();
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

    let mut layers = Vec::with_capacity(plan.layers.len());
    let mut groups = plan.groups.iter().peekable();
    let size = (flat_key.width, flat_key.height);
    for (index, (layer, task)) in plan.layers.iter().zip(pending).enumerate() {
        let key = LayerKey::new(plan, layer);
        let (source, layout) =
            if let Some(cached) = compositor.layered_sources.layers.get(&key, tag) {
                cached.clone()
            } else {
                let sources = &mut compositor.layered_sources;
                let decoded = if let Some(cached) = sources.host_layers.get(&key, tag) {
                    cached.clone()
                } else {
                    let _decode = shrimply_profiling::measure("GPU rendering / Decode image layer");
                    let value = match task {
                        Some(task) => wait_task(task)?,
                        None => plan.document.layers[layer.source].decode(layer.cel)?,
                    };
                    sources.cache_decoded(&key, value, tag, speculative)
                };
                let (source, layout, _) = upload(
                    compositor,
                    key,
                    plan,
                    &decoded,
                    tag,
                    speculative,
                    submissions,
                )?;
                (source, layout)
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
        while let Some(group) = groups.next_if(|g| g.end == index + 1) {
            let start = layers.len() - group.children;
            let buffer = composite_stack(compositor, &mut layers[start..], size, submissions)?;
            layers.truncate(start);
            layers.push((group.params, buffer));
        }
    }
    let output = composite_stack(compositor, &mut layers, size, submissions)?;
    let bytes = output.len();
    compositor
        .layered_sources
        .flattened
        .insert(flat_key, output.clone(), bytes, tag, speculative);
    Ok(output)
}

// Composite clipped siblings over their transformed base in isolation. The
// shader preserves base coverage, then the base blend and opacity apply once.
fn composite_stack(
    compositor: &mut Compositor,
    layers: &mut [(Nv12LayerParams, Buffer)],
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
) -> Result<Buffer, String> {
    let mut draw = |stack: &[(Nv12LayerParams, Buffer)]| {
        composite_into(&mut compositor.renderer, stack, size, 0, submissions)
    };
    if !layers.iter().any(|(p, _)| p.clip_to_base != 0) {
        return draw(layers);
    }
    let mut stack = Vec::with_capacity(layers.len());
    for chain in layers.chunk_by_mut(|_, (p, _)| p.clip_to_base != 0) {
        if chain.len() == 1 {
            stack.push(chain[0].clone());
            continue;
        }
        let base = &mut chain[0].0;
        let mut params = shrimply_visual::raster_modifiers::rgba_params(
            size.0,
            size.1,
            size.0,
            shrimply_render::math::Mat3::IDENTITY,
            base.opacity,
            base.blend_mode,
            shrimply_render::VideoSampleMethod::Bilinear,
        );
        params.noise_seed = base.noise_seed;
        base.blend_mode = shrimply_render::LayerBlendMode::Normal;
        base.opacity = 1.;
        stack.push((params, draw(chain)?));
    }
    draw(&stack)
}
