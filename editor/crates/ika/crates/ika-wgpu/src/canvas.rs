mod operations;
pub use operations::{Operation, repeat_offsets, replay_operations};

use crate::gpu::{transformed_corners, u32_vec2};
use crate::scene::{
    Brush, Clip, Command, DrawCommand, Geometry, GpuRenderer, Image, LayerEffect, LayerValues,
    Material, Region,
};
pub use crate::scene::{GlyphBlend, ImageSampling, TileSampling};
use ika_2d::{self as draw, Corners, FillRule, Mesh, Path, Rect, StrokeOptions};
use panko::{Affine2, Color, Mat3, Vec2};
use std::{
    borrow::Borrow,
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const PATH_TOLERANCE_PX: f32 = 0.2;
const MAX_PATH_WORK: usize = 1_048_576;
static NEXT_IMAGE: AtomicU64 = AtomicU64::new(1);

/// Immutable RGBA pixels. Clones share the GPU upload identity.
#[derive(Clone, Copy)]
pub enum AudioWaveformStyle {
    Timeline {
        /// `[fade_in_start_u, fade_in_end_u, fade_out_start_u, fade_out_end_u]`.
        fades: [f32; 4],
        fade_curves: [f32; 2],
    },
    Centered {
        secondary: Color,
        split: f32,
    },
}

#[derive(Clone)]
pub struct AudioWaveform {
    pub values: LayerValues,
    pub bin_count: u32,
    pub bin_range: [f32; 2],
    pub color: Color,
    pub style: AudioWaveformStyle,
}

#[derive(Clone)]
pub struct Bitmap {
    revision: u64,
    size: [u32; 2],
    pixels: Arc<[u8]>,
    premultiplied: bool,
}

impl Bitmap {
    pub fn new(size: [u32; 2], pixels: impl Into<Arc<[u8]>>) -> Result<Self, String> {
        Self::rgba(size, pixels.into(), false)
    }

    pub fn from_premultiplied(size: [u32; 2], pixels: Vec<u8>) -> Result<Self, String> {
        Self::rgba(size, pixels.into(), true)
    }

    fn rgba(size: [u32; 2], pixels: Arc<[u8]>, premultiplied: bool) -> Result<Self, String> {
        if size.contains(&0) || crate::gpu::rgba_bytes(size) != Some(pixels.len()) {
            return Err("Ika bitmap dimensions do not match its RGBA pixels".into());
        }
        Ok(Self {
            revision: NEXT_IMAGE.fetch_add(1, Ordering::Relaxed),
            size,
            pixels,
            premultiplied,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Combine hinted glyph contours without tessellating their interiors.
#[derive(Default)]
pub struct CoverageBatch {
    edges: Vec<[f32; 4]>,
}

impl CoverageBatch {
    pub fn push(&mut self, fill: &PreparedFill, offset: Vec2) -> Result<(), String> {
        if self.edges.len() + fill.edges.len() > MAX_PATH_WORK {
            return Err("path rendering exceeds render work budget".into());
        }
        self.edges.extend(
            fill.edges.iter().map(|[ax, ay, bx, by]| {
                [ax + offset.x, ay + offset.y, bx + offset.x, by + offset.y]
            }),
        );
        Ok(())
    }

    pub fn finish(self) -> Option<PreparedFill> {
        (!self.edges.is_empty()).then(|| PreparedFill::from_edges(self.edges, FillRule::NonZero))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SubpixelFill {
    pub(crate) background: [f32; 3],
    pub(crate) axis: Vec2,
}

#[derive(Clone, PartialEq)]
pub struct PreparedFill {
    pub(crate) edges: Arc<Vec<[f32; 4]>>,
    pub(crate) block_y: Option<Arc<[[f32; 2]]>>,
    pub(crate) even_odd: bool,
    pub(crate) subpixel: Option<SubpixelFill>,
    bounds: Rect,
}

impl PreparedFill {
    pub fn new(path: &Path, rule: FillRule, scale: f32) -> Result<Self, String> {
        if !scale.is_finite() || scale <= 0. {
            return Err("Ika fill scale must be finite and positive".into());
        }
        Ok(Self::from_edges(
            draw::fill_edges(path, scale, MAX_PATH_WORK)?,
            rule,
        ))
    }

    pub fn stroke(path: &Path, options: StrokeOptions, scale: f32) -> Result<Self, String> {
        if !scale.is_finite() || scale <= 0. {
            return Err("Ika fill scale must be finite and positive".into());
        }
        Ok(Self::from_edges(
            draw::stroke_edges(path, options, scale, MAX_PATH_WORK)?,
            FillRule::NonZero,
        ))
    }

    // A 16 KiB block typically spans a short run of adjacent glyphs.
    pub(crate) const EDGES_PER_BLOCK: usize = 16 * 1024 / size_of::<[f32; 4]>();

    fn from_edges(mut edges: Vec<[f32; 4]>, rule: FillRule) -> Self {
        let edge_bounds =
            |edges: &[[f32; 4]]| {
                Rect::from_points(edges.iter().flat_map(|&[ax, ay, bx, by]| {
                    [draw::Point::new(ax, ay), draw::Point::new(bx, by)]
                }))
            };
        let (bounds, block_y) = if edges.len() <= Self::EDGES_PER_BLOCK {
            (edge_bounds(&edges), None)
        } else {
            edges.shrink_to_fit();
            let blocks = edges.chunks(Self::EDGES_PER_BLOCK);
            let mut block_y = Vec::with_capacity(blocks.len());
            let bounds = Rect::from_points(blocks.flat_map(|block| {
                let bounds = edge_bounds(block);
                block_y.push([bounds.min.y, bounds.max.y]);
                [bounds.min, bounds.max]
            }));
            (bounds, Some(block_y.into()))
        };
        Self {
            bounds,
            block_y,
            edges: Arc::new(edges),
            even_odd: rule == FillRule::EvenOdd,
            subpixel: None,
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn edges(&self) -> &[[f32; 4]] {
        &self.edges
    }

    pub fn work(&self) -> usize {
        self.edges.len()
    }

    pub fn retained_bytes(&self) -> usize {
        self.edges.capacity() * size_of::<[f32; 4]>()
            + self.block_y.as_deref().map_or(0, size_of_val)
    }
}

/// Device-resolution glyph coverage, tinted at draw time.
#[derive(Clone)]
pub struct GlyphMask {
    revision: u64,
    size: [u32; 2],
    pixels: Arc<[u8]>,
}

impl GlyphMask {
    pub fn new(size: [u32; 2], pixels: Vec<u8>) -> Result<Self, String> {
        if size.contains(&0)
            || (size[0] as usize).checked_mul(size[1] as usize) != Some(pixels.len())
        {
            return Err("glyph coverage does not match its dimensions".into());
        }
        Ok(Self {
            revision: NEXT_IMAGE.fetch_add(1, Ordering::Relaxed),
            size,
            pixels: pixels.into(),
        })
    }
}

/// A repeating single-channel coverage map for a tinted path.
#[derive(Clone, PartialEq)]
pub struct AlphaPattern {
    pub revision: u64,
    pub size: [u32; 2],
    pub pixels: Arc<[u8]>,
    pub uv: Affine2,
}

/// Immutable, independently recorded vector content rasterized on the destination device.
#[derive(Clone)]
pub struct VectorTile {
    list: Arc<DisplayList>,
    identity: u64,
    replaces: Option<u64>,
}

impl PartialEq for VectorTile {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
    }
}

impl VectorTile {
    pub fn is_valid(&self) -> bool {
        self.list.error.is_none()
    }

    pub fn retained_bytes(&self) -> usize {
        self.list.bytes
    }
}

// Check native resources for thread safety at record time, keeping their
// internal types out of callers' auto-trait checks.
#[cfg(not(target_arch = "wasm32"))]
type RecordedResource<T> = dyn Borrow<T> + Send + Sync;
#[cfg(target_arch = "wasm32")]
type RecordedResource<T> = dyn Borrow<T>;

/// Immutable draw commands that can be inserted into another Ika scene.
pub struct DisplayList {
    size: [u32; 2],
    items: Box<RecordedResource<[Item]>>,
    error: Option<String>,
    bounds: Option<Region>,
    reads_backdrop: bool,
    bytes: usize,
    work: usize,
}

impl DisplayList {
    pub(crate) fn items(&self) -> &[Item] {
        self.items.as_ref().borrow()
    }

    pub fn bounds(&self) -> Option<Region> {
        self.bounds
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn reads_backdrop(&self) -> bool {
        self.reads_backdrop
    }

    pub fn depth_at(&self, point: Vec2) -> Option<f32> {
        pick_items(self.items(), point, false)
    }
}

pub(crate) enum Item {
    Draw(Geometry, DrawKind),
    Layer(Box<RecordedResource<[Item]>>, f32, Region, LayerEffect),
}

#[derive(Clone)]
pub(crate) enum DrawKind {
    Solid,
    Image(Bitmap, ImageSampling, Option<Arc<[[f32; 2]]>>),
    #[cfg(target_arch = "wasm32")]
    ExternalVideo(wgpu::ExternalTexture, ImageSampling),
    #[cfg(target_arch = "wasm32")]
    WebVideo(Box<wgpu::ExternalImageSource>, u32, ImageSampling),
    Texture(
        Arc<RecordedResource<wgpu::TextureView>>,
        ImageSampling,
        bool,
    ),
    AlphaPattern(AlphaPattern),
    GlyphMask(GlyphMask, GlyphBlend),
    Tile(VectorTile, Option<Affine2>, TileSampling),
    Material(Material<'static>, Option<LayerValues>),
}

impl Item {
    // An immutable tile identity can still refer to a live texture or video.
    fn cacheable(&self, remaining: &mut usize) -> bool {
        match self {
            Self::Draw(
                _,
                DrawKind::Solid
                | DrawKind::Image(..)
                | DrawKind::AlphaPattern(..)
                | DrawKind::GlyphMask(..)
                | DrawKind::Material(..),
            ) => true,
            Self::Draw(_, DrawKind::Tile(tile, _, sampling)) => {
                if sampling.is_retained() {
                    let [w, h] = tile.list.size;
                    let pixels = (w as usize).saturating_mul(h as usize);
                    if pixels > *remaining {
                        return false;
                    }
                    *remaining -= pixels;
                }
                tile.list
                    .items()
                    .iter()
                    .all(|item| item.cacheable(remaining))
            }
            Self::Layer(children, _, _, effect) => {
                !effect.is_filter()
                    && children
                        .as_ref()
                        .borrow()
                        .iter()
                        .all(|item| item.cacheable(remaining))
            }
            _ => false,
        }
    }

    fn same_draw(&self, other: &Self) -> bool {
        if let (
            Self::Layer(a_items, a_opacity, a_region, LayerEffect::Normal),
            Self::Layer(b_items, b_opacity, b_region, LayerEffect::Normal),
        ) = (self, other)
        {
            let a_slice: &[Item] = a_items.as_ref().borrow();
            let b_slice: &[Item] = b_items.as_ref().borrow();
            return a_opacity == b_opacity
                && a_region == b_region
                && a_slice.len() == b_slice.len()
                && a_slice.iter().zip(b_slice).all(|(x, y)| x.same_draw(y));
        }
        let (Self::Draw(a, lhs), Self::Draw(b, rhs)) = (self, other) else {
            return false;
        };
        let same_content = match (lhs, rhs) {
            (DrawKind::Solid, DrawKind::Solid) => true,
            (DrawKind::AlphaPattern(x), DrawKind::AlphaPattern(y)) => x == y,
            (DrawKind::Image(x, u, a), DrawKind::Image(y, v, b)) => {
                a == b && x.revision == y.revision && u == v
            }
            (DrawKind::GlyphMask(x, u), DrawKind::GlyphMask(y, v)) => {
                x.revision == y.revision && u == v
            }
            (DrawKind::Tile(x, u, r), DrawKind::Tile(y, v, s)) => x == y && u == v && r == s,
            (DrawKind::Material(x, u), DrawKind::Material(y, v)) => {
                x.inputs == y.inputs
                    && x.backdrop == y.backdrop
                    && (std::ptr::eq(x.wgsl, y.wgsl) || x.wgsl == y.wgsl)
                    && u == v
            }
            _ => false,
        };
        same_content
            && a.transform == b.transform
            && a.bounds == b.bounds
            && a.opacity == b.opacity
            && a.brush == b.brush
            && a.clips == b.clips
            && a.normal == b.normal
            && a.depth == b.depth
            && a.outline == b.outline
            && (Arc::ptr_eq(&a.mesh, &b.mesh)
                || (a.mesh.indices == b.mesh.indices && a.mesh.vertices == b.mesh.vertices))
    }

    // Retain the display list, not the backdrop it sampled on a previous frame.
    // Map device-space clips and filter regions along with the recorded geometry.
    fn placed(&self, size: [u32; 2], state: &DrawingState, inverse: Affine2) -> Option<Self> {
        match self {
            Self::Draw(geometry, kind) => {
                let mut geometry = geometry.clone();
                geometry.transform = state.transform * geometry.transform;
                if geometry.clips.is_empty() {
                    geometry.clips = Arc::clone(&state.clips);
                } else {
                    let mut clips = Vec::with_capacity(geometry.clips.len() + state.clips.len());
                    clips.extend(geometry.clips.iter().cloned().map(|mut clip| {
                        clip.inverse *= inverse;
                        clip
                    }));
                    clips.extend_from_slice(&state.clips);
                    geometry.clips = Arc::new(clips);
                }
                let mut kind = kind.clone();
                // A retained capsule may cross a pixel boundary during replay.
                // Its original grid only covers the original device transform.
                if let DrawKind::Material(material, _) = &mut kind
                    && material.inputs[1][2] < 0.
                    && material.inputs[1][3] == 2.
                    && material.wgsl == crate::scene::materials::SHADOW
                {
                    geometry.mesh = capsule_mesh(geometry.transform, geometry.bounds, material)?;
                }
                Some(Self::Draw(geometry, kind))
            }
            Self::Layer(items, opacity, region, effect) => {
                let bounds = device_bounds(region_rect(*region), state.transform);
                let region = region_for_size(size, bounds)?;
                let mut state = state.clone();
                let mut effect = effect.clone();
                match &mut effect {
                    // The masked content already carries the parent clip coverage.
                    LayerEffect::Mask { .. } => state.clips = empty_clips(),
                    LayerEffect::Lighting { to_local, .. }
                    | LayerEffect::Turbulence { to_local, .. } => *to_local *= inverse,
                    _ => {}
                }
                let items: &[Item] = items.as_ref().borrow();
                let children: Vec<_> = items
                    .iter()
                    .filter_map(|item| item.placed(size, &state, inverse))
                    .collect();
                Some(Self::Layer(Box::new(children), *opacity, region, effect))
            }
        }
    }

    fn bounds(&self) -> Rect {
        match self {
            Self::Layer(_, _, region, _) => region_rect(*region),
            // Clamped image UVs may be a subset of the actual quad.
            Self::Draw(g, DrawKind::Texture(..)) => {
                device_bounds(mesh_bounds(&g.mesh), g.transform).inflate(1., 1.)
            }
            Self::Draw(g, _) => device_bounds(g.bounds, g.transform).inflate(1., 1.),
        }
    }

    fn depth_at(&self, point: Vec2, luminance: bool) -> Option<f32> {
        match self {
            Self::Layer(items, opacity, region, _) => {
                if *opacity <= 0. || !region_rect(*region).contains(point.to_array().into()) {
                    return None;
                }
                pick_items(items.as_ref().borrow(), point, luminance)
            }
            Self::Draw(geometry, kind) => {
                let local = geometry.visible_local(point)?;
                let on_shape = geometry.mesh_contains(point, local, 0.)
                    && match kind {
                        DrawKind::Image(bitmap, ..) => geometry
                            .bitmap_pixel(local, bitmap.size, &bitmap.pixels)
                            .is_some_and(|[r, g, b, a]| {
                                a != 0 && (!luminance || r != 0 || g != 0 || b != 0)
                            }),
                        DrawKind::GlyphMask(mask, _) => {
                            geometry.bitmap_index(local, mask.size).is_some_and(|i| {
                                mask.pixels[i] != 0
                                    && (!luminance || geometry.brush.luminance(local) > 0.)
                            })
                        }
                        _ => !luminance || geometry.brush.luminance(local) > 0.,
                    };
                let [x, y, offset] = geometry.depth.unwrap_or_default();
                on_shape.then_some(x * local.x + y * local.y + offset)
            }
        }
    }

    fn bytes(&self) -> usize {
        std::mem::size_of::<Self>().saturating_add(match self {
            Self::Layer(children, ..) => retained_bytes(children.as_ref().borrow()),
            Self::Draw(g, kind) => g.retained_bytes().saturating_add(match kind {
                DrawKind::Image(bitmap, ..) => bitmap.pixels.len(),
                DrawKind::AlphaPattern(pattern) => pattern.pixels.len(),
                DrawKind::GlyphMask(mask, _) => mask.pixels.len(),
                DrawKind::Tile(tile, ..) => tile.list.bytes,
                _ => 0,
            }),
        })
    }
}

fn retained_bytes(items: &[Item]) -> usize {
    items.iter().map(Item::bytes).fold(0, usize::saturating_add)
}

fn pick_items(items: &[Item], point: Vec2, luminance: bool) -> Option<f32> {
    let mut depth: Option<f32> = None;
    for item in items {
        if let Item::Layer(_, _, _, LayerEffect::Mask { luminance, invert }) = item {
            if item.depth_at(point, *luminance).is_none() != *invert {
                depth = None;
            }
        } else if let Some(candidate) = item.depth_at(point, luminance) {
            depth = Some(depth.map_or(candidate, |d| d.min(candidate)));
        }
    }
    depth
}

fn region_rect(region: Region) -> Rect {
    let min = u32_vec2(region.origin);
    let max = min + u32_vec2(region.size);
    draw::rect([min.x, min.y, max.x, max.y])
}

fn device_bounds(bounds: Rect, transform: Affine2) -> Rect {
    Rect::from_points(
        transformed_corners(bounds, transform).map(|p| draw::Point::from(p.to_array())),
    )
}

impl DrawCommand for Item {
    fn draw_command(&self) -> Command<'_, Self> {
        match self {
            Self::Layer(commands, opacity, region, effect) => Command::Layer {
                depth: false,
                commands: commands.as_ref().borrow(),
                opacity: *opacity,
                region: *region,
                effect: effect.clone(),
            },
            Self::Draw(geometry, DrawKind::Tile(tile, uv, sampling)) => Command::Tile {
                geometry,
                commands: tile.list.items(),
                size: tile.list.size,
                identity: tile.identity,
                replaces: tile.replaces,
                uv: *uv,
                sampling: *sampling,
            },
            Self::Draw(geometry, DrawKind::Material(material, values)) => Command::Material {
                geometry,
                material: *material,
                values: values.as_ref(),
            },
            Self::Draw(geometry, kind) => Command::Draw {
                geometry,
                projection: None,
                image: match kind {
                    DrawKind::Solid => None,
                    DrawKind::Image(bitmap, sampling, uvs) => Some(Image::Bitmap {
                        uvs: uvs.as_deref(),
                        revision: bitmap.revision,
                        size: bitmap.size,
                        pixels: &bitmap.pixels,
                        sampling: *sampling,
                        premultiplied: bitmap.premultiplied,
                    }),
                    #[cfg(target_arch = "wasm32")]
                    DrawKind::ExternalVideo(frame, sampling) => {
                        Some(Image::ExternalVideo(frame, *sampling))
                    }
                    #[cfg(target_arch = "wasm32")]
                    DrawKind::WebVideo(frame, id, sampling) => Some(Image::WebVideo {
                        frame,
                        id: *id,
                        sampling: *sampling,
                    }),
                    DrawKind::Texture(view, sampling, premultiplied) => Some(Image::Texture {
                        view: view.as_ref().borrow(),
                        sampling: *sampling,
                        premultiplied: *premultiplied,
                    }),
                    DrawKind::GlyphMask(mask, blend) => Some(Image::GlyphMask {
                        blend: *blend,
                        revision: mask.revision,
                        size: mask.size,
                        pixels: &mask.pixels,
                    }),
                    DrawKind::AlphaPattern(pattern) => Some(Image::AlphaPattern {
                        revision: pattern.revision,
                        size: pattern.size,
                        pixels: &pattern.pixels,
                        uv: pattern.uv,
                    }),
                    DrawKind::Tile(..) | DrawKind::Material(..) => unreachable!(),
                },
            },
        }
    }
}

fn empty_clips() -> Arc<Vec<Clip>> {
    static EMPTY: std::sync::OnceLock<Arc<Vec<Clip>>> = std::sync::OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::new(Vec::new())))
}

#[derive(Clone)]
struct DrawingState {
    transform: Affine2,
    clips: Arc<Vec<Clip>>,
    depth: Option<[f32; 3]>,
    normal: Option<[f32; 3]>,
}

impl Default for DrawingState {
    fn default() -> Self {
        Self {
            transform: Affine2::IDENTITY,
            clips: empty_clips(),
            depth: None,
            normal: None,
        }
    }
}

impl DrawingState {
    fn geometry(
        &self,
        mesh: Arc<Mesh>,
        bounds: Rect,
        brush: Brush,
        clips: Option<Arc<Vec<Clip>>>,
    ) -> Geometry {
        Geometry {
            mesh,
            outline: None,
            bounds,
            transform: self.transform,
            clips: clips.unwrap_or_else(|| Arc::clone(&self.clips)),
            depth: self.depth,
            normal: self.normal,
            brush,
            opacity: 1.0,
        }
    }
}

struct Scope {
    state: DrawingState,
    layer: Option<LayerScope>,
}

struct LayerScope {
    mask: Option<Box<Item>>,
    start: usize,
    opacity: f32,
    effect: LayerEffect,
    region: Option<Region>,
}

#[derive(Default)]
struct Recording {
    state: DrawingState,
    scopes: Vec<Scope>,
    items: Vec<Item>,
    error: Option<String>,
    work: Option<usize>,
    mask_pixels: usize,
}

impl Recording {
    fn charge(&mut self, amount: usize) -> bool {
        if let Some(remaining) = &mut self.work {
            let Some(left) = remaining.checked_sub(amount) else {
                self.error
                    .get_or_insert_with(|| "Ika drawing exceeds render work budget".into());
                return false;
            };
            *remaining = left;
        }
        true
    }
}

/// Records native drawing in device-independent coordinates for Ika's WebGPU scene pass.
pub struct Canvas {
    size: [u32; 2],
    recording: RefCell<Recording>,
    work_limit: Option<usize>,
}

impl Canvas {
    pub fn new(size: [u32; 2]) -> Self {
        Self {
            size,
            recording: RefCell::default(),
            work_limit: None,
        }
    }

    /// Start a new recording without reallocating the item and scope lists.
    pub fn reset(&mut self, size: [u32; 2]) {
        self.size = size;
        let recording = self.recording.get_mut();
        recording.items.clear();
        recording.scopes.clear();
        recording.state = DrawingState::default();
        recording.error = None;
        recording.work = self.work_limit;
        recording.mask_pixels = 0;
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Record in an existing scene's coordinate space, sharing its clip stack and work budget.
    pub fn for_scene(
        size: [u32; 2],
        transform: Affine2,
        clips: Arc<Vec<Clip>>,
        work: usize,
    ) -> Self {
        let mut canvas = Self::new(size);
        canvas.work_limit = Some(work);
        {
            let mut recording = canvas.recording.borrow_mut();
            recording.state = DrawingState {
                transform,
                clips,
                ..Default::default()
            };
            recording.work = Some(work);
        }
        canvas
    }

    pub fn remaining_work(&self) -> Option<usize> {
        self.recording.borrow().work
    }

    pub fn set_depth_plane(&self, depth: Option<[f32; 3]>, normal: Option<[f32; 3]>) {
        let mut recording = self.recording.borrow_mut();
        recording.state.depth = depth;
        recording.state.normal = normal;
    }

    pub fn save(&self) {
        self.push_scope(None);
    }

    pub fn save_layer(&self, opacity: f32) {
        self.save_layer_with(opacity, LayerEffect::Normal);
    }

    pub fn save_layer_with(&self, opacity: f32, effect: LayerEffect) {
        self.push_scope(Some((opacity, effect, None)));
    }

    fn push_scope(&self, layer: Option<(f32, LayerEffect, Option<Region>)>) {
        let mut recording = self.recording.borrow_mut();
        let scope = Scope {
            state: recording.state.clone(),
            layer: layer.map(|(opacity, effect, region)| LayerScope {
                mask: None,
                start: recording.items.len(),
                opacity: opacity.clamp(0., 1.),
                effect,
                region,
            }),
        };
        recording.scopes.push(scope);
    }

    pub fn restore(&self) {
        let mut recording = self.recording.borrow_mut();
        let scope = recording.scopes.pop().expect("matching Ika canvas save");
        recording.state = scope.state;
        if let Some(LayerScope {
            mask,
            start,
            opacity,
            effect,
            region,
        }) = scope.layer
        {
            // The first frame of a fade still lays out its children, but a
            // transparent source-over group has no effect on the destination.
            if opacity == 0. && effect.is_normal() && mask.is_none() {
                recording.items.truncate(start);
                return;
            }
            if let Some(mask) = mask {
                recording.items.push(*mask);
            }
            let children = recording.items.split_off(start);
            let region = region.or_else(|| layer_region(self.size, &children, &effect));
            if let Some(region) = region.filter(|region| !region.size.contains(&0)) {
                let area = (region.size[0] as usize).saturating_mul(region.size[1] as usize);
                if !recording.charge(area) {
                    return;
                }
                recording
                    .items
                    .push(Item::Layer(Box::new(children), opacity, region, effect));
            }
        }
    }

    /// Isolate a filter with an explicit source region in local coordinates.
    pub fn save_layer_in(&self, bounds: Rect, effect: LayerEffect) {
        let bounds = device_bounds(bounds, self.local_to_device());
        let region = region_for_size(self.size, bounds).unwrap_or(Region {
            origin: [0; 2],
            size: [0; 2],
        });
        self.push_scope(Some((1., effect, Some(region))));
    }

    /// Composite a drawing where the mask has alpha coverage.
    pub fn mask<T>(&self, draw_content: impl FnOnce() -> T, draw_mask: impl FnOnce()) -> T {
        self.mask_with(false, draw_content, draw_mask)
    }

    /// Composite a drawing through the mask's alpha or luminance.
    pub fn mask_with<T>(
        &self,
        luminance: bool,
        draw_content: impl FnOnce() -> T,
        draw_mask: impl FnOnce(),
    ) -> T {
        self.save_layer(1.);
        self.save();
        let content = draw_content();
        self.restore();
        self.mask_layer(luminance, false, draw_mask);
        self.restore();
        content
    }

    /// Mask the contents of the current isolated layer, bounded to its coverage.
    pub fn mask_layer(&self, luminance: bool, invert: bool, draw_mask: impl FnOnce()) {
        let start = self
            .recording
            .borrow()
            .scopes
            .last()
            .and_then(|s| s.layer.as_ref())
            .expect("mask requires an isolated layer")
            .start;
        let region = layer_region(
            self.size,
            &self.recording.borrow().items[start..],
            &LayerEffect::Normal,
        );
        if let Some(region) = region {
            self.push_scope(Some((
                1.,
                LayerEffect::Mask { luminance, invert },
                Some(region),
            )));
            // Content already carries inherited clip coverage.
            self.recording.borrow_mut().state.clips = empty_clips();
            draw_mask();
            self.restore();
        }
    }

    fn record_reference<T>(&self, effect: LayerEffect, draw: impl FnOnce() -> T) -> T {
        self.push_scope(Some((1., effect, Some(Region::full(self.size)))));
        self.recording.borrow_mut().state.clips = empty_clips();
        let result = draw();
        self.restore();
        result
    }

    /// Record the mask first for clients that build a filter stack from
    /// the outside in. Apply it after the content when the layer restores.
    pub fn save_masked_layer<T>(
        &self,
        luminance: bool,
        invert: bool,
        draw: impl FnOnce() -> T,
    ) -> T {
        self.save_layer(1.);
        let result = self.record_reference(LayerEffect::Mask { luminance, invert }, draw);
        let mut recording = self.recording.borrow_mut();
        let start = recording
            .scopes
            .last()
            .unwrap()
            .layer
            .as_ref()
            .unwrap()
            .start;
        if recording.items.len() > start {
            let mask = recording.items.pop().unwrap();
            recording
                .scopes
                .last_mut()
                .unwrap()
                .layer
                .as_mut()
                .unwrap()
                .mask = Some(Box::new(mask));
        }
        result
    }

    /// Record full-size reference layers ahead of the main drawing. The scene
    /// binds them to the filter's reference-consuming passes in order.
    pub fn save_sampled_layer<T>(
        &self,
        filter: ika_compositing::compute::Filter,
        inputs: impl Iterator<Item = T>,
        mut draw: impl FnMut(T) -> Result<(), String>,
    ) -> Result<(), String> {
        let expected = filter.reference_count();
        self.save_layer_with(1., LayerEffect::Compute(filter.into()));
        let mut count = 0;
        for input in inputs {
            self.record_reference(LayerEffect::Normal, || draw(input))?;
            count += 1;
        }
        if count != expected {
            return Err("Incorrect number of compute reference layers".into());
        }
        Ok(())
    }

    /// Current local-to-device axis lengths for filters specified in local units.
    pub fn pixel_scale(&self) -> Vec2 {
        let matrix = self.recording.borrow().state.transform.matrix2;
        Vec2::new(matrix.x_axis.length(), matrix.y_axis.length())
    }

    /// Resolve a channel-wise minimum or maximum along two device-space axes.
    pub fn morphology(&self, axes: [Vec2; 2], erode: bool, draw: impl FnOnce()) {
        const SINGLE_PASS: u32 = 64;
        let limit = self.size[0].max(self.size[1]) as f32;
        let mut passes = 0;
        for axis in axes {
            let length = axis.length().floor().min(limit) as u32;
            if length == 0 {
                continue;
            }
            let direction = axis.normalize_or_zero();
            let radius = length.min(SINGLE_PASS);
            self.save_layer_with(
                1.,
                LayerEffect::Morphology {
                    step: direction,
                    radius,
                    erode,
                },
            );
            passes += 1;
            let mut covered = radius;
            while covered < length {
                // Translated windows overlap or touch, preserving the whole interval.
                let distance = (length - covered).min(covered * 2 + 1);
                self.save_layer_with(
                    1.,
                    LayerEffect::Morphology {
                        step: direction * distance as f32,
                        radius: 1,
                        erode,
                    },
                );
                passes += 1;
                covered += distance;
            }
        }
        draw();
        for _ in 0..passes {
            self.restore();
        }
    }

    pub fn blur(&self, sigma: f32, draw: impl FnOnce()) {
        if sigma <= 0. {
            draw();
            return;
        }
        let scale = self.pixel_scale();
        for (axis_scale, horizontal) in [(scale.y, false), (scale.x, true)] {
            self.save_layer_with(
                1.,
                LayerEffect::Blur {
                    sigma: sigma * axis_scale,
                    horizontal,
                },
            );
        }
        draw();
        self.restore();
        self.restore();
    }

    pub fn local_to_device(&self) -> Affine2 {
        self.recording.borrow().state.transform
    }

    pub fn transform(&self, transform: Affine2) {
        self.recording.borrow_mut().state.transform *= transform;
    }

    pub fn concat(&self, matrix: Mat3) {
        let [a, b, x, c, d, y, tx, ty, w] = matrix.to_cols_array();
        if [x, y, w] != [0., 0., 1.] {
            self.recording
                .borrow_mut()
                .error
                .get_or_insert_with(|| "Ika canvas transform must be affine".into());
            return;
        }
        self.transform(Affine2::from_cols_array(&[a, b, c, d, tx, ty]));
    }

    pub fn translate(&self, shift: Vec2) {
        self.transform(Affine2::from_translation(shift));
    }

    pub fn clip_rect(&self, bounds: Rect, corners: Corners) {
        let mut recording = self.recording.borrow_mut();
        push_clip(&mut recording.state, bounds, corners, false);
    }

    pub fn fill(&self, path: &Path, color: Color, rule: FillRule) {
        if !color.is_transparent() {
            self.fill_brush(path, Brush::solid(color), rule, None);
        }
    }

    pub fn fill_prepared(&self, fill: &PreparedFill, color: Color) {
        self.paint_outline(fill.clone(), Brush::solid(color));
    }

    fn paint_outline(&self, fill: PreparedFill, brush: Brush) {
        let mut recording = self.recording.borrow_mut();
        if fill.edges.is_empty() || !recording.charge(fill.work()) {
            return;
        }
        let mut geometry = recording
            .state
            .geometry(Arc::default(), fill.bounds, brush, None);
        geometry.outline = Some(Box::new(fill));
        recording.items.push(Item::Draw(geometry, DrawKind::Solid));
    }

    /// Composite separate RGB coverage over a solid backdrop. The axis points toward
    /// the red subpixel in device space. Use ordinary coverage for translucent text.
    pub fn fill_subpixel(
        &self,
        fill: &PreparedFill,
        foreground: Color,
        background: Color,
        axis: Vec2,
    ) {
        let scale = self.pixel_scale();
        if foreground.a != 1.0
            || background.a != 1.0
            || scale.min_element() <= 0.0
            || axis == Vec2::ZERO
        {
            self.fill_prepared(fill, foreground);
            return;
        }
        let mut subpixel = fill.clone();
        subpixel.subpixel = Some(SubpixelFill {
            background: background.to_rgb_array(),
            axis,
        });
        self.paint_outline(subpixel, Brush::solid(foreground));
    }

    pub fn fill_brush(
        &self,
        path: &Path,
        brush: Brush,
        rule: FillRule,
        pattern: Option<AlphaPattern>,
    ) {
        if let Some(pattern) = pattern {
            self.draw(path, rule, None, brush, |geometry| {
                Item::Draw(geometry, DrawKind::AlphaPattern(pattern))
            });
            return;
        }
        let scale = self.pixel_scale().max_element();
        if scale > 0. {
            match PreparedFill::new(path, rule, scale) {
                Ok(fill) => self.paint_outline(fill, brush),
                Err(error) => {
                    self.recording.borrow_mut().error.get_or_insert(error);
                }
            }
        }
    }

    /// Reuse the complete background behind a modal only when its draw
    /// commands match. The clear belongs inside the tile for glass refraction.
    pub fn retain_background(
        &self,
        cache: &mut Option<VectorTile>,
        clear: Color,
        format: wgpu::TextureFormat,
    ) {
        let mut scene = self.recording.borrow_mut();
        let [w, h] = self.size;
        let area = (w as usize).saturating_mul(h as usize);
        // Leave the other half of the retained frame budget for the modal.
        let bytes = crate::memory::gpu_cache_budget().retained_layers_bytes;
        let limit = TileSampling::FRAME_PIXEL_LIMIT
            .min(bytes / format.block_copy_size(None).unwrap_or(4) as usize);
        if area == 0
            || area > limit
            || !(clear.a == 0. || clear.a == 1.)
            || self.work_limit.is_some()
            || scene.scopes.iter().any(|s| s.layer.is_some())
            || scene.error.is_some()
        {
            *cache = None;
            return;
        }
        let rect = draw::rect([0., 0., w as f32, h as f32]);
        let mut parent = Self::new(self.size);
        parent.rect(rect, Corners::Round(0.), clear);
        let items = &mut parent.recording.get_mut().items;
        let hit = cache.as_ref().is_some_and(|tile| {
            let previous = tile.list.items();
            tile.list.size == self.size
                && items.len() + scene.items.len() == previous.len()
                && items
                    .iter()
                    .chain(&scene.items)
                    .zip(previous)
                    .all(|(a, b)| a.same_draw(b))
        });
        if !hit {
            // Check nested resources once per new tile before allowing reuse by identity.
            let mut remaining = limit - area;
            if !scene.items.iter().all(|item| {
                matches!(
                    item,
                    Item::Draw(..) | Item::Layer(_, _, _, LayerEffect::Normal)
                ) && item.cacheable(&mut remaining)
            }) {
                *cache = None;
                return;
            }
            items.append(&mut scene.items);
            *cache = Some(parent.into_tile_replacing(cache.as_ref()));
        }
        let tile = cache.as_ref().unwrap();
        let mut layer = Self::new(self.size);
        layer.image_quad(rect, 1., |g| {
            Item::Draw(
                g,
                DrawKind::Tile(tile.clone(), None, TileSampling::Retained),
            )
        });
        scene.items.clear();
        scene.items.append(&mut layer.recording.get_mut().items);
    }

    /// Finish an independent recording. Tile pixels are produced on the destination device.
    pub fn into_tile(self) -> VectorTile {
        self.into_tile_replacing(None)
    }

    /// Re-record a retained layer. The new list has its own identity, so a
    /// snapshot of the old one can still be replayed, including in this frame.
    pub fn into_tile_replacing(self, previous: Option<&VectorTile>) -> VectorTile {
        let replaces = previous
            .filter(|old| old.list.size == self.size)
            .map(|old| old.identity);
        VectorTile {
            list: Arc::new(self.finish().0),
            identity: NEXT_IMAGE.fetch_add(1, Ordering::Relaxed),
            replaces,
        }
    }

    pub fn into_display_list(self) -> Result<(DisplayList, usize), String> {
        let (list, work) = self.finish();
        if let Some(error) = list.error {
            return Err(error);
        }
        Ok((list, work.unwrap_or_default()))
    }

    fn finish(mut self) -> (DisplayList, Option<usize>) {
        let recording = self.recording.get_mut();
        if !recording.scopes.is_empty() {
            recording
                .error
                .get_or_insert_with(|| "Ika recording has an open drawing scope".into());
        }
        let Recording {
            items, error, work, ..
        } = self.recording.into_inner();
        let size = self.size;
        let backdrop = reads_backdrop(&items);
        let bounds = content_bounds(size, &items, backdrop);
        let bytes = retained_bytes(&items);
        (
            DisplayList {
                size,
                items: Box::new(items),
                error,
                bounds,
                reads_backdrop: backdrop,
                bytes,
                work: self
                    .work_limit
                    .zip(work)
                    .map_or(0, |(limit, left)| limit - left),
            },
            work,
        )
    }

    /// Fill a path with a vector tile. `uv` maps local points to normalized tile coordinates.
    pub fn fill_tile(
        &self,
        path: &Path,
        rule: FillRule,
        tile: &VectorTile,
        uv: Affine2,
        opacity: f32,
    ) {
        if !self.record_tile(tile) {
            return;
        }
        // Let the outline determine coverage at the pattern boundary.
        let bounds = draw::bounds(path);
        let pixel = self.pixel_scale().recip();
        self.mask_with(
            false,
            || {
                self.image_quad(bounds.inflate(pixel.x, pixel.y), opacity, |geometry| {
                    Item::Draw(
                        geometry,
                        DrawKind::Tile(tile.clone(), Some(uv), TileSampling::Repeat),
                    )
                });
            },
            || self.fill(path, Color::WHITE, rule),
        );
    }

    /// Composite vector artwork recorded at the sampling scale into device-sized bounds.
    pub fn image_tile(
        &self,
        bounds: Rect,
        tile: &VectorTile,
        sampling: TileSampling,
        opacity: f32,
    ) {
        if !self.record_tile(tile) || bounds.is_empty() {
            return;
        }
        if sampling == TileSampling::Retained && opacity == 1. && tile.list.reads_backdrop() {
            // An isolated texture would make glass refract transparent black.
            // Replay on the parent so samples can also reach beyond the tile.
            let mut recording = self.recording.borrow_mut();
            let mut state = recording.state.clone();
            if tile.list.size.contains(&0)
                || !state.transform.is_finite()
                || state.transform.matrix2.determinant() == 0.
            {
                return;
            }
            push_clip(&mut state, bounds, Corners::Round(0.), false);
            let scale = Vec2::new(bounds.width(), bounds.height()) / u32_vec2(tile.list.size);
            state.transform *= Affine2::from_scale_angle_translation(
                scale,
                0.,
                Vec2::from_array(bounds.min.to_array()),
            );
            let inverse = state.transform.inverse();
            recording.items.extend(
                tile.list
                    .items()
                    .iter()
                    .filter_map(|item| item.placed(self.size, &state, inverse)),
            );
        } else {
            self.image_quad(bounds, opacity, |geometry| {
                Item::Draw(geometry, DrawKind::Tile(tile.clone(), None, sampling))
            });
        }
    }

    /// Composite the alpha of a retained, pixel-aligned recording with a live brush.
    pub fn mask_tile(&self, bounds: Rect, tile: &VectorTile, brush: Brush) {
        if self.record_tile(tile) {
            self.draw_box(bounds, Corners::Round(0.), brush, |geometry| {
                Item::Draw(
                    geometry,
                    DrawKind::Tile(tile.clone(), None, TileSampling::RetainedMask),
                )
            });
        }
    }

    /// Draw a cached coverage tile with a color supplied at composition time.
    pub fn tint_tile(
        &self,
        bounds: Rect,
        tile: &VectorTile,
        color: Color,
        sampling: TileSampling,
    ) -> bool {
        let area = tile.list.size[0] as usize * tile.list.size[1] as usize;
        {
            let mut recording = self.recording.borrow_mut();
            // Keep room for vector artwork in the same frame, including cold icons.
            let pixels = recording.mask_pixels + area;
            if pixels > TileSampling::FRAME_PIXEL_LIMIT / 2 {
                return false;
            }
            recording.mask_pixels = pixels;
        }
        if !color.is_transparent() && self.record_tile(tile) {
            self.draw_box(
                bounds,
                Corners::Round(0.0),
                Brush::solid(color),
                |geometry| Item::Draw(geometry, DrawKind::Tile(tile.clone(), None, sampling)),
            );
        }
        true
    }

    fn record_tile(&self, tile: &VectorTile) -> bool {
        if let Some(error) = &tile.list.error {
            self.recording
                .borrow_mut()
                .error
                .get_or_insert_with(|| error.clone());
            return false;
        }
        !tile.list.items().is_empty() && self.recording.borrow_mut().charge(tile.list.work)
    }

    /// Fill the device clip outside a local path's ordinary fill coverage.
    pub fn fill_inverse(
        &self,
        path: &Path,
        brush: Brush,
        rule: FillRule,
        pattern: Option<AlphaPattern>,
    ) {
        let transform = self.recording.borrow().state.transform;
        if transform.matrix2.determinant() == 0. {
            return;
        }
        let inverse = transform.inverse();
        if !inverse.is_finite() {
            return;
        }
        let [width, height] = self.size.map(|value| value as f32);
        let mesh = quad_mesh(
            [
                Vec2::ZERO,
                Vec2::new(width, 0.),
                Vec2::new(width, height),
                Vec2::new(0., height),
            ]
            .map(|p| inverse.transform_point2(p).to_array()),
        );

        self.save_layer(1.);
        self.mesh(mesh, brush, pattern);
        self.save_layer_with(1., LayerEffect::DestinationOut);
        // The viewport color already carries the clip's coverage.
        self.recording.borrow_mut().state.clips = Arc::default();
        self.fill(path, Color::WHITE, rule);
        self.restore();
        self.restore();
    }

    pub fn stroke(&self, path: &Path, color: Color, options: StrokeOptions) {
        if !color.is_transparent() {
            self.stroke_brush(path, Brush::solid(color), options);
        }
    }

    pub fn stroke_brush(&self, path: &Path, brush: Brush, stroke: StrokeOptions) {
        if stroke.line_width > 0. {
            let scale = self.pixel_scale().max_element();
            if scale > 0. {
                match PreparedFill::stroke(path, stroke, scale) {
                    Ok(fill) => self.paint_outline(fill, brush),
                    Err(error) => {
                        self.recording.borrow_mut().error.get_or_insert(error);
                    }
                }
            }
        }
    }

    pub fn rect(&self, bounds: Rect, corners: Corners, color: Color) {
        if !color.is_transparent() {
            self.rect_brush(bounds, corners, Brush::solid(color));
        }
    }

    /// Analytic coverage for gradient and solid boxes uses identical corner geometry.
    pub fn rect_brush(&self, bounds: Rect, corners: Corners, brush: Brush) {
        self.draw_box(bounds, corners, brush, |g| Item::Draw(g, DrawKind::Solid));
    }

    fn draw_box(
        &self,
        bounds: Rect,
        corners: impl Into<Option<Corners>>,
        brush: Brush,
        item: impl FnOnce(Geometry) -> Item,
    ) {
        if bounds.is_empty() {
            return;
        }
        let mut recording = self.recording.borrow_mut();
        let transform = recording.state.transform;
        let Some((inverse, local_pixel)) = inverse_pixel(transform) else {
            return;
        };
        if !recording.charge(6) {
            return;
        }
        let mut clips = Arc::clone(&recording.state.clips);
        let padded = bounds.inflate(local_pixel.x, local_pixel.y);
        // A retained row inside a sheet often inherits several nested clips.
        // Convex clips covering the quad plus its antialias fringe are redundant.
        if !clips.is_empty() && recording.state.depth.is_none() {
            let points = transformed_corners(padded, transform);
            if clips
                .iter()
                .all(|clip| !clip.exclude && points.iter().all(|&p| clip.contains(p)))
            {
                clips = empty_clips();
            }
        }
        let corners = corners.into();
        let quad = if corners.is_none_or(|c| c.radius() > 0.0) {
            if let Some(corners) = corners {
                Arc::make_mut(&mut clips).push(Clip {
                    exclude: false,
                    inverse,
                    bounds,
                    corners,
                });
            }
            padded
        } else {
            bounds
        };
        let mesh = quad_mesh(crate::gpu::rect_corners(quad));
        let geometry = recording.state.geometry(mesh, bounds, brush, Some(clips));
        recording.items.push(item(geometry));
    }

    /// Exterior-only rounded shadow. Spread and CSS blur radius are in local units.
    pub fn outer_shadow(
        &self,
        bounds: Rect,
        corners: impl Into<Corners>,
        spread: f32,
        blur: f32,
        color: Color,
    ) {
        self.offset_shadow(bounds, corners, Vec2::ZERO, spread, blur, color);
    }

    /// Logical padding for a CSS shadow, including the three-sigma blur tail.
    pub fn shadow_padding(offset: Vec2, spread: f32, blur: f32) -> f32 {
        (offset.abs().max_element() + spread + 1.5 * blur.max(0.))
            .ceil()
            .max(1.)
    }

    /// Offset the shadow without moving its interior cutout.
    pub fn offset_shadow(
        &self,
        bounds: Rect,
        corners: impl Into<Corners>,
        offset: Vec2,
        spread: f32,
        blur: f32,
        color: Color,
    ) {
        let corners = corners.into();
        let radius = corners.fitted_radius(bounds);
        let continuous = f32::from(matches!(corners, Corners::Continuous(_)));
        self.draw_shadow(
            bounds,
            offset,
            color,
            [radius, spread, blur.max(0.) * 0.5, continuous],
        );
    }

    /// Fill a continuous capsule, using the same contour as its shadow.
    pub fn continuous_capsule(&self, bounds: Rect, color: Color) {
        self.draw_shadow(bounds, Vec2::ZERO, color, [0., 0., -1., 2.]);
    }

    /// A continuous focus ring has independent inner and outer curvatures.
    pub fn continuous_border(&self, bounds: Rect, radii: [f32; 2], width: f32, color: Color) {
        let [outer, inner] = radii;
        if width > 0. {
            self.draw_shadow(bounds, Vec2::ZERO, color, [outer, width, inner, 3.]);
        }
    }

    /// Shadow cast by the four-point inner ring of a lifted control.
    pub fn capsule_ring_shadow(&self, bounds: Rect, point: f32, inset: f32, color: Color) {
        let radius = 0.5 * bounds.width().min(bounds.height());
        self.draw_shadow(
            bounds,
            Vec2::new(0., 8. * point),
            color,
            [radius, inset, 3. * point, 2.],
        );
    }

    /// Expand a Glass::control_handle quad to include its offset shadow.
    pub fn glass_handle(&self, bounds: Rect, mut handle: Material<'static>) {
        // Eight points of offset plus three standard deviations at 3 pt.
        let padding = Self::shadow_padding(Vec2::new(0., 8.), 0., 6.) * handle.inputs[3][0];
        handle.inputs[3][2] = padding;
        self.material(bounds.inflate(padding, padding), None, handle);
    }

    /// Exterior popover shadow with its opaque/glass interior punched out.
    pub fn popover_shadow(
        &self,
        outer: Rect,
        hole_bounds: Rect,
        hole_radius: f32,
        material: Material<'static>,
    ) {
        if outer.is_empty() {
            return;
        }
        let hole = hole_bounds
            .intersection(&outer)
            .unwrap_or(draw::rect([0.; 4]));
        self.push_hollow_material(outer, hole, hole_radius.max(0.), material);
    }

    fn push_hollow_material(
        &self,
        outer: Rect,
        hole_bounds: Rect,
        hole_radius: f32,
        material: Material<'static>,
    ) {
        let mut recording = self.recording.borrow_mut();
        let Some((_, mesh)) =
            charge_hollow_frame(&mut recording, outer, hole_bounds, hole_radius, false)
        else {
            return;
        };
        let geometry = recording
            .state
            .geometry(mesh, outer, Brush::solid(Color::WHITE), None);
        recording
            .items
            .push(Item::Draw(geometry, DrawKind::Material(material, None)));
    }

    /// Integrate a Gaussian over a finite capsule, including its opposite
    /// edge when the blur is wider than the radius. Sigma is in local units.
    pub fn capsule_shadow(&self, bounds: Rect, offset: Vec2, sigma: f32, color: Color) {
        self.capsule_shadow_with_cutout(bounds, offset, sigma, color, true);
    }

    /// Disable the cutout when an opaque fill will cover the shadow.
    /// Cutting the same edge twice leaves a bright fringe.
    pub fn capsule_shadow_with_cutout(
        &self,
        bounds: Rect,
        offset: Vec2,
        sigma: f32,
        color: Color,
        cutout: bool,
    ) {
        let radius = 0.5 * bounds.width().min(bounds.height());
        let shape = if cutout { 2. } else { 4. };
        self.draw_shadow(bounds, offset, color, [radius, 0., sigma.max(0.), shape]);
    }

    fn draw_shadow(&self, bounds: Rect, offset: Vec2, color: Color, shape: [f32; 4]) {
        if bounds.is_empty() || color.is_transparent() {
            return;
        }
        let [radius, spread, sigma, _] = shape;
        let mut material = Material {
            wgsl: crate::scene::materials::SHADOW,
            inputs: [
                color.to_array(),
                shape,
                [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y],
                [offset.x, offset.y, 0., 0.],
            ],
            backdrop: None,
        };
        if shape[3] == 3. {
            self.material(bounds, None, material);
            return;
        }
        if sigma < 0. && shape[3] == 2. {
            let mut recording = self.recording.borrow_mut();
            if !recording.charge(CAPSULE_INDICES.len()) {
                return;
            }
            let Some(mesh) = capsule_mesh(recording.state.transform, bounds, &mut material) else {
                return;
            };
            let geometry = recording
                .state
                .geometry(mesh, bounds, Brush::solid(Color::WHITE), None);
            recording
                .items
                .push(Item::Draw(geometry, DrawKind::Material(material, None)));
            return;
        }
        let pad = Self::shadow_padding(offset, spread, 2. * sigma);
        self.push_hollow_material(bounds.inflate(pad, pad), bounds, radius, material);
    }

    /// An inset stroke uses the same analytic edge coverage as filled shapes.
    /// The inner edge is a subtractive clip in local coordinates, so neither
    /// edge depends on tessellation density or multisample support.
    pub fn border(&self, bounds: Rect, corners: impl Into<Corners>, width: f32, color: Color) {
        if width <= 0. || bounds.is_empty() || color.is_transparent() {
            return;
        }
        let corners = corners.into();
        let radius = corners.fitted_radius(bounds);
        let corners = corners.with_radius(radius);
        let Some((inner, inner_corners)) = corners.inset(bounds, width) else {
            self.rect(bounds, corners, color);
            return;
        };
        let mut recording = self.recording.borrow_mut();
        let Some((inverse, mesh)) = charge_hollow_frame(
            &mut recording,
            bounds,
            inner,
            inner_corners.radius(),
            radius > 0.,
        ) else {
            return;
        };
        let clips = Clip::box_clips(
            &recording.state.clips,
            inverse,
            bounds,
            corners,
            Some((inner, inner_corners)),
        );
        let geometry = recording
            .state
            .geometry(mesh, bounds, Brush::solid(color), Some(clips));
        recording.items.push(Item::Draw(geometry, DrawKind::Solid));
    }

    /// Stroke centered on the supplied edge, using the same coverage as an inset border.
    pub fn outline(&self, bounds: Rect, corners: Corners, width: f32, color: Color) {
        if !bounds.is_empty() {
            let half = width * 0.5;
            self.border(
                bounds.inflate(half, half),
                corners
                    .with_radius(corners.fitted_radius(bounds))
                    .outset(half),
                width,
                color,
            );
        }
    }

    pub fn circle(&self, center: Vec2, radius: f32, color: Color) {
        if radius > 0. {
            self.rect(
                Rect::new(
                    (center - Vec2::splat(radius)).to_array().into(),
                    (center + Vec2::splat(radius)).to_array().into(),
                ),
                Corners::Round(radius),
                color,
            );
        }
    }

    pub fn glyph_mask(&self, bounds: Rect, mask: &GlyphMask, ink: Color, blend: GlyphBlend) {
        self.draw_box(bounds, Corners::SQUARE, Brush::solid(ink), |geometry| {
            Item::Draw(geometry, DrawKind::GlyphMask(mask.clone(), blend))
        });
    }

    pub fn image(&self, bounds: Rect, bitmap: &Bitmap, opacity: f32) {
        self.image_sampled(bounds, bitmap, opacity, ImageSampling::Nearest);
    }

    /// Draw an indexed, deformable mesh with normalized texture coordinates.
    pub fn image_mesh(
        &self,
        mesh: Arc<Mesh>,
        uvs: Arc<[[f32; 2]]>,
        bitmap: &Bitmap,
        opacity: f32,
    ) -> Result<(), String> {
        if mesh.vertices.len() != uvs.len() || mesh.indices.iter().any(|&i| i as usize >= uvs.len())
        {
            return Err("Invalid image mesh indices or UVs".into());
        }
        if !self.recording.borrow_mut().charge(mesh.indices.len()) {
            return Err("Ika drawing exceeds render work budget".into());
        }
        let bounds = mesh_bounds(&mesh);
        let mut recording = self.recording.borrow_mut();
        let mut geometry = recording
            .state
            .geometry(mesh, bounds, Brush::solid(Color::WHITE), None);
        geometry.opacity = opacity;
        recording.items.push(Item::Draw(
            geometry,
            DrawKind::Image(bitmap.clone(), ImageSampling::Trilinear, Some(uvs)),
        ));
        Ok(())
    }

    pub fn image_sampled(
        &self,
        bounds: Rect,
        bitmap: &Bitmap,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.image_quad(bounds, opacity, |geometry| {
            Item::Draw(geometry, DrawKind::Image(bitmap.clone(), sampling, None))
        });
    }

    /// Sample a straight-alpha texture owned by the device used to render this canvas.
    #[cfg(target_arch = "wasm32")]
    pub fn web_video(
        &self,
        bounds: Rect,
        frame: &wgpu::ExternalImageSource,
        id: u32,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.image_quad(bounds, opacity, |geometry| {
            Item::Draw(
                geometry,
                DrawKind::WebVideo(Box::new(frame.clone()), id, sampling),
            )
        });
    }

    /// The decoded frame must stay open through submission of this canvas.
    #[cfg(target_arch = "wasm32")]
    pub fn external_video(
        &self,
        bounds: Rect,
        frame: &wgpu::ExternalTexture,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.image_quad(bounds, opacity, |geometry| {
            Item::Draw(geometry, DrawKind::ExternalVideo(frame.clone(), sampling))
        });
    }

    pub fn image_view(
        &self,
        bounds: Rect,
        view: &wgpu::TextureView,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.draw_texture(bounds, bounds, view, opacity, sampling, false);
    }

    /// Sample a premultiplied texture owned by the device used to render this canvas.
    pub fn image_view_premultiplied(
        &self,
        bounds: Rect,
        view: &wgpu::TextureView,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.draw_texture(bounds, bounds, view, opacity, sampling, true);
    }

    /// Draw a premultiplied texture in its original coordinates, extending
    /// its nearest edge texels over any uncovered part of the destination.
    pub fn image_view_clamped(
        &self,
        destination: Rect,
        image: Rect,
        view: &wgpu::TextureView,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        if !image.is_empty() {
            self.draw_texture(destination, image, view, opacity, sampling, true);
        }
    }

    fn draw_texture(
        &self,
        destination: Rect,
        image: Rect,
        view: &wgpu::TextureView,
        opacity: f32,
        sampling: ImageSampling,
        premultiplied: bool,
    ) {
        self.image_quad(destination, opacity, |mut geometry| {
            geometry.bounds = image;
            Item::Draw(
                geometry,
                DrawKind::Texture(Arc::new(view.clone()), sampling, premultiplied),
            )
        });
    }

    fn image_quad(&self, bounds: Rect, opacity: f32, item: impl FnOnce(Geometry) -> Item) {
        if opacity > 0. {
            self.draw_box(
                bounds,
                Corners::Round(0.),
                Brush::solid(Color::WHITE),
                |mut geometry| {
                    geometry.opacity = opacity.clamp(0., 1.);
                    item(geometry)
                },
            );
        }
    }

    /// Pass no clip when the material computes its own analytic coverage.
    /// Extend the mesh one device pixel while preserving the logical bounds.
    pub fn material(
        &self,
        bounds: Rect,
        corners: impl Into<Option<Corners>>,
        material: Material<'static>,
    ) {
        self.draw_box(bounds, corners, Brush::solid(Color::WHITE), |geometry| {
            Item::Draw(geometry, DrawKind::Material(material, None))
        });
    }

    /// Draw a GPU-evaluated audio waveform using a subpixel max-mip pyramid
    /// and monotone cubic Hermite interpolation when zoomed in.
    pub fn audio_waveform(&self, bounds: Rect, waveform: AudioWaveform) {
        let finite = |v: f32| if v.is_finite() { v } else { 0. };
        let (p1, p3, mode) = match waveform.style {
            AudioWaveformStyle::Timeline { fades, fade_curves } => (
                fades.map(finite),
                [finite(fade_curves[0]), finite(fade_curves[1]), 0., 0.],
                0.,
            ),
            AudioWaveformStyle::Centered { secondary, split } => {
                (secondary.to_array(), [finite(split), 0., 0., 0.], 1.)
            }
        };
        let material = Material {
            wgsl: crate::scene::materials::WAVEFORM,
            inputs: [
                waveform.color.to_array(),
                p1,
                [
                    finite(waveform.bin_range[0]),
                    finite(waveform.bin_range[1]),
                    waveform.bin_count.max(1) as f32,
                    mode,
                ],
                p3,
            ],
            backdrop: None,
        };
        self.draw_box(
            bounds,
            Corners::Round(0.),
            Brush::solid(Color::WHITE),
            |geometry| {
                Item::Draw(
                    geometry,
                    DrawKind::Material(material, Some(waveform.values)),
                )
            },
        );
    }

    pub fn mesh(&self, mesh: impl Into<Arc<Mesh>>, brush: Brush, pattern: Option<AlphaPattern>) {
        let mut recording = self.recording.borrow_mut();
        let mesh = mesh.into();
        let bounds = mesh_bounds(&mesh);
        let geometry = recording.state.geometry(mesh, bounds, brush, None);
        recording.items.push(Item::Draw(
            geometry,
            pattern.map_or(DrawKind::Solid, DrawKind::AlphaPattern),
        ));
    }

    fn draw(
        &self,
        path: &Path,
        rule: FillRule,
        stroke: Option<StrokeOptions>,
        brush: Brush,
        item: impl FnOnce(Geometry) -> Item,
    ) {
        let mut recording = self.recording.borrow_mut();
        let transform = recording.state.transform;
        let scale = transform
            .matrix2
            .x_axis
            .length()
            .max(transform.matrix2.y_axis.length());
        if scale <= 0. || !scale.is_finite() {
            return;
        }
        let limit = recording.work.unwrap_or(MAX_PATH_WORK).min(MAX_PATH_WORK);
        let mut work = limit;
        let tolerance = PATH_TOLERANCE_PX;
        let mesh = draw::tessellate_path(path, stroke, rule, tolerance / scale, &mut work);
        if let Some(remaining) = &mut recording.work {
            *remaining -= limit - work;
        }
        match mesh {
            Ok(mesh) if mesh.indices.is_empty() => {}
            Ok(mesh) => {
                let mesh = Arc::new(mesh);
                let bounds = mesh_bounds(&mesh);
                let geometry = recording.state.geometry(mesh, bounds, brush, None);
                recording.items.push(item(geometry));
            }
            Err(error) => {
                recording.error.get_or_insert(error);
            }
        }
    }

    pub fn render(
        &self,
        renderer: &mut GpuRenderer,
        target: &wgpu::TextureView,
        clear: Color,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        renderer.render(self.size, &self.recorded()?.items, target, gpu_color(clear))
    }

    pub fn encode_into(
        &self,
        renderer: &mut GpuRenderer,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clear: Color,
    ) -> Result<(), String> {
        renderer.encode_into(
            encoder,
            self.size,
            &self.recorded()?.items,
            target,
            gpu_color(clear),
        )
    }

    pub(crate) fn render_with_copy(
        &self,
        renderer: &mut GpuRenderer,
        target: &wgpu::TextureView,
        clear: Color,
        copy: Option<(
            wgpu::TexelCopyTextureInfo<'_>,
            wgpu::TexelCopyTextureInfo<'_>,
            wgpu::Extent3d,
        )>,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        renderer.render_with_copy(
            self.size,
            &self.recorded()?.items,
            target,
            gpu_color(clear),
            copy,
        )
    }

    /// The coverage of a transparent recording in device coordinates.
    /// Backdrop-dependent recordings keep their original sampling domain.
    pub fn content_region(&self) -> Result<Option<Region>, String> {
        let recording = self.recorded()?;
        Ok(content_bounds(
            self.size,
            &recording.items,
            reads_backdrop(&recording.items),
        ))
    }

    /// Draw a transparent crop at its original device coordinates into a tight texture.
    pub fn render_region(
        &self,
        renderer: &mut GpuRenderer,
        target: &wgpu::TextureView,
        region: Region,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let texture = target.texture();
        if !region.fits(self.size) || region.size != [texture.width(), texture.height()] {
            return Err("Ika recording region and render target dimensions do not match".into());
        }
        let recording = self.recorded()?;
        if region != Region::full(self.size) && reads_backdrop(&recording.items) {
            return Err("Backdrop-dependent Ika recordings require a full target".into());
        }
        renderer.render_region(region, &recording.items, target, wgpu::Color::TRANSPARENT)
    }

    pub fn encode_region_into(
        &self,
        renderer: &mut GpuRenderer,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        region: Region,
    ) -> Result<(), String> {
        let texture = target.texture();
        if !region.fits(self.size) || region.size != [texture.width(), texture.height()] {
            return Err("Ika recording region and render target dimensions do not match".into());
        }
        let recording = self.recorded()?;
        if region != Region::full(self.size) && reads_backdrop(&recording.items) {
            return Err("Backdrop-dependent Ika recordings require a full target".into());
        }
        renderer.encode_region_into(
            encoder,
            region,
            &recording.items,
            target,
            wgpu::Color::TRANSPARENT,
        )
    }

    /// Read an RGBA frame with straight alpha.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_straight_rgba(&self, clear: Color) -> Result<Vec<u8>, String> {
        self.read_straight_rgba_region(clear, Region::full(self.size))
    }

    /// Keep the full sampling domain for backdrop effects, copying only the requested pixels.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_straight_rgba_region(
        &self,
        clear: Color,
        region: Region,
    ) -> Result<Vec<u8>, String> {
        crate::scene::headless::copy_headless_region(
            self.size,
            &self.recorded()?.items,
            gpu_color(clear),
            region,
        )?
        .into_straight_pixels()
    }

    fn recorded(&self) -> Result<std::cell::Ref<'_, Recording>, String> {
        let recording = self.recording.borrow();
        assert!(recording.scopes.is_empty(), "unbalanced Ika canvas save");
        match &recording.error {
            Some(error) => Err(error.clone()),
            None => Ok(recording),
        }
    }
}

fn reads_backdrop(items: &[Item]) -> bool {
    items.iter().any(|item| {
        matches!(item, Item::Layer(_, _, _, effect) if effect.uses_parent())
            || item.reads_backdrop()
    })
}

fn push_clip(state: &mut DrawingState, bounds: Rect, corners: Corners, exclude: bool) {
    Arc::make_mut(&mut state.clips).push(Clip {
        inverse: state.transform.inverse(),
        bounds,
        corners,
        exclude,
    });
}

fn content_bounds(size: [u32; 2], items: &[Item], backdrop: bool) -> Option<Region> {
    if backdrop {
        Some(Region::full(size))
    } else {
        layer_region(size, items, &LayerEffect::Normal)
    }
}

pub fn quad_mesh(vertices: [[f32; 2]; 4]) -> Arc<Mesh> {
    Arc::new(Mesh {
        vertices: vertices.into(),
        indices: crate::gpu::QUAD_INDICES.into(),
    })
}

pub fn inverse_pixel(transform: Affine2) -> Option<(Affine2, Vec2)> {
    let det = transform.matrix2.determinant();
    if !det.is_finite() || det == 0. {
        return None;
    }
    let inverse = transform.inverse();
    let pixel = inverse.matrix2.x_axis.abs() + inverse.matrix2.y_axis.abs();
    (inverse.is_finite() && pixel.is_finite()).then_some((inverse, pixel))
}

/// 8-triangle (4-strip) hollow frame covering `outer - hole` with zero interior overdraw.
fn charge_hollow_frame(
    recording: &mut Recording,
    outer: Rect,
    inner: Rect,
    inner_radius: f32,
    inflate_outer: bool,
) -> Option<(Affine2, Arc<Mesh>)> {
    let (inverse, local_pixel) = inverse_pixel(recording.state.transform)?;
    let outer = if inflate_outer {
        outer.inflate(local_pixel.x, local_pixel.y)
    } else {
        outer
    };
    let mesh = box_mesh(outer, frame_hole(inner, inner_radius, local_pixel));
    recording
        .charge(mesh.indices.len())
        .then_some((inverse, mesh))
}

/// Omit the fully transparent interior, leaving two pixels for edge coverage.
pub fn frame_hole(inner: Rect, radius: f32, pixel: Vec2) -> Option<Rect> {
    let hole = inner.inflate(-(radius + 2. * pixel.x), -(radius + 2. * pixel.y));
    (!hole.is_empty()).then_some(hole)
}

// Continuous capsules use four corner quads and the strips between them.
// Split each corner towards the center so derivatives at the join extrapolate
// its own texture coordinates. The middle cell has zero area on the short axis.
const CAPSULE_INDICES: [u32; 48] = [
    0, 1, 5, 5, 4, 0, 3, 7, 6, 6, 2, 3, // top corners
    10, 11, 15, 15, 14, 10, 9, 13, 12, 12, 8, 9, // bottom corners
    1, 2, 6, 6, 5, 1, 4, 5, 9, 9, 8, 4, // top and left
    6, 7, 11, 11, 10, 6, 9, 10, 14, 14, 13, 9, // right and bottom
];

fn capsule_mesh(
    transform: Affine2,
    bounds: Rect,
    material: &mut Material<'_>,
) -> Option<Arc<Mesh>> {
    let (_, pixel) = inverse_pixel(transform)?;
    let matrix = transform.matrix2;
    let aligned = matrix.x_axis.y == 0.
        && matrix.y_axis.x == 0.
        && transformed_corners(bounds, transform)
            .into_iter()
            .all(|p| p == p.round());
    let pad = if aligned { Vec2::ZERO } else { pixel };
    // Round positions and normalized coordinates separately at the vertex boundary.
    const SPAN: f64 = 1.528665;
    let radius = f64::from(bounds.width().min(bounds.height())) * 0.5;
    let span = radius * SPAN;
    let axis = |start: f32, end: f32, pad: f32| {
        let extent = (f64::from(end) - f64::from(start)) * 0.5;
        let arc = extent.min(span);
        let grid = [
            start - pad,
            (f64::from(start) + arc) as f32,
            (f64::from(end) - arc) as f32,
            end + pad,
        ];
        let inner = (1. - (extent / span) as f32).max(0.);
        // Extrapolate each end from its actual vertex interval. Rounding in
        // device space can make the two sides slightly different lengths.
        let outer = |width: f32| {
            let length = width - pad;
            if length > 0. {
                (1. - inner).mul_add(pad / length, 1.)
            } else {
                1.
            }
        };
        let blend = ((span - extent) / (span - radius)).clamp(0., 1.) as f32;
        (
            grid,
            [
                outer(grid[1] - grid[0]),
                inner,
                outer(grid[3] - grid[2]),
                blend,
            ],
        )
    };
    let (x, [left, u, right, bx]) = axis(bounds.min.x, bounds.max.x, pad.x);
    let (y, [top, v, bottom, by]) = axis(bounds.min.y, bounds.max.y, pad.y);
    material.inputs[1][0] = bx;
    material.inputs[1][1] = by;
    material.inputs[2] = [left, top, right, bottom];
    material.inputs[3] = [u, v, 0., 0.];
    let vertices = y.into_iter().flat_map(|y| x.map(|x| [x, y])).collect();
    Some(Arc::new(Mesh {
        vertices,
        indices: CAPSULE_INDICES.into(),
    }))
}

pub fn box_mesh(outer: Rect, hole: Option<Rect>) -> Arc<Mesh> {
    let corners = crate::gpu::rect_corners(outer);
    let Some(hole) = hole else {
        return quad_mesh(corners);
    };
    let vertices = corners
        .into_iter()
        .chain(crate::gpu::rect_corners(hole))
        .collect();
    let indices = vec![
        0, 1, 5, 0, 5, 4, // top strip
        1, 2, 6, 1, 6, 5, // right strip
        2, 3, 7, 2, 7, 6, // bottom strip
        3, 0, 4, 3, 4, 7, // left strip
    ];
    Arc::new(Mesh { vertices, indices })
}

fn layer_region(size: [u32; 2], children: &[Item], effect: &LayerEffect) -> Option<Region> {
    if matches!(effect, LayerEffect::Mask { .. } | LayerEffect::Compute(_)) {
        return Some(Region::full(size));
    }
    let bounds = children
        .iter()
        .map(Item::bounds)
        .reduce(|a, b| a.union(&b))?;
    let padding = match effect {
        LayerEffect::Blur { sigma, horizontal } => {
            let pad = (3. * sigma).ceil() + 2.;
            if *horizontal {
                Vec2::new(pad, 0.)
            } else {
                Vec2::new(0., pad)
            }
        }
        LayerEffect::Morphology {
            step,
            radius,
            erode: false,
        } => (step.abs() * *radius as f32).ceil(),
        LayerEffect::DirectionalBlur { sigma, .. } => (sigma.abs() * 3.).ceil() + Vec2::splat(2.),
        LayerEffect::Offset(shift)
        | LayerEffect::Displace {
            amplitude: shift, ..
        } => shift.abs().ceil(),
        LayerEffect::Outline { sigma, .. } => Vec2::splat((3. * sigma).ceil()),
        _ => Vec2::ZERO,
    };
    region_for_size(size, bounds.inflate(padding.x, padding.y))
}

/// Clip device bounds to the frame and round outwards to whole pixels.
pub fn region_for_size(size: [u32; 2], bounds: Rect) -> Option<Region> {
    let [width, height] = size.map(|side| side as f32);
    let bounds = bounds.intersection(&draw::rect([0., 0., width, height]))?;
    let min = bounds.min.to_array().map(|side| side.floor() as u32);
    let max = bounds.max.to_array().map(|side| side.ceil() as u32);
    Some(Region {
        origin: min,
        size: [max[0] - min[0], max[1] - min[1]],
    })
}

fn mesh_bounds(mesh: &Mesh) -> Rect {
    Rect::from_points(mesh.vertices.iter().copied().map(ika_2d::Point::from))
}

fn gpu_color(color: Color) -> wgpu::Color {
    let [r, g, b, a] = color.premultiply().to_array().map(f64::from);
    wgpu::Color { r, g, b, a }
}
