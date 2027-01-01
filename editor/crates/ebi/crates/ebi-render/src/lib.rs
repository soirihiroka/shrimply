//! Retained 2D scene commands, WebGPU rendering, and explicit native readback.
#![recursion_limit = "256"]

use ebi_core::{cache::Cache, *};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};
use web_time::Instant;

mod draw;
mod geometry;
mod gpu;
mod history;
mod puppet;
pub use inochi2d;
pub mod inspector;
mod pick;
mod texture;
mod video;

pub use gpu::{GpuRenderer, wgpu};
#[cfg(not(target_arch = "wasm32"))]
pub use ika::video::DecoderBackend as VideoBackend;
pub use ika::video::Mode as VideoMode;
pub use pick::{Hit, RenderedElement};
#[cfg(target_arch = "wasm32")]
pub use texture::TextureBake;
pub use texture::{install_texture_drawing, install_texture_shader};
#[cfg(not(target_arch = "wasm32"))]
pub use video::Frame as VideoFrame;

pub(crate) fn elapsed_micros(started: Instant) -> u64 {
    started.elapsed().as_micros().try_into().unwrap_or(u64::MAX)
}

#[derive(Clone, Debug)]
pub struct Options {
    pub width: u32,
    pub height: u32,
    pub logical_width: Fraction,
    pub logical_height: Fraction,
    pub max_pixels: usize,
    pub max_work: usize,
    pub encode_png: bool,
}

impl Options {
    pub fn for_animation(animation: &Animation) -> Self {
        let (logical_width, logical_height) = animation.logical_size();
        Self {
            width: animation.width,
            height: animation.height,
            logical_width,
            logical_height,
            max_pixels: 16_777_216,
            max_work: 67_108_864,
            encode_png: true,
        }
    }

