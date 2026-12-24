use crate::compositor::RasterLayer;
use crate::gpu::{Buffer, ImportedFrame, Renderer, Submission};
use shrimply_preview_render_core::{DecodedImage, FramePlan, Layer, Raster, Source};
use shrimply_render_core::{
    CubeLut, LayerBlendMode, LayerKind, Region, RetainedLayers, VideoSampleMethod,
    aligned_rgba_region, math::Mat3, normal_texel_layer, place_canvas_region,
};
use shrimply_visual_frame::{GpuFrame, VideoFrame};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;
use std::sync::{Arc, Weak};

const IMAGE_CACHE_ENTRIES: usize = 48;
const BACKGROUND_CACHE_ENTRIES: usize = 8;

/// Frame-scoped cache that retains only entries touched during the current frame.
pub(crate) struct FrameCache<K, V> {
    pub(crate) map: HashMap<K, V>,
    used: HashSet<K>,
}

impl<K, V> Default for FrameCache<K, V> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            used: HashSet::new(),
        }
    }
}

impl<K: Eq + Hash + Clone, V> FrameCache<K, V> {
    pub(crate) fn begin_frame(&mut self) {
        self.used.clear();
    }

    pub(crate) fn clear(&mut self) {
        self.map.clear();
        self.used.clear();
    }

    pub(crate) fn mark(&mut self, key: K) {
        self.used.insert(key);
    }

    pub(crate) fn retain_used(&mut self) {
        self.map.retain(|k, _| self.used.contains(k));
    }

    pub(crate) fn retain_with(&mut self, mut keep: impl FnMut(&K, &mut V, bool) -> bool) {
        self.map.retain(|k, v| keep(k, v, self.used.contains(k)));
    }

    pub(crate) fn get_or_try_insert(
        &mut self,
        key: K,
        create: impl FnOnce() -> Result<V, String>,
    ) -> Result<&mut V, String> {
        self.used.insert(key.clone());
        match self.map.entry(key) {
            std::collections::hash_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
            std::collections::hash_map::Entry::Vacant(entry) => Ok(entry.insert(create()?)),
        }
    }
}

pub(crate) type CacheTag = (u128, (panko_core::Time, panko_core::Time));

struct CacheEntry<V> {
    value: V,
    bytes: usize,
    stamp: u64,
    items: HashMap<u128, (panko_core::Time, panko_core::Time)>,
}

/// Byte- and entry-bounded playhead-proximity cache for uploaded GPU source assets.
pub(crate) struct TimelineCache<K, V> {
    entries: HashMap<K, CacheEntry<V>>,
    total_bytes: usize,
    max_bytes: usize,
    max_entries: usize,
    unique_item: bool,
    clock: u64,
    playhead_clock: u64,
    playhead: panko_core::Time,
    forward: bool,
    version: u64,
}

