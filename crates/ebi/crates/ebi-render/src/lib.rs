//! Retained 2D scene commands, WebGPU rendering, and explicit native readback.
#![recursion_limit = "256"]

use ebi_core::*;
use std::{collections::BTreeMap, rc::Rc, sync::Arc};
mod draw;
mod geometry;
mod gpu;
mod history;
pub mod inspector;
pub use gpu::{GpuRenderer, wgpu};
mod pick;
mod svg;
mod texture;
use ebi_core::cache::Cache;
pub use pick::Hit;
#[cfg(target_arch = "wasm32")]
pub use texture::TextureBake;
pub use texture::{install_texture_drawing, install_texture_shader};
use web_time::Instant;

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
        Self {
            width: animation.width,
            height: animation.height,
            logical_width: animation.logical_size().0,
            logical_height: animation.logical_size().1,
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

pub struct Scene {
    animation: Arc<Animation>,
    key: String,
    times: SampleTimes,
    layer_times: Vec<SampleTimes>,
    shader_images: bool,
}
impl Scene {
    pub fn animation(&self) -> &Animation {
        &self.animation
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
    id: u64,
    work: usize,
    bytes: usize,
    pub(crate) backdrop: bool,
    pub(crate) commands: Vec<draw::Command>,
}
impl Recording {
    fn new(
        width: u32,
        height: u32,
        started: Instant,
        work: usize,
        commands: Vec<draw::Command>,
    ) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("recording identity overflow");
        let bytes =
            std::mem::size_of::<Self>() + commands.iter().map(draw::Command::bytes).sum::<usize>();
        let backdrop = commands
            .iter()
            .any(ika::gpu::scene::DrawCommand::reads_backdrop);
        Self {
            width,
            height,
            record_micros: started.elapsed().as_micros().try_into().unwrap_or(u64::MAX),
            id,
            work,
            bytes,
            backdrop,
            commands,
        }
    }
    /// Composite an independently recorded overlay over this canvas.
    pub fn overlay(base: Arc<Self>, overlay: Arc<Self>) -> Result<Self, String> {
        if base.width != overlay.width || base.height != overlay.height {
            return Err("Ebi overlay dimensions differ from the base frame".into());
        }
        let work = base
            .work
            .checked_add(overlay.work)
            .ok_or("Ebi overlay work overflow")?;
        Ok(Self::new(
            base.width,
            base.height,
            Instant::now(),
            work,
            vec![draw::Command::Replay(base), draw::Command::Replay(overlay)],
        ))
    }

    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn rasterize(&self, encode_png: bool) -> Result<Frame, String> {
        gpu::read_frame(self, encode_png, false)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn rasterize_opaque(&self) -> Result<Frame, String> {
        gpu::read_frame(self, false, true)
    }
}

/// Independent bounds for calculated states, GPU command recordings and optional CPU pixels.
#[derive(Clone, Copy, Debug)]
pub struct CacheLimits {
    pub entries: usize,
    pub state_bytes: usize,
    pub recording_bytes: usize,
    pub raster_bytes: usize,
}
impl Default for CacheLimits {
    fn default() -> Self {
        const MIB: usize = 1024 * 1024;
        Self {
            entries: 256,
            state_bytes: 64 * MIB,
            recording_bytes: 64 * MIB,
            raster_bytes: 128 * MIB,
        }
    }
}

/// A calculated layout snapshot, independent of raster output and recording work limits.
pub struct FrameState {
    elements: Vec<Element>,
    roots: Vec<usize>,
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
    // Lazy text/code can acquire glyphs after the initial scene was prepared.
    // Their native font environment must also identify cached future states.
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
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum RasterKind {
    Rgba,
    Png,
    Opaque,
}

pub struct Renderer {
    marker_mesh: Option<draw::MarkerMesh>,
    states: Cache<StateKey, FrameState>,
    recordings: Cache<RecordKey, Recording>,
    #[cfg(not(target_arch = "wasm32"))]
    frames: Cache<(RecordKey, RasterKind), Frame>,
    previous: Option<(String, Arc<Animation>)>,
    pub cache_hits: u64,
    pub state_cache_hits: u64,
    pub states_computed: u64,
    pub layer_state_hits: u64,
    pub layer_recording_hits: u64,
    pub layers_computed: u64,
    pub layers_recorded: u64,
    pub geometry_cache_hits: u64,
    /// Paths built only after drawing or explicit geometry validation demands them.
    pub geometries_prepared: u64,
    /// Stable shared geometry avoids serialization and hashing on repeated draws.
    pub geometry_key_hits: u64,
    geometry_cache: Cache<String, geometry::PreparedPath, Rc<geometry::PreparedPath>>,
    geometry_hints: BTreeMap<geometry::GeometryIdentity, geometry::GeometryHint>,
}
impl Default for Renderer {
    fn default() -> Self {
        Self::with_cache_limits(CacheLimits::default())
    }
}
impl Renderer {
    /// Record already positioned UI elements in viewport coordinates.
    pub fn record_overlay(
        &mut self,
        elements: &[Element],
        options: &Options,
    ) -> Result<Recording, String> {
        let started = Instant::now();
        options.validate_pixels()?;
        let context = draw::Context::new(
            options.width,
            options.height,
            options.logical_width,
            options.logical_height,
        )?;
        let mut drawing = draw::Drawing {
            renderer: self,
            work: options.max_work,
            commands: Vec::new(),
        };
        for element in elements {
            drawing.element(&context, element, Reveal::default())?;
        }
        Ok(Recording::new(
            options.width,
            options.height,
            started,
            options.max_work - drawing.work,
            drawing.commands,
        ))
    }

    pub fn with_cache_limits(limits: CacheLimits) -> Self {
        Self {
            states: Cache::new(limits.state_bytes, limits.entries),
            marker_mesh: None,
            recordings: Cache::new(limits.recording_bytes, limits.entries),
            #[cfg(not(target_arch = "wasm32"))]
            frames: Cache::new(limits.raster_bytes, limits.entries),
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
        }
    }
    /// Preserve immutable path geometry across source, style, timing and viewport edits.
    pub fn prepare(&mut self, animation: Animation) -> Result<Scene, String> {
        #[cfg(not(target_arch = "wasm32"))]
        install_texture_drawing();
        install_texture_shader();
        self.geometry_hints.retain(|_, hint| hint.alive());
        let live_paths: std::collections::BTreeSet<_> = self
            .geometry_hints
            .values()
            .map(|hint| hint.key.as_str())
            .collect();
        self.geometry_cache
            .rekey(|key| live_paths.contains(key.as_str()).then_some(key));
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
                    state.time = if let Some(root) = state.root {
                        layer_times.get(root)?.canonical(state.time)
                    } else {
                        times.canonical(state.time)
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
            #[cfg(not(target_arch = "wasm32"))]
            self.frames.rekey(|(mut record, png)| {
                record.state = update(record.state)?;
                Some((record, png))
            });
        }
        let animation = Arc::new(animation);
        self.previous = Some((key.clone(), animation.clone()));
        Ok(Scene {
            shader_images: animation.reactive.has_shader_images(),
            animation,
            key,
            times,
            layer_times,
        })
    }
    /// Force every current/future path for full CLI validation. Interactive scene
    /// preparation leaves geometry deferred until a frame actually draws it.
    pub fn validate_geometry(&mut self, scene: &Scene) -> Result<(), String> {
        fn visit(element: &Element, renderer: &mut Renderer) -> Result<(), String> {
            let path = match element.geometry.as_ref() {
                // Percent/automatic containers need their actual parent constraints first.
                Geometry::Box { .. } => [element.layout.width, element.layout.height]
                    .into_iter()
                    .all(|dimension| dimension.is_some_and(|number| number.unit == Unit::Length)),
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
            if let Some(children) = element.geometry.children() {
                for child in children {
                    visit(child, renderer)?;
                }
            }
            Ok(())
        }
        for layer in &scene.animation.layers {
            visit(&layer.element, self)?;
        }
        for element in scene.animation.list_views.elements() {
            visit(element, self)?;
        }
        Ok(())
    }
    pub fn clear_cache(&mut self) {
        self.marker_mesh = None;
        self.recordings.clear();
        self.states.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.frames.clear();
        self.geometry_cache.clear();
        self.geometry_hints.clear();
        self.previous = None;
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
        let (elements, roots) = self.layout_history(scene, &key, options)?;
        let bytes = state_bytes(&elements, ebi_data::Limits::default().max_depth)?;
        let state = Arc::new(FrameState {
            elements,
            roots,
            compute_micros: started.elapsed().as_micros().try_into().unwrap_or(u64::MAX),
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
        self.record_mode(scene, time, options, false)
    }

    /// Sample directly displayed shaders as GPU work for a WebGPU renderer.
    pub fn record_gpu(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Recording>, String> {
        self.record_mode(scene, time, options, true)
    }

    fn record_mode(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        shader_images: bool,
    ) -> Result<Arc<Recording>, String> {
        let started = Instant::now();
        options.validate_pixels()?;
        let key = record_key(scene, time, options, shader_images)?;
        if let Some(recording) = self.recordings.get(&key) {
            self.cache_hits += 1;
            return Ok(recording);
        }
        let state = self.frame_state_at(scene, key.state.clone(), options)?;
        let (work, commands) = self.draw_history(scene, &state, &key, options)?;
        let recording = Arc::new(Recording::new(
            options.width,
            options.height,
            started,
            work,
            commands,
        ));
        let bytes = recording.bytes();
        self.recordings.insert(key, recording.clone(), bytes);
        Ok(recording)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Frame>, String> {
        self.render_kind(
            scene,
            time,
            options,
            if options.encode_png {
                RasterKind::Png
            } else {
                RasterKind::Rgba
            },
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_opaque(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
    ) -> Result<Arc<Frame>, String> {
        self.render_kind(scene, time, options, RasterKind::Opaque)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn render_kind(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        kind: RasterKind,
    ) -> Result<Arc<Frame>, String> {
        let started = Instant::now();
        // Limits are part of the key: a cached raster already passed these exact checks.
        let key = (record_key(scene, time, options, true)?, kind);
        if let Some(frame) = self.frames.get(&key) {
            self.cache_hits += 1;
            return Ok(frame);
        }
        let recording = self.record_gpu(scene, time, options)?;
        let mut frame = match kind {
            RasterKind::Opaque => recording.rasterize_opaque()?,
            _ => recording.rasterize(kind == RasterKind::Png)?,
        };
        frame.render_micros = started.elapsed().as_micros().try_into().unwrap_or(u64::MAX);
        let frame = Arc::new(frame);
        let bytes = frame.rgba.capacity() + frame.png.capacity() + std::mem::size_of::<Frame>();
        self.frames.insert(key, frame.clone(), bytes);
        Ok(frame)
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
fn record_key(
    scene: &Scene,
    time: Fraction,
    options: &Options,
    shader_images: bool,
) -> Result<RecordKey, String> {
    Ok(RecordKey {
        state: state_key(scene, time, options, shader_images)?,
        width: options.width,
        height: options.height,
        max_work: options.max_work,
        max_pixels: options.max_pixels,
    })
}
fn state_bytes(elements: &Vec<Element>, max_depth: usize) -> Result<usize, String> {
    let mut bytes = usize::MAX;
    let mut items = usize::MAX;
    let mut fonts = ebi_core::value_budget::Budget::default();
    for element in elements {
        ebi_core::value_budget::charge_with_budget(
            &Value::Element(Arc::new(element.clone())),
            &mut bytes,
            &mut items,
            max_depth,
            &mut fonts,
        )?;
    }
    Ok(
        usize::MAX - bytes
            + (elements.capacity() - elements.len()) * std::mem::size_of::<Element>(),
    )
}