    fn validate_pixels(&self) -> Result<(), String> {
        let pixels = (self.width as usize)
            .checked_mul(self.height as usize)
            .ok_or("output dimensions overflow")?;
        if pixels == 0 || pixels > self.max_pixels {
            return Err(format!(
                "output needs {pixels} pixels; limit {}",
                self.max_pixels
            ));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Scene {
    animation: Arc<Animation>,
    key: String,
    times: Arc<SampleTimes>,
    layer_times: Arc<[SampleTimes]>,
    shader_images: bool,
    has_video: bool,
    #[cfg(target_arch = "wasm32")]
    video_entries: Arc<[video::Entry]>,
}
impl Scene {
    pub fn animation(&self) -> &Animation {
        &self.animation
    }
    pub fn has_video(&self) -> bool {
        self.has_video
    }

    /// Host inputs change values at time zero. Layout, layer clocks and media stay shared.
    pub fn with_inputs(&self, inputs: &reactive::CellInputs) -> Result<Self, String> {
        let mut sample = self.clone();
        Arc::make_mut(&mut sample.animation).reactive =
            self.animation.reactive.with_inputs(inputs)?;
        sample.key = digest_json(&(&self.key, inputs))?;
        Ok(sample)
    }

    pub fn new(animation: Animation) -> Result<Self, String> {
        Renderer::default().prepare(animation)
    }
}

#[derive(Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
    pub render_micros: u64,
}

/// Immutable scene commands shared by picking and WebGPU presentation.
pub struct Recording {
    pub width: u32,
    pub height: u32,
    pub record_micros: u64,
    work: usize,
    bytes: usize,
    has_video: bool,
    pub(crate) clear: [f32; 4],
    pub(crate) preserves_opaque_alpha: bool,
    pub(crate) backdrop: bool,
    pub(crate) commands: Vec<draw::Command>,
    element_tree: OnceLock<Arc<[RenderedElement]>>,
}
impl Recording {
    fn new(
        width: u32,
        height: u32,
        started: Instant,
        work: usize,
        commands: Vec<draw::Command>,
        has_video: bool,
        clear: [f32; 4],
    ) -> Self {
        let bytes = std::mem::size_of::<Self>() + draw::Command::retained_bytes(&commands);
        let backdrop = commands
            .iter()
            .any(ika::gpu::scene::DrawCommand::reads_backdrop);
        let preserves_opaque_alpha = commands.iter().all(draw::Command::preserves_opaque_alpha);
        Self {
            width,
            height,
            record_micros: elapsed_micros(started),
            work,
            bytes,
            has_video,
            clear,
            preserves_opaque_alpha,
            backdrop,
            commands,
            element_tree: OnceLock::new(),
        }
    }

    pub fn is_opaque(&self) -> bool {
        self.clear[3] >= 1.0 && self.preserves_opaque_alpha
    }

    pub fn overlay(base: Arc<Self>, overlay: Arc<Self>) -> Result<Self, String> {
        if (base.width, base.height) != (overlay.width, overlay.height) {
            return Err("Ebi overlay dimensions differ from the base frame".into());
        }
        let work = base
            .work
            .checked_add(overlay.work)
            .ok_or("Ebi overlay work overflow")?;
        if overlay.clear[3] >= 1.0 {
            return Ok(Self::new(
                overlay.width,
                overlay.height,
                Instant::now(),
                overlay.work,
                vec![draw::Command::Replay(overlay.clone())],
                overlay.has_video,
                overlay.clear,
            ));
        }
        let has_video = base.has_video || overlay.has_video;
        let clear = base.clear;
        Ok(Self::new(
            base.width,
            base.height,
            Instant::now(),
            work,
            vec![draw::Command::Replay(base), draw::Command::Replay(overlay)],
            has_video,
            clear,
        ))
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn video_frames(&self) -> Vec<&VideoFrame> {
        let mut frames: Vec<&VideoFrame> = Vec::new();
        if self.has_video {
            draw::Command::visit_with_scene_textures(
                &self.commands,
                &|rec| rec.has_video,
                &mut |cmd| {
                    if let draw::Command::Draw(p) = cmd
                        && let draw::Payload::Image(draw::Image::NativeVideo(v)) = &p.payload
                        && !frames.iter().any(|f| f.frame.id() == v.frame.id())
                    {
                        frames.push(v);
                    }
                },
            );
        }
        frames
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn rasterize(&self, encode_png: bool) -> Result<Frame, String> {
        gpu::read_frame(self, encode_png, false)
    }
}

/// Independent bounds for calculated states and GPU command recordings.
#[derive(Clone, Copy, Debug)]
pub struct CacheLimits {
    pub entries: usize,
    pub state_bytes: usize,
    pub recording_bytes: usize,
}
impl Default for CacheLimits {
    fn default() -> Self {
        const MIB: usize = 1024 * 1024;
        Self {
            entries: 256,
            state_bytes: 64 * MIB,
            recording_bytes: 64 * MIB,
        }
    }
}

/// A calculated layout snapshot, independent of raster output and recording work limits.
pub struct FrameState {
    elements: Vec<Element>,
    roots: Vec<usize>,
    bytes: usize,
    pub compute_micros: u64,
}
impl FrameState {
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct StateKey {
    scene: String,
    shader_images: bool,
    root: Option<usize>,
    font_epoch: Option<ebi_data::font::FontEpoch>,
    time: Fraction,
    width: Fraction,
    height: Fraction,
}
#[derive(Clone, PartialEq, Eq, Hash)]
struct RecordKey {
    state: StateKey,
    width: u32,
    height: u32,
    max_work: usize,
    max_pixels: usize,
}

pub struct Renderer {
    // Keep both meshes for alternating fills and outlines.
    box_meshes: [Option<draw::BoxMesh>; 2],
    #[cfg(not(target_arch = "wasm32"))]
    landscape_index: ika::gpu::raytrace::LandscapeIndex,
    states: Cache<StateKey, FrameState>,
    recordings: Cache<RecordKey, Recording>,
    model_textures: Cache<u64, Vec<ika::gpu::canvas::Bitmap>>,
    pub(crate) scene_textures: Cache<u64, draw::CachedSceneTexture>,
    previous: Option<(String, Arc<Animation>)>,
    pub cache_hits: u64,
    pub state_cache_hits: u64,
    pub states_computed: u64,
    pub layer_state_hits: u64,
    pub layer_recording_hits: u64,
    pub layers_computed: u64,
    pub layers_recorded: u64,
    pub geometry_cache_hits: u64,
    pub geometries_prepared: u64,
    pub geometry_key_hits: u64,
    geometry_cache: Cache<String, geometry::PreparedPath>,
    geometry_hints: BTreeMap<geometry::GeometryIdentity, geometry::GeometryHint>,
    video: video::Playback,
}
impl Default for Renderer {
    fn default() -> Self {
        Self::with_cache_limits(CacheLimits::default())
    }
}

impl Renderer {
    /// Include this scene's host caches and the active presentation device, if any.
    pub fn memory_usage(&self, gpu: Option<&GpuRenderer>) -> ika::gpu::memory::MemoryUsage {
        let usage = gpu.map(GpuRenderer::memory_usage);
        #[cfg(not(target_arch = "wasm32"))]
        let usage = usage.or_else(ika::gpu::scene::headless_memory_usage);
        let mut usage = usage.unwrap_or_else(|| ika::gpu::memory::MemoryUsage::capture(None));
        let textures = ebi_core::math::texture::cache_stats();
        usage.ram.caches.extend([
            ("states", self.states.usage().into()),
            ("recordings", self.recordings.usage().into()),
            ("model_textures", self.model_textures.usage().into()),
            ("scene_textures", self.scene_textures.usage().into()),
            ("geometry", self.geometry_cache.usage().into()),
            #[cfg(not(target_arch = "wasm32"))]
            ("landscape_index", self.landscape_index.usage().into()),
            ("shared_textures", (textures.bytes, textures.entries).into()),
        ]);
        usage
    }

    fn record_with(
        &mut self,
        options: &Options,
        has_video: bool,
        draw: impl FnOnce(&mut draw::Drawing<'_>) -> Result<(), String>,
    ) -> Result<Recording, String> {
        let started = Instant::now();
        let mut drawing = draw::Drawing::new(self, options.max_work);
        draw(&mut drawing)?;
        Ok(Recording::new(
            options.width,
            options.height,
            started,
            options.max_work - drawing.work,
            drawing.commands,
            has_video,
            [0.0; 4],
        ))
    }

    pub fn with_cache_limits(limits: CacheLimits) -> Self {
        Self {
            states: Cache::new(limits.state_bytes, limits.entries),
            box_meshes: [None, None],
            #[cfg(not(target_arch = "wasm32"))]
            landscape_index: ika::gpu::raytrace::LandscapeIndex::new(if limits.entries == 0 {
                0
            } else {
                limits.recording_bytes
            }),
            recordings: Cache::new(limits.recording_bytes, limits.entries),
            model_textures: Cache::new(limits.recording_bytes, limits.entries),
            scene_textures: Cache::new(limits.recording_bytes, limits.entries),
            previous: None,
            cache_hits: 0,
            state_cache_hits: 0,
            states_computed: 0,
            layer_state_hits: 0,
            layer_recording_hits: 0,
            layers_computed: 0,
            layers_recorded: 0,
            geometry_cache_hits: 0,
            geometries_prepared: 0,
            geometry_key_hits: 0,
            geometry_cache: Cache::new(
                geometry::MAX_GEOMETRY_CACHE_BYTES,
                geometry::MAX_GEOMETRY_CACHE_ENTRIES,
            ),
            geometry_hints: BTreeMap::new(),
            video: video::Playback::default(),
        }
    }

    pub fn prepare(&mut self, animation: Animation) -> Result<Scene, String> {
        #[cfg(not(target_arch = "wasm32"))]
        install_texture_drawing();
        install_texture_shader();
        self.retain_live_geometry();
        let key = digest(&animation.visual_key()?);
        let times = SampleTimes::new(&animation);
        let layer_times = SampleTimes::for_layers(&animation);
        if let Some((old_key, old)) = &self.previous
            && old_key != &key
        {
            let diff = TimelineDiff::between(old, &animation);
            let update = |mut state: StateKey| {
                if state.scene == *old_key {
                    if diff.affects(state.time) {
                        return None;
                    }
                    state.scene = key.clone();
                    state.time = match state.root {
                        Some(root) => layer_times.get(root)?.canonical(state.time),
                        None => times.canonical(state.time),
                    }
                    .expect("cached sample time");
                }
                Some(state)
            };
            self.states.rekey(&update);
            self.recordings.rekey(|mut record| {
                record.state = update(record.state)?;
                Some(record)
            });
        }
        let animation = Arc::new(animation);
        let has_video = animation.layers.iter().any(|l| video::contains(&l.element))
            || animation.list_views.elements().any(video::contains);
        if !has_video {
            self.video.clear();
        }
        self.previous = Some((key.clone(), animation.clone()));
        Ok(Scene {
            shader_images: animation.reactive.has_shader_images(),
            #[cfg(target_arch = "wasm32")]
            video_entries: video::Entry::collect(&animation).into(),
            animation,
            key,
            times: Arc::new(times),
            layer_times: layer_times.into(),
            has_video,
        })
    }

    pub fn validate_geometry(&mut self, scene: &Scene) -> Result<(), String> {
        fn visit(element: &Element, renderer: &mut Renderer) -> Result<(), String> {
            let path = match element.geometry.as_ref() {
                Geometry::Box { .. } => [element.layout.width, element.layout.height]
                    .into_iter()
                    .all(|d| d.is_some_and(|n| n.unit == Unit::Length)),
                Geometry::Media { asset, .. } => {
                    if matches!(asset.source(), ebi_core::media::Source::Encoded(_)) {
                        ebi_data::media::prepare(asset, ebi_data::Limits::default())?;
                    }
                    false
                }
                Geometry::Code { .. } => false,
                _ => true,
            };
            if path {
                geometry::prepared_path(element, renderer)?;
            }
            for child in element.geometry.children().into_iter().flatten() {
                visit(child, renderer)?;
            }
            Ok(())
        }
        for element in scene
            .animation
            .layers
            .iter()
            .map(|l| &l.element)
            .chain(scene.animation.list_views.elements())
        {
            visit(element, self)?;
        }
        Ok(())
    }

    fn retain_live_geometry(&mut self) {
        self.geometry_hints.retain(|_, hint| hint.alive());
        let live: std::collections::BTreeSet<_> = self
            .geometry_hints
            .values()
            .map(|h| h.key.as_str())
            .collect();
        self.geometry_cache
            .rekey(|key| live.contains(key.as_str()).then_some(key));
    }

    pub fn clear_cache(&mut self) {
        self.geometry_cache.clear();
        self.geometry_hints.clear();
        self.clear_scene_cache();
    }

    /// A refreshed scene can still reference the same immutable paths. Keep
    /// their bounded, content-keyed cache while discarding scene-dependent data.
    pub fn clear_scene_cache(&mut self) {
        self.box_meshes = [None, None];
        #[cfg(not(target_arch = "wasm32"))]
        self.landscape_index.clear();
        self.recordings.clear();
        self.scene_textures.clear();
        self.model_textures.clear();
        self.states.clear();
        self.previous = None;
        self.video.clear();
        self.retain_live_geometry();
    }

    pub fn frame_state(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<FrameState>, String> {
        self.frame_state_at(scene, state_key(scene, time, options, false)?, options)
    }

    fn frame_state_at(
        &mut self,
        scene: &Scene,
        key: StateKey,
        options: &Options,
    ) -> Result<Arc<FrameState>, String> {
        if let Some(state) = self.states.get(&key) {
            self.state_cache_hits += 1;
            return Ok(state);
        }
        let started = Instant::now();
        let (elements, roots, bytes) = self.layout_history(scene, &key, options)?;
        let state = Arc::new(FrameState {
            elements,
            roots,
            bytes,
            compute_micros: elapsed_micros(started),
        });
        self.states_computed += 1;
        self.states.insert(key, state.clone(), bytes);
        Ok(state)
    }

    pub fn record(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Recording>, String> {
        self.record_mode(scene, time, options, false, VideoMode::Export)
    }

    pub fn record_gpu(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Recording>, String> {
        self.record_gpu_video(scene, time, options, VideoMode::Export)
    }

    pub fn record_gpu_video(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        self.record_mode(scene, time, options, true, mode)
    }

    pub fn set_video_waker(&mut self, wake: Option<video::Wake>) {
        self.video.set_waker(wake);
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_video_backend(&mut self, backend: VideoBackend) {
        self.video.set_backend(backend);
    }
    #[cfg(target_arch = "wasm32")]
    pub fn video_decoder(&self) -> &ika::video::BrowserDecoder {
        &self.video.decoder
    }
    #[cfg(target_arch = "wasm32")]
    pub fn video_decoder_mut(&mut self) -> &mut ika::video::BrowserDecoder {
        &mut self.video.decoder
    }
    #[cfg(target_arch = "wasm32")]
    pub fn set_video_webgpu(
        &mut self,
        device: wgpu::Device,
        queue: wgpu::Queue,
        enable_prores: bool,
    ) {
        self.video.set_webgpu(device, queue, enable_prores);
    }
    pub fn video_changed(&self) -> bool {
        self.video.changed()
    }
    pub fn video_pending(&self) -> bool {
        self.video.pending()
    }
    #[cfg(target_arch = "wasm32")]
    pub fn prepare_video_start(&mut self, scene: &Scene, time: Fraction) -> bool {
        self.video.begin_frame();
        let ready = self.video.prewarm(scene, time, true).unwrap_or(true);
        self.video.end_frame();
        ready
    }
    pub fn video_missing_frame(&self) -> bool {
        self.video.missing_frame()
    }

    fn record_mode(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        shader_images: bool,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        let started = Instant::now();
        options.validate_pixels()?;
        let key = RecordKey {
            state: state_key(scene, time, options, shader_images)?,
            width: options.width,
            height: options.height,
            max_work: options.max_work,
            max_pixels: options.max_pixels,
        };
        if !scene.has_video
            && let Some(recording) = self.recordings.get(&key)
        {
            self.cache_hits += 1;
            return Ok(recording);
        }
        let state = self.frame_state_at(scene, key.state.clone(), options)?;
        self.video.begin_frame();
        let drawn = self.draw_history(scene, &state, &key, options, time, mode);
        #[cfg(target_arch = "wasm32")]
        if drawn.is_ok() && scene.has_video && mode == VideoMode::Playback {
            let _ = self.video.prewarm(scene, time, false);
        }
        self.video.end_frame();
        let (work, commands, clear) = drawn?;
        let recording = Arc::new(Recording::new(
            options.width,
            options.height,
            started,
            work,
            commands,
            scene.has_video,
            clear,
        ));
        if !scene.has_video {
            self.recordings
                .insert(key, recording.clone(), recording.bytes());
        }
        Ok(recording)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn render(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Frame>, String> {
        self.render_frame(scene, time, options, false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_opaque(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Frame>, String> {
        self.render_frame(scene, time, options, true)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn render_frame(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        opaque: bool,
    ) -> Result<Arc<Frame>, String> {
        let started = Instant::now();
        let recording = self.record_gpu(scene, time, options)?;
        let mut frame = gpu::read_frame(&recording, options.encode_png && !opaque, opaque)?;
        frame.render_micros = elapsed_micros(started);
        Ok(Arc::new(frame))
    }
}

fn state_key(
    scene: &Scene,
    time: Fraction,
    options: &Options,
    shader_images: bool,
) -> Result<StateKey, String> {
    Ok(StateKey {
        scene: scene.key.clone(),
        shader_images: shader_images && scene.shader_images,
        root: None,
        font_epoch: ebi_data::font::system_font_epoch(),
        time: scene.times.canonical(time)?,
        width: options.logical_width,
        height: options.logical_height,
    })
}

fn state_bytes(elements: &[Element], max_depth: usize) -> Result<usize, String> {
    ebi_core::value_budget::retained_bytes(
        elements,
        [],
        0,
        usize::MAX,
        max_depth,
        "frame state byte size overflow",
    )
}