impl<K: Eq + Hash + Clone, V> TimelineCache<K, V> {
    pub(crate) fn new(max_bytes: usize, max_entries: usize, unique_item: bool) -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            max_bytes,
            max_entries,
            unique_item,
            clock: 0,
            playhead_clock: 0,
            playhead: panko_core::Time::ZERO,
            forward: false,
            version: 0,
        }
    }

    pub(crate) fn set_playhead(&mut self, playhead: panko_core::Time, forward: bool) {
        if self.playhead != playhead {
            self.playhead = playhead;
            self.playhead_clock = self.clock;
        }
        self.forward = forward;
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn collect_items(&self, out: &mut Vec<u128>) {
        for entry in self.entries.values() {
            out.extend(entry.items.keys().copied());
        }
    }

    pub(crate) fn contains_key(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    pub(crate) fn get(&mut self, key: &K, tag: Option<CacheTag>) -> Option<&V> {
        if !self.entries.contains_key(key) {
            return None;
        }
        if let Some((id, _)) = tag
            && self.unique_item
            && !self.entries[key].items.contains_key(&id)
        {
            self.detach_item(id);
        }
        let entry = self.entries.get_mut(key)?;
        self.clock = self.clock.wrapping_add(1);
        entry.stamp = self.clock;
        if let Some((id, span)) = tag
            && entry.items.insert(id, span).is_none()
        {
            self.version = self.version.wrapping_add(1);
        }
        Some(&entry.value)
    }

    pub(crate) fn clear(&mut self) {
        if self.entries.values().any(|e| !e.items.is_empty()) {
            self.version = self.version.wrapping_add(1);
        }
        self.entries.clear();
        self.total_bytes = 0;
    }

    fn entry_rank(&self, entry: &CacheEntry<V>) -> (u8, panko_core::Time, u64) {
        entry
            .items
            .values()
            .map(|&span| {
                shrimply_preview_render_core::eviction_rank(
                    Some(span),
                    self.playhead,
                    self.forward,
                    entry.stamp,
                )
            })
            .min()
            .unwrap_or_else(|| {
                shrimply_preview_render_core::eviction_rank(
                    None,
                    self.playhead,
                    self.forward,
                    entry.stamp,
                )
            })
    }

    pub(crate) fn prune_items(
        &mut self,
        mut keep: impl FnMut(
            u128,
            (panko_core::Time, panko_core::Time),
        ) -> Option<(panko_core::Time, panko_core::Time)>,
    ) {
        let mut changed = false;
        for entry in self.entries.values_mut() {
            let before = entry.items.len();
            entry.items.retain(|&id, span| {
                if let Some(next_span) = keep(id, *span) {
                    *span = next_span;
                    true
                } else {
                    false
                }
            });
            changed |= entry.items.len() != before;
        }
        if changed {
            self.version = self.version.wrapping_add(1);
        }
    }

    fn detach_item(&mut self, item_id: u128) {
        let mut changed = false;
        for entry in self.entries.values_mut() {
            changed |= entry.items.remove(&item_id).is_some();
        }
        if changed {
            self.version = self.version.wrapping_add(1);
        }
    }

    fn evict_one(&mut self, min_rank: Option<(u8, panko_core::Time, u64)>) -> bool {
        let Some((victim, victim_rank)) = self
            .entries
            .iter()
            .map(|(k, entry)| (k, self.entry_rank(entry)))
            .max_by_key(|(_, rank)| *rank)
            .map(|(k, rank)| (k.clone(), rank))
        else {
            return false;
        };
        if let Some(min_rank) = min_rank
            && victim_rank <= min_rank
        {
            return false;
        }
        if let Some(removed) = self.entries.remove(&victim) {
            self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            if !removed.items.is_empty() {
                self.version = self.version.wrapping_add(1);
            }
            return true;
        }
        false
    }

    pub(crate) fn configure(&mut self, max_bytes: usize, max_entries: usize) {
        self.max_bytes = max_bytes;
        self.max_entries = max_entries;
        while !self.entries.is_empty()
            && (self.entries.len() > self.max_entries || self.total_bytes > self.max_bytes)
        {
            if !self.evict_one(None) {
                break;
            }
        }
    }

    fn can_fit(&self, bytes: usize) -> bool {
        self.max_entries > 0 && bytes <= self.max_bytes
    }

    fn speculative_min_rank(&self, tag: Option<CacheTag>) -> (u8, panko_core::Time, u64) {
        if self.forward {
            // During forward playback, stamp=0 (age=u64::MAX) ensures speculative inserts
            // only evict strictly worse (tier, distance) entries and never thrash same-cut clips.
            shrimply_preview_render_core::eviction_rank(
                tag.map(|(_, span)| span),
                self.playhead,
                true,
                0,
            )
        } else {
            // When paused/scrubbing, protect active clips (tier 0) and entries touched at
            // the current playhead (`stamp >= playhead_clock`), while allowing stale clips
            // from earlier scrub positions to be evicted for upcoming pre-warming.
            (1, panko_core::Time::ZERO, u64::MAX - self.playhead_clock)
        }
    }

    pub(crate) fn can_admit(
        &self,
        key: &K,
        bytes: usize,
        tag: Option<CacheTag>,
        speculative: bool,
    ) -> bool {
        if !self.can_fit(bytes) {
            return false;
        }
        if !speculative {
            return true;
        }
        let existing_bytes = self.entries.get(key).map_or(0, |e| e.bytes);
        let base_len = self
            .entries
            .len()
            .saturating_sub(usize::from(self.entries.contains_key(key)));
        let base_bytes = self.total_bytes.saturating_sub(existing_bytes);
        if base_len < self.max_entries && base_bytes.saturating_add(bytes) <= self.max_bytes {
            return true;
        }
        let min_rank = self.speculative_min_rank(tag);
        let mut evictable_count = 0usize;
        let mut evictable_bytes = 0usize;
        for (k, entry) in &self.entries {
            if k != key && self.entry_rank(entry) > min_rank {
                evictable_count += 1;
                evictable_bytes = evictable_bytes.saturating_add(entry.bytes);
            }
        }
        base_len.saturating_sub(evictable_count) < self.max_entries
            && base_bytes
                .saturating_sub(evictable_bytes)
                .saturating_add(bytes)
                <= self.max_bytes
    }

    pub(crate) fn insert(
        &mut self,
        key: K,
        value: V,
        bytes: usize,
        tag: Option<CacheTag>,
        speculative: bool,
    ) -> bool {
        if !self.can_admit(&key, bytes, tag, speculative) {
            return false;
        }
        let mut items = HashMap::new();
        if let Some(old) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            items = old.items;
        }
        let min_rank = speculative.then(|| self.speculative_min_rank(tag));
        while !self.entries.is_empty()
            && (self.entries.len() >= self.max_entries
                || self.total_bytes.saturating_add(bytes) > self.max_bytes)
        {
            if !self.evict_one(min_rank) {
                break;
            }
        }
        if let Some((id, span)) = tag {
            if self.unique_item {
                self.detach_item(id);
            }
            if items.insert(id, span).is_none() {
                self.version = self.version.wrapping_add(1);
            }
        }
        self.clock = self.clock.wrapping_add(1);
        self.entries.insert(
            key,
            CacheEntry {
                value,
                bytes,
                stamp: self.clock,
                items,
            },
        );
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SampledImage {
    buffer_id: u64,
    inverse: [u32; 9],
    target: [u32; 2],
    sample_method: VideoSampleMethod,
}

#[derive(PartialEq, Eq)]
pub(super) struct StillFrame {
    layers: Box<[(SampledImage, u32, LayerBlendMode)]>,
    background: u32,
}

pub(super) struct Sources {
    pub(super) last_still: Option<(StillFrame, Buffer, Submission)>,
    images: TimelineCache<u64, Buffer>,
    backgrounds: TimelineCache<Vec<u8>, Buffer>,
    sampled_images: RetainedLayers<SampledImage, Buffer>,
    sample_time: Option<panko_core::Time>,
    candidate: Option<StillFrame>,
    previous_candidate: Option<StillFrame>,
    previous_samples: HashSet<SampledImage>,
    frame_samples: HashSet<SampledImage>,
    videos: FrameCache<usize, Rc<ImportedFrame>>,
    raster_frames: FrameCache<u64, Buffer>,
    live_rgba: FrameCache<u64, Buffer>,
    luts: FrameCache<usize, (Weak<CubeLut>, Buffer)>,
    budget_gen: u64,
}

impl Default for Sources {
    fn default() -> Self {
        let b = ika_video_render::device::gpu_cache_budget();
        Self {
            last_still: None,
            images: TimelineCache::new(
                b.image_cache_bytes,
                b.image_cache_entries.max(IMAGE_CACHE_ENTRIES),
                true,
            ),
            backgrounds: TimelineCache::new(
                b.background_cache_bytes,
                BACKGROUND_CACHE_ENTRIES,
                true,
            ),
            sampled_images: RetainedLayers::default(),
            sample_time: None,
            candidate: None,
            previous_candidate: None,
            previous_samples: HashSet::new(),
            frame_samples: HashSet::new(),
            videos: FrameCache::default(),
            raster_frames: FrameCache::default(),
            live_rgba: FrameCache::default(),
            luts: FrameCache::default(),
            budget_gen: ika_video_render::device::gpu_cache_budget_generation(),
        }
    }
}

impl Sources {
    pub(super) fn cache_versions(&self) -> (u64, u64) {
        (self.images.version(), self.backgrounds.version())
    }

    pub(super) fn collect_cached_items(&self, out: &mut Vec<u128>) {
        self.images.collect_items(out);
        self.backgrounds.collect_items(out);
    }

    pub(super) fn set_playhead(&mut self, time: panko_core::Time, forward: bool) {
        self.images.set_playhead(time, forward);
        self.backgrounds.set_playhead(time, forward);
    }

    pub(super) fn prune_items(
        &mut self,
        mut keep: impl FnMut(
            u128,
            (panko_core::Time, panko_core::Time),
        ) -> Option<(panko_core::Time, panko_core::Time)>,
    ) {
        self.images.prune_items(&mut keep);
        self.backgrounds.prune_items(&mut keep);
    }

    pub(super) fn sync_budget(&mut self) {
        let generation = ika_video_render::device::gpu_cache_budget_generation();
        if self.budget_gen != generation {
            let b = ika_video_render::device::gpu_cache_budget();
            self.images.configure(
                b.image_cache_bytes,
                b.image_cache_entries.max(IMAGE_CACHE_ENTRIES),
            );
            self.backgrounds
                .configure(b.background_cache_bytes, BACKGROUND_CACHE_ENTRIES);
            if ika_video_render::device::vram_pressure()
                == ika_video_render::device::MemoryPressure::Critical
            {
                self.last_still = None;
                self.sampled_images.clear();
            }
            self.budget_gen = generation;
        }
    }

    pub(super) fn begin_frame(&mut self, time: panko_core::Time, forward: bool) {
        self.set_playhead(time, forward);
        self.sync_budget();
        // A second render at the same position is not evidence of a hold.
        if self.sample_time.replace(time) != Some(time) {
            std::mem::swap(&mut self.previous_samples, &mut self.frame_samples);
            self.previous_candidate = self.candidate.take();
        } else {
            self.candidate = None;
        }
        self.frame_samples.clear();
        self.videos.begin_frame();
        self.raster_frames.begin_frame();
        self.live_rgba.begin_frame();
        self.luts.begin_frame();
    }

    pub(super) fn retain_used(&mut self) {
        self.videos.retain_with(|_, frame, used| {
            // Dropping an in-flight import would wait on the GPU.
            used || !frame.completed().expect("poll imported video frame")
        });
        self.raster_frames.retain_used();
        self.live_rgba.retain_used();
        self.luts
            .retain_with(|_, (lut, _), used| used && lut.strong_count() > 0);
    }

    pub(super) fn has_image(&self, identity: u64) -> bool {
        self.images.contains_key(&identity)
    }

    fn get_lut(&self, lut: &Arc<CubeLut>) -> Option<&Buffer> {
        let key = Arc::as_ptr(lut) as usize;
        self.luts.map.get(&key).and_then(|(cached, buffer)| {
            cached
                .upgrade()
                .is_some_and(|existing| Arc::ptr_eq(&existing, lut))
                .then_some(buffer)
        })
    }

    pub(super) fn has_lut(&self, lut: &Arc<CubeLut>) -> bool {
        self.get_lut(lut).is_some()
    }

    pub(super) fn insert_lut(
        &mut self,
        renderer: &Renderer,
        lut: &Arc<CubeLut>,
        bytes: &[u8],
    ) -> Result<(), String> {
        let key = Arc::as_ptr(lut) as usize;
        self.luts.mark(key);
        if self.get_lut(lut).is_none() {
            let buffer = renderer.upload(bytes)?;
            self.luts.map.insert(key, (Arc::downgrade(lut), buffer));
        }
        Ok(())
    }

    pub(super) fn lut(
        &mut self,
        renderer: &Renderer,
        lut: &Arc<CubeLut>,
    ) -> Result<Buffer, String> {
        let key = Arc::as_ptr(lut) as usize;
        self.luts.mark(key);
        if let Some(buffer) = self.get_lut(lut) {
            return Ok(buffer.clone());
        }
        let buffer = renderer.upload(&lut.pack_rgba32f_bytes())?;
        self.luts
            .map
            .insert(key, (Arc::downgrade(lut), buffer.clone()));
        Ok(buffer)
    }

    pub(super) fn live_rgba(
        &mut self,
        renderer: &Renderer,
        serial: u64,
        rgba: &[u8],
    ) -> Result<Buffer, String> {
        Ok(self
            .live_rgba
            .get_or_try_insert(serial, || renderer.upload(rgba))?
            .clone())
    }

    pub(super) fn raster(
        &mut self,
        renderer: &mut Renderer,
        source: &Source,
        tag: Option<CacheTag>,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        match source {
            Source::Image(image) => self.image(renderer, image, tag),
            Source::RasterFrame(image) => self.raster_frame(renderer, image),
            Source::Video(video) => self.video(renderer, video),
            Source::Background(uniforms) => self.background(renderer, uniforms, tag, submissions),
            _ => unreachable!("expected a raster input"),
        }
    }

    pub(super) fn background(
        &mut self,
        renderer: &mut Renderer,
        uniforms: &shrimply_render_core::background_shader::BackgroundUniforms,
        tag: Option<CacheTag>,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        let key = uniforms.as_bytes().to_vec();
        if let Some(cached) = self.backgrounds.get(&key, tag) {
            return Ok(cached.clone());
        }
        // Solid colors are encoded as a constant gradient. Reuse the already
        // compiled canvas clear instead of compiling every procedural generator.
        let (buffer, sub) = if uniforms.common.kind
            == shrimply_render_core::background_shader::BackgroundKind::ColorGradient
            && uniforms.gradient.mode == 0
        {
            let color = shrimply_render_core::Color::from_srgba(uniforms.gradient.color_a);
            renderer
                .composite_buffers(
                    &[],
                    uniforms.common.width,
                    uniforms.common.height,
                    color.to_rgba_u32(),
                )?
                .into_parts()
        } else {
            renderer.background(uniforms)?
        };
        submissions.push(sub);
        let bytes = buffer.len();
        self.backgrounds
            .insert(key, buffer.clone(), bytes, tag, false);
        Ok(buffer)
    }

    fn raster_frame(&mut self, renderer: &Renderer, image: &Raster) -> Result<Buffer, String> {
        Ok(self
            .raster_frames
            .get_or_try_insert(image.identity(), || renderer.upload(&image.rgba8()?))?
            .clone())
    }

    pub(super) fn warm_image(
        &mut self,
        renderer: &Renderer,
        image: &Raster,
        tag: CacheTag,
    ) -> Result<bool, String> {
        let identity = image.identity();
        if self.images.get(&identity, Some(tag)).is_some() {
            return Ok(true);
        }
        let rgba = image.rgba8()?;
        if !self
            .images
            .can_admit(&identity, rgba.len(), Some(tag), true)
        {
            return Ok(false);
        }
        let _upload = shrimply_profiling::measure("Vulkan rendering / Upload image");
        let buffer = renderer.upload(rgba.as_ref())?;
        let bytes = buffer.len();
        let inserted = self.images.insert(identity, buffer, bytes, Some(tag), true);
        if inserted {
            // Start the queued write now, even during an empty section of the timeline.
            renderer.queue().submit([]);
        }
        Ok(inserted)
    }

    fn image(
        &mut self,
        renderer: &Renderer,
        image: &Raster,
        tag: Option<CacheTag>,
    ) -> Result<Buffer, String> {
        let id = image.identity();
        if let Some(cached) = self.images.get(&id, tag) {
            return Ok(cached.clone());
        }
        let _upload = shrimply_profiling::measure("Vulkan rendering / Upload image");
        let buffer = renderer.upload(image.rgba8()?.as_ref())?;
        let bytes = buffer.len();
        self.images.insert(id, buffer.clone(), bytes, tag, false);
        Ok(buffer)
    }

    fn still_sample(
        &mut self,
        layer: &Layer,
        (p, buffer): &RasterLayer,
        target: [u32; 2],
    ) -> Option<SampledImage> {
        if p.kind != LayerKind::Rgba || !normal_texel_layer(p) {
            return None;
        }
        match &layer.source {
            Source::Image(image)
                if [p.source_width, p.source_height] == image.size()
                    && (!layer.has_effects()
                        || self.images.get(&image.identity(), layer.cache_tag())?.id()
                            == buffer.id()) => {}
            Source::LayeredImage(_) | Source::Background(_) if !layer.has_effects() => {}
            _ => return None,
        }
        // A flattened document gets a new immutable buffer for every distinct
        // evaluated layer stack, including changed visibility or animation cels.
        Some(SampledImage {
            buffer_id: buffer.id(),
            inverse: p.inverse.to_cols_array().map(f32::to_bits),
            target,
            sample_method: p.sample_method,
        })
    }

    // Only keep pixels if the evaluated composite held across timeline positions.
    pub(super) fn held_frame(&mut self, key: Option<StillFrame>) -> Option<StillFrame> {
        if self.previous_candidate == key {
            return key;
        }
        self.candidate = key;
        None
    }

    pub(super) fn still_frame(
        &mut self,
        plan: &FramePlan,
        layers: &[RasterLayer],
        target: [u32; 2],
        background: u32,
    ) -> Option<StillFrame> {
        let (_, _, bytes) = crate::effects::rgba_counts(target.into(), "Still frame").ok()?;
        if layers.is_empty()
            || plan.layers.len() != layers.len()
            || !RetainedLayers::<SampledImage, Buffer>::can_retain(bytes, layers.len())
        {
            return None;
        }
        let layers = plan
            .layers
            .iter()
            .zip(layers)
            .map(|(layer, rendered)| {
                let sample = self.still_sample(layer, rendered, target)?;
                Some((sample, rendered.0.opacity.to_bits(), rendered.0.blend_mode))
            })
            .collect::<Option<_>>()?;
        Some(StillFrame { layers, background })
    }

    /// Rasterize stable stills into their clipped canvas region once per transform.
    pub(super) fn reuse_still_samples(
        &mut self,
        renderer: &mut Renderer,
        source: &[Layer],
        layers: &mut [RasterLayer],
        target: [u32; 2],
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        if source.len() != layers.len() {
            return Ok(());
        }
        let mut retained_bytes = 0usize;
        let mut retained_layers = 0;
        for (layer, rendered) in source.iter().zip(layers) {
            let Some(key) = self.still_sample(layer, rendered, target) else {
                continue;
            };
            let (parameters, buffer) = rendered;
            if parameters.opacity <= 0. || aligned_rgba_region(parameters, target).is_some() {
                continue;
            }
            let source_size = [parameters.source_width, parameters.source_height];
            self.frame_samples.insert(key);
            let cached = self.sampled_images.get(Some(&key));
            let region = match &cached {
                Some((_, region)) => *region,
                None if !self.previous_samples.contains(&key) => continue,
                None => {
                    let Some(region) =
                        Region::from_inverse_affine(parameters.inverse, source_size, target)
                    else {
                        continue;
                    };
                    region
                }
            };
            let (_, _, bytes) = crate::effects::rgba_counts(region.size.into(), "Still image")?;
            if !RetainedLayers::<SampledImage, Buffer>::can_retain(
                retained_bytes.saturating_add(bytes),
                retained_layers + 1,
            ) {
                continue;
            }
            retained_bytes += bytes;
            retained_layers += 1;
            let samples = match cached {
                Some((samples, _)) => {
                    shrimply_profiling::increment("Preview / Filtered images reused");
                    samples
                }
                None => {
                    let mut input = *parameters;
                    input.opacity = 1.;
                    input.blend_mode = LayerBlendMode::Normal;
                    let (samples, submission) = renderer
                        .composite_region(&[(input, buffer.clone())], &[], region, 0)?
                        .into_parts();
                    submissions.push(submission);
                    self.sampled_images
                        .insert(Some(key), &(samples.clone(), region), bytes);
                    shrimply_profiling::increment("Preview / Filtered images cached");
                    samples
                }
            };
            parameters.kind = LayerKind::Rgba;
            parameters.inverse = Mat3::IDENTITY;
            place_canvas_region(parameters, region);
            parameters.sample_method = VideoSampleMethod::Nearest;
            parameters.rgba_pitch = region.size[0] * size_of::<u32>() as u32;
            *buffer = samples;
        }
        Ok(())
    }

    pub(super) fn video(
        &mut self,
        renderer: &mut Renderer,
        video: &Arc<VideoFrame>,
    ) -> Result<Buffer, String> {
        let key = Arc::as_ptr(video) as usize;
        let imported = self.videos.get_or_try_insert(key, || {
            Ok(Rc::new(ImportedFrame::import(renderer, video.clone())?))
        })?;
        Ok(imported.output.clone())
    }

    pub(super) fn video_import(&self, video: &Arc<VideoFrame>) -> Rc<ImportedFrame> {
        self.videos.map[&(Arc::as_ptr(video) as usize)].clone()
    }

    pub(super) fn decoded(
        &mut self,
        renderer: &mut Renderer,
        image: &DecodedImage,
    ) -> Result<Buffer, String> {
        match image {
            DecodedImage::Raster(image) => self.raster_frame(renderer, image),
            DecodedImage::Video(video) => self.video(renderer, video),
        }
    }
}
