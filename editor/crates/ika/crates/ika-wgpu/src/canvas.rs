mod operations;
pub use operations::{Operation, repeat_offsets};

use crate::scene::{
    Brush, Clip, Command, DrawCommand, Geometry, GpuRenderer, Image, LayerEffect, Material, Region,
};
pub use crate::scene::{ImageSampling, TileSampling};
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
        let bytes = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|area| area.checked_mul(4));
        if size.contains(&0) || bytes != Some(pixels.len()) {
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

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Assemble one coverage mask from separately tessellated shapes. Overlaps
/// form a union, so each shape must include all its winding contours.
#[derive(Default)]
pub struct CoverageBatch {
    mesh: Mesh,
    work: usize,
}

impl CoverageBatch {
    pub fn push(&mut self, fill: &PreparedFill, offset: Vec2) -> Result<(), String> {
        if self.work + fill.work > MAX_PATH_WORK {
            return Err("path rendering exceeds render work budget".into());
        }
        self.work += fill.work;
        let base = self.mesh.vertices.len() as u32;
        self.mesh.vertices.extend(
            fill.mesh
                .vertices
                .iter()
                .map(|[x, y]| [x + offset.x, y + offset.y]),
        );
        self.mesh
            .indices
            .extend(fill.mesh.indices.iter().map(|i| base + i));
        Ok(())
    }

    pub fn finish(self) -> Option<PreparedFill> {
        (!self.mesh.indices.is_empty()).then(|| PreparedFill::from_mesh(self.mesh, self.work))
    }
}

/// An immutable fill mesh at a given device scale. The canvas still rasterizes
/// the triangles with GPU coverage and applies the current transform and clip.
pub struct PreparedFill {
    mesh: Arc<Mesh>,
    bounds: Rect,
    work: usize,
}

impl PreparedFill {
    pub fn new(path: &Path, rule: FillRule, scale: f32) -> Result<Self, String> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Ika fill scale must be finite and positive".into());
        }
        let mut work = MAX_PATH_WORK;
        let mesh = draw::tessellate_path(path, None, rule, PATH_TOLERANCE_PX / scale, &mut work)?;
        Ok(Self::from_mesh(mesh, MAX_PATH_WORK - work))
    }

    fn from_mesh(mesh: Mesh, work: usize) -> Self {
        Self {
            bounds: mesh_bounds(&mesh),
            mesh: Arc::new(mesh),
            work,
        }
    }

    pub fn retained_bytes(&self) -> usize {
        draw::mesh_bytes(&self.mesh)
    }

    /// Flatten at the mask's raster scale. Using the final display scale
    /// here loses curvature before the coverage samples are generated.
    pub fn for_coverage(path: &Path, rule: FillRule, scale: f32) -> Result<Self, String> {
        Self::new(
            path,
            rule,
            scale * TileSampling::CachedMask4x.scale() as f32,
        )
    }

    /// Record a small fill for antialiased composition on the destination GPU.
    pub fn coverage_tile(&self, scale: f32) -> Option<(Rect, VectorTile)> {
        const SUBPIXELS: u32 = TileSampling::CachedMask4x.scale();
        let min = Vec2::new(self.bounds.min.x, self.bounds.min.y) * scale;
        let max = Vec2::new(self.bounds.max.x, self.bounds.max.y) * scale;
        let origin = min.floor() - Vec2::ONE;
        let extent = max.ceil() + Vec2::ONE - origin;
        if self.mesh.indices.is_empty() || !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let size = extent
            .to_array()
            .map(|side| (side as u32).saturating_mul(SUBPIXELS));
        let max_axis = wgpu::Limits::downlevel_defaults().max_texture_dimension_2d;
        if size.contains(&0)
            || size[0].max(size[1]) > max_axis
            || size[0] as usize * size[1] as usize > TileSampling::CACHE_PIXEL_LIMIT
        {
            return None;
        }
        let transform = Affine2::from_scale_angle_translation(
            Vec2::splat(scale * SUBPIXELS as f32),
            0.0,
            -origin * SUBPIXELS as f32,
        );
        let tile = Canvas::for_scene(size, transform, Arc::default(), self.work);
        tile.fill_prepared(self, Color::WHITE);
        let bounds = Rect::new(
            (origin / scale).to_array().into(),
            ((origin + extent) / scale).to_array().into(),
        );
        Some((bounds, tile.into_tile()))
    }
}

/// A repeating single-channel coverage map for a tinted path.
#[derive(Clone)]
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
        reads_backdrop(self.items())
    }

    pub fn depth_at(&self, point: Vec2) -> Option<f32> {
        pick_items(self.items(), point, false)
    }
}

pub(crate) enum Item {
    Geometry(Geometry),
    Image(Geometry, Bitmap, ImageSampling),
    #[cfg(target_arch = "wasm32")]
    ExternalVideo(Geometry, wgpu::ExternalTexture, ImageSampling),
    #[cfg(target_arch = "wasm32")]
    WebVideo(Geometry, Box<wgpu::ExternalImageSource>, u32, ImageSampling),
    Texture(
        Geometry,
        Box<RecordedResource<wgpu::TextureView>>,
        ImageSampling,
        bool,
    ),
    AlphaPattern(Geometry, AlphaPattern),
    Tile(Geometry, VectorTile, Option<Affine2>, TileSampling),
    Material(Geometry, Material<'static>),
    Layer(Box<RecordedResource<[Item]>>, f32, Region, LayerEffect),
}

impl Item {
    fn geometry(&self) -> Option<&Geometry> {
        match self {
            Self::Geometry(geometry)
            | Self::Image(geometry, _, _)
            | Self::Texture(geometry, ..)
            | Self::AlphaPattern(geometry, _)
            | Self::Tile(geometry, ..)
            | Self::Material(geometry, _) => Some(geometry),
            #[cfg(target_arch = "wasm32")]
            Self::WebVideo(geometry, ..) | Self::ExternalVideo(geometry, ..) => Some(geometry),
            Self::Layer(..) => None,
        }
    }

    fn bounds(&self) -> Rect {
        match self {
            Self::Layer(_, _, region, _) => region_rect(*region),
            // Clamped image UVs may be a subset of the actual quad.
            Self::Texture(g, ..) => {
                device_bounds(mesh_bounds(&g.mesh), g.transform).inflate(1., 1.)
            }
            _ => {
                let geometry = self.geometry().expect("canvas item geometry");
                device_bounds(geometry.bounds, geometry.transform).inflate(1., 1.)
            }
        }
    }

    fn depth_at(&self, point: Vec2, luminance: bool) -> Option<f32> {
        if let Self::Layer(items, opacity, region, _) = self {
            if *opacity <= 0. || !region_rect(*region).contains(point.to_array().into()) {
                return None;
            }
            return pick_items(items.as_ref().borrow(), point, luminance);
        }
        let geometry = self.geometry().expect("canvas item geometry");
        let local = geometry.visible_local(point)?;
        let on_shape = geometry.mesh_contains(point, local, 0.)
            && match self {
                Self::Image(_, bitmap, _) => geometry
                    .bitmap_pixel(local, bitmap.size, &bitmap.pixels)
                    .is_some_and(|[r, g, b, a]| {
                        a != 0 && (!luminance || r != 0 || g != 0 || b != 0)
                    }),
                _ => !luminance || geometry.brush.luminance(local) > 0.,
            };
        let [x, y, offset] = geometry.depth.unwrap_or_default();
        on_shape.then_some(x * local.x + y * local.y + offset)
    }

    fn bytes(&self) -> usize {
        std::mem::size_of::<Self>().saturating_add(match self {
            Self::Layer(children, ..) => retained_bytes(children.as_ref().borrow()),
            _ => {
                let g = self.geometry().expect("canvas item geometry");
                g.retained_bytes().saturating_add(match self {
                    Self::Image(_, bitmap, _) => bitmap.pixels.len(),
                    Self::AlphaPattern(_, pattern) => pattern.pixels.len(),
                    Self::Tile(_, tile, ..) => tile.list.bytes,
                    _ => 0,
                })
            }
        })
    }
}

fn retained_bytes(items: &[Item]) -> usize {
    items.iter().map(Item::bytes).fold(0, usize::saturating_add)
}

fn pick_items(items: &[Item], point: Vec2, luminance: bool) -> Option<f32> {
    let mut depth: Option<f32> = None;
    for item in items {
        if let Item::Layer(_, _, _, LayerEffect::Mask { luminance }) = item {
            if item.depth_at(point, *luminance).is_none() {
                depth = None;
            }
        } else if let Some(candidate) = item.depth_at(point, luminance) {
            depth = Some(depth.map_or(candidate, |depth| depth.min(candidate)));
        }
    }
    depth
}

fn region_rect(region: Region) -> Rect {
    let [left, top] = region.origin.map(|side| side as f32);
    let [width, height] = region.size.map(|side| side as f32);
    draw::rect([left, top, left + width, top + height])
}

fn device_bounds(bounds: Rect, transform: Affine2) -> Rect {
    let Rect { min, max } = bounds;
    Rect::from_points(
        [
            [min.x, min.y],
            [max.x, min.y],
            [min.x, max.y],
            [max.x, max.y],
        ]
        .map(|point| {
            draw::Point::from(
                transform
                    .transform_point2(Vec2::from_array(point))
                    .to_array(),
            )
        }),
    )
}

impl DrawCommand for Item {
    fn draw_command(&self) -> Command<'_, Self> {
        match self {
            Self::Geometry(geometry) => Command::Draw {
                geometry,
                projection: None,
                image: None,
            },
            Self::Image(geometry, bitmap, sampling) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::Bitmap {
                    revision: bitmap.revision,
                    size: bitmap.size,
                    pixels: &bitmap.pixels,
                    sampling: *sampling,
                    premultiplied: bitmap.premultiplied,
                }),
            },
            #[cfg(target_arch = "wasm32")]
            Self::ExternalVideo(geometry, frame, sampling) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::ExternalVideo(frame, *sampling)),
            },
            #[cfg(target_arch = "wasm32")]
            Self::WebVideo(geometry, frame, id, sampling) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::WebVideo {
                    frame,
                    id: *id,
                    sampling: *sampling,
                }),
            },
            Self::Texture(geometry, view, sampling, premultiplied) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::Texture {
                    view: view.as_ref().borrow(),
                    sampling: *sampling,
                    premultiplied: *premultiplied,
                }),
            },
            Self::AlphaPattern(geometry, pattern) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::AlphaPattern {
                    revision: pattern.revision,
                    size: pattern.size,
                    pixels: &pattern.pixels,
                    uv: pattern.uv,
                }),
            },
            Self::Tile(geometry, tile, uv, sampling) => Command::Tile {
                geometry,
                commands: tile.list.items(),
                size: tile.list.size,
                identity: tile.identity,
                replaces: tile.replaces,
                uv: *uv,
                sampling: *sampling,
            },
            Self::Material(geometry, material) => Command::Material {
                geometry,
                material: *material,
            },
            Self::Layer(commands, opacity, region, effect) => Command::Layer {
                depth: false,
                commands: commands.as_ref().borrow(),
                opacity: *opacity,
                region: *region,
                effect: effect.clone(),
            },
        }
    }
}

#[derive(Clone, Default)]
struct DrawingState {
    transform: Affine2,
    clips: Arc<Vec<Clip>>,
    depth: Option<[f32; 3]>,
    normal: Option<[f32; 3]>,
}

struct Scope {
    state: DrawingState,
    layer: Option<LayerScope>,
}

struct LayerScope {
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
            start,
            opacity,
            effect,
            region,
        }) = scope.layer
        {
            let children = recording.items.split_off(start);
            let region = region.or_else(|| self.layer_region(&children, &effect));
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

    fn layer_region(&self, children: &[Item], effect: &LayerEffect) -> Option<Region> {
        // A standalone mask samples transparent coverage across its parent wherever
        // the caller did not provide a content region.
        if matches!(effect, LayerEffect::Mask { .. }) {
            return Some(Region::full(self.size));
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
            LayerEffect::DirectionalBlur { sigma, .. } => {
                (sigma.abs() * 3.).ceil() + Vec2::splat(2.)
            }
            LayerEffect::Offset(shift)
            | LayerEffect::Displace {
                amplitude: shift, ..
            } => shift.abs().ceil(),
            LayerEffect::Outline { sigma, .. } => Vec2::splat((3. * sigma).ceil()),
            _ => Vec2::ZERO,
        };
        self.region(bounds.inflate(padding.x, padding.y))
    }

    fn region(&self, bounds: Rect) -> Option<Region> {
        let [width, height] = self.size.map(|side| side as f32);
        let bounds = bounds.intersection(&draw::rect([0., 0., width, height]))?;
        let min = bounds.min.to_array().map(|side| side.floor() as u32);
        let max = bounds.max.to_array().map(|side| side.ceil() as u32);
        Some(Region {
            origin: min,
            size: [max[0] - min[0], max[1] - min[1]],
        })
    }

    /// Isolate a filter with an explicit source region in local coordinates.
    pub fn save_layer_in(&self, bounds: Rect, effect: LayerEffect) {
        let bounds = device_bounds(bounds, self.local_to_device());
        let region = self.region(bounds).unwrap_or(Region {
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
        let start = self.recording.borrow().items.len();
        self.save();
        let content = draw_content();
        self.restore();
        let region = self.layer_region(
            &self.recording.borrow().items[start..],
            &LayerEffect::Normal,
        );
        if let Some(region) = region {
            self.push_scope(Some((1., LayerEffect::Mask { luminance }, Some(region))));
            // Content already carries inherited clip coverage.
            self.recording.borrow_mut().state.clips = Arc::default();
            draw_mask();
            self.restore();
        }
        self.restore();
        content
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
        self.save_layer_with(
            1.,
            LayerEffect::Blur {
                sigma: sigma * scale.y,
                horizontal: false,
            },
        );
        self.save_layer_with(
            1.,
            LayerEffect::Blur {
                sigma: sigma * scale.x,
                horizontal: true,
            },
        );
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
        let state = &mut recording.state;
        Arc::make_mut(&mut state.clips).push(Clip {
            exclude: false,
            inverse: state.transform.inverse(),
            bounds,
            corners,
        });
    }

    pub fn fill(&self, path: &Path, color: Color, rule: FillRule) {
        self.path(path, color, rule, None);
    }

    pub fn fill_prepared(&self, fill: &PreparedFill, color: Color) {
        if fill.mesh.indices.is_empty() {
            return;
        }
        let mut recording = self.recording.borrow_mut();
        if !recording.charge(fill.work) {
            return;
        }
        let state = &recording.state;
        let geometry = Geometry {
            mesh: Arc::clone(&fill.mesh),
            bounds: fill.bounds,
            transform: state.transform,
            clips: Arc::clone(&state.clips),
            depth: state.depth,
            normal: state.normal,
            brush: Brush::solid(color),
            opacity: 1.0,
        };
        recording.items.push(Item::Geometry(geometry));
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
        use panko::LayerBlendMode;
        let scale = self.pixel_scale();
        if foreground.a != 1.0 || background.a != 1.0 || scale.min_element() <= 0.0 {
            self.fill_prepared(fill, foreground);
            return;
        }
        for (index, (fg, bg)) in foreground
            .to_rgb_array()
            .into_iter()
            .zip(background.to_rgb_array())
            .enumerate()
        {
            if fg == bg {
                continue;
            }
            let (mode, neutral, component) = if fg > bg {
                (LayerBlendMode::Screen, 0.0, (fg - bg) / (1.0 - bg))
            } else {
                (LayerBlendMode::Multiply, 1.0, fg / bg)
            };
            let mut rgb = [neutral; 3];
            rgb[index] = component;
            self.save_layer_with(1.0, LayerEffect::Blend(mode));
            self.translate(axis * ((1.0 - index as f32) / 3.0) / scale);
            self.fill_prepared(fill, Color::from(rgb));
            self.restore();
        }
    }

    pub fn fill_brush(
        &self,
        path: &Path,
        brush: Brush,
        rule: FillRule,
        pattern: Option<AlphaPattern>,
    ) {
        self.draw(path, rule, None, brush, |geometry| match pattern {
            Some(pattern) => Item::AlphaPattern(geometry, pattern),
            None => Item::Geometry(geometry),
        });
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
        // Resolve device-space bounds while the root size is still available.
        let bounds = if reads_backdrop(&items) {
            Some(Region::full(size))
        } else {
            let canvas = Canvas::new(size);
            canvas.layer_region(&items, &LayerEffect::Normal)
        };
        let bytes = retained_bytes(&items);
        (
            DisplayList {
                size,
                items: Box::new(items),
                error,
                bounds,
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
        self.draw(
            path,
            rule,
            None,
            Brush::solid(Color::WHITE),
            |mut geometry| {
                geometry.opacity = opacity;
                Item::Tile(geometry, tile.clone(), Some(uv), TileSampling::Repeat)
            },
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
        if self.record_tile(tile) {
            self.image_quad(bounds, opacity, |geometry| {
                Item::Tile(geometry, tile.clone(), None, sampling)
            });
        }
    }

    /// Composite the alpha of a retained, pixel-aligned recording with a live brush.
    pub fn mask_tile(&self, bounds: Rect, tile: &VectorTile, brush: Brush) {
        if self.record_tile(tile) {
            self.draw_box(bounds, Corners::Round(0.), brush, |geometry| {
                Item::Tile(geometry, tile.clone(), None, TileSampling::RetainedMask)
            });
        }
    }

    /// Draw a supersampled coverage tile with a color supplied at composition time.
    pub fn tint_tile(&self, bounds: Rect, tile: &VectorTile, color: Color) -> bool {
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
                |geometry| Item::Tile(geometry, tile.clone(), None, TileSampling::CachedMask4x),
            );
        }
        true
    }

    fn record_tile(&self, tile: &VectorTile) -> bool {
        if let Some(error) = &tile.list.error {
            let _ = self
                .recording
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
        let mut viewport = Path::builder();
        let mut corners = [
            Vec2::ZERO,
            Vec2::new(width, 0.),
            Vec2::new(width, height),
            Vec2::new(0., height),
        ]
        .map(|point| inverse.transform_point2(point).to_array().into())
        .into_iter();
        viewport.begin(corners.next().expect("viewport has four corners"));
        for corner in corners {
            viewport.line_to(corner);
        }
        viewport.close();

        self.save_layer(1.);
        self.fill_brush(&viewport.build(), brush, FillRule::NonZero, pattern);
        self.save_layer_with(1., LayerEffect::DestinationOut);
        // The viewport color already carries the clip's coverage.
        self.recording.borrow_mut().state.clips = Arc::default();
        self.fill(path, Color::WHITE, rule);
        self.restore();
        self.restore();
    }

    pub fn stroke(&self, path: &Path, color: Color, options: StrokeOptions) {
        if options.line_width > 0. {
            self.path(path, color, FillRule::NonZero, Some(options));
        }
    }

    pub fn stroke_brush(&self, path: &Path, brush: Brush, stroke: StrokeOptions) {
        if stroke.line_width > 0. {
            self.draw(path, FillRule::NonZero, Some(stroke), brush, Item::Geometry);
        }
    }

    fn path(&self, path: &Path, color: Color, rule: FillRule, stroke: Option<StrokeOptions>) {
        if color.is_transparent() {
            return;
        }
        self.draw(path, rule, stroke, Brush::solid(color), Item::Geometry);
    }

    pub fn rect(&self, bounds: Rect, corners: Corners, color: Color) {
        if !color.is_transparent() {
            self.rect_brush(bounds, corners, Brush::solid(color));
        }
    }

    /// Analytic coverage for gradient and solid boxes uses identical corner geometry.
    pub fn rect_brush(&self, bounds: Rect, corners: Corners, brush: Brush) {
        self.draw_box(bounds, corners, brush, Item::Geometry);
    }

    fn draw_box(
        &self,
        bounds: Rect,
        corners: Corners,
        brush: Brush,
        item: impl FnOnce(Geometry) -> Item,
    ) {
        if bounds.is_empty() {
            return;
        }
        let mut recording = self.recording.borrow_mut();
        let transform = recording.state.transform;
        let determinant = transform.matrix2.determinant();
        if !determinant.is_finite() || determinant == 0.0 || !recording.charge(6) {
            return;
        }
        let mut clips = Arc::clone(&recording.state.clips);
        let radius = match corners {
            Corners::Round(radius) | Corners::Continuous(radius) => radius,
        };
        let quad = if radius > 0.0 {
            let inverse = transform.inverse();
            let local_pixel = inverse.matrix2.x_axis.abs() + inverse.matrix2.y_axis.abs();
            Arc::make_mut(&mut clips).push(Clip {
                exclude: false,
                inverse,
                bounds,
                corners,
            });
            bounds.inflate(local_pixel.x, local_pixel.y)
        } else {
            bounds
        };
        let mesh = Arc::new(Mesh {
            vertices: [
                [quad.min.x, quad.min.y],
                [quad.max.x, quad.min.y],
                [quad.max.x, quad.max.y],
                [quad.min.x, quad.max.y],
            ]
            .into(),
            indices: vec![0, 1, 2, 2, 3, 0],
        });
        let geometry = Geometry {
            mesh,
            bounds,
            transform,
            clips,
            depth: recording.state.depth,
            normal: recording.state.normal,
            brush,
            opacity: 1.0,
        };
        recording.items.push(item(geometry));
    }

    /// Exterior-only rounded shadow. Spread and CSS blur radius are in local units.
    pub fn outer_shadow(&self, bounds: Rect, radius: f32, spread: f32, blur: f32, color: Color) {
        self.offset_shadow(bounds, radius, Vec2::ZERO, spread, blur, color);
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
        radius: f32,
        offset: Vec2,
        spread: f32,
        blur: f32,
        color: Color,
    ) {
        if bounds.is_empty() || color.is_transparent() {
            return;
        }
        let sigma = blur.max(0.) * 0.5;
        let pad = Self::shadow_padding(offset, spread, blur);
        self.material(
            bounds.inflate(pad, pad),
            Corners::Round(0.),
            Material {
                wgsl: crate::scene::materials::SHADOW,
                inputs: [
                    color.to_array(),
                    [radius, spread, sigma, 0.],
                    [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y],
                    [offset.x, offset.y, 0., 0.],
                ],
                backdrop: None,
            },
        );
    }

    /// Mirror a drawing across the top edge of the destination and fade to
    /// transparent at its bottom edge. The source can reuse a retained tile.
    pub fn reflection(&self, destination: Rect, opacity: f32, draw: impl FnOnce()) {
        if destination.is_empty() || opacity <= 0. {
            return;
        }
        let top = destination.min.y;
        self.mask(
            || {
                self.clip_rect(destination, Corners::Round(0.));
                self.transform(Affine2::from_scale_angle_translation(
                    Vec2::new(1., -1.),
                    0.,
                    Vec2::new(0., 2. * top),
                ));
                draw();
            },
            || {
                let axis = Brush::linear_axis(
                    Vec2::new(0., top),
                    Vec2::new(0., destination.max.y),
                    Affine2::IDENTITY,
                );
                let fade = Brush::linear(
                    vec![[1., 1., 1., opacity.min(1.), 0.], [1., 1., 1., 0., 1.]],
                    axis,
                    Default::default(),
                );
                self.rect_brush(destination, Corners::Round(0.), fade);
            },
        );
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
        let inner = bounds.inflate(-width, -width);
        self.save();
        if !inner.is_empty() {
            let mut recording = self.recording.borrow_mut();
            let state = &mut recording.state;
            Arc::make_mut(&mut state.clips).push(Clip {
                inverse: state.transform.inverse(),
                bounds: inner,
                corners: corners.with_radius((radius - width).max(f32::EPSILON)),
                exclude: true,
            });
        }
        self.rect(bounds, corners.with_radius(radius), color);
        self.restore();
    }

    pub fn rounded_rect(&self, shape: draw::RoundedRect) {
        if shape.bounds.is_empty() || shape.color.is_transparent() {
            return;
        }
        if let Some(width) = shape.stroke {
            self.border(
                shape.bounds.inflate(width * 0.5, width * 0.5),
                shape.radius + width * 0.5,
                width,
                shape.color,
            );
        } else {
            self.rect(shape.bounds, Corners::Round(shape.radius), shape.color);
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

    pub fn image(&self, bounds: Rect, bitmap: &Bitmap, opacity: f32) {
        self.image_sampled(bounds, bitmap, opacity, ImageSampling::Nearest);
    }

    pub fn image_sampled(
        &self,
        bounds: Rect,
        bitmap: &Bitmap,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.image_quad(bounds, opacity, |geometry| {
            Item::Image(geometry, bitmap.clone(), sampling)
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
            Item::WebVideo(geometry, Box::new(frame.clone()), id, sampling)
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
            Item::ExternalVideo(geometry, frame.clone(), sampling)
        });
    }

    pub fn image_view(
        &self,
        bounds: Rect,
        view: &wgpu::TextureView,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.image_quad(bounds, opacity, |geometry| {
            Item::Texture(geometry, Box::new(view.clone()), sampling, false)
        });
    }

    /// Sample a premultiplied texture owned by the device used to render this canvas.
    pub fn image_view_premultiplied(
        &self,
        bounds: Rect,
        view: &wgpu::TextureView,
        opacity: f32,
        sampling: ImageSampling,
    ) {
        self.image_view_clamped(bounds, bounds, view, opacity, sampling);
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
        if image.is_empty() {
            return;
        }
        self.image_quad(destination, opacity, |mut geometry| {
            // Mesh vertices define coverage. The bounds define texture UVs.
            geometry.bounds = image;
            Item::Texture(geometry, Box::new(view.clone()), sampling, true)
        });
    }

    fn image_quad(&self, bounds: Rect, opacity: f32, item: impl FnOnce(Geometry) -> Item) {
        if !bounds.is_empty() && opacity > 0. {
            self.draw(
                &draw::rounded_rect(bounds, 0.),
                FillRule::NonZero,
                None,
                Brush::solid(Color::WHITE),
                |mut geometry| {
                    geometry.opacity = opacity.clamp(0., 1.);
                    item(geometry)
                },
            );
        }
    }

    pub fn material(&self, bounds: Rect, corners: Corners, material: Material<'static>) {
        self.draw_box(bounds, corners, Brush::solid(Color::WHITE), |geometry| {
            Item::Material(geometry, material)
        });
    }

    pub fn mesh(&self, mesh: impl Into<Arc<Mesh>>, brush: Brush, pattern: Option<AlphaPattern>) {
        let mut recording = self.recording.borrow_mut();
        let state = &recording.state;
        let geometry = flat_geometry(
            mesh.into(),
            brush,
            state.transform,
            Arc::clone(&state.clips),
        );
        recording.items.push(match pattern {
            Some(pattern) => Item::AlphaPattern(geometry, pattern),
            None => Item::Geometry(geometry),
        });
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
        let mesh = draw::tessellate_path(path, stroke, rule, PATH_TOLERANCE_PX / scale, &mut work);
        if let Some(remaining) = &mut recording.work {
            *remaining -= limit - work;
        }
        match mesh {
            Ok(mesh) if mesh.indices.is_empty() => {}
            Ok(mesh) => {
                let mut geometry = flat_geometry(
                    mesh.into(),
                    brush,
                    transform,
                    Arc::clone(&recording.state.clips),
                );
                geometry.depth = recording.state.depth;
                geometry.normal = recording.state.normal;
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

    /// Render multiple recorded canvases in order within one GPU pass.
    pub fn render_composite(
        size: [u32; 2],
        canvases: &[&Canvas],
        renderer: &mut GpuRenderer,
        target: &wgpu::TextureView,
        clear: Color,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let recorded: Vec<_> = canvases
            .iter()
            .map(|canvas| canvas.recorded())
            .collect::<Result<_, _>>()?;
        let slices: Vec<&[Item]> = recorded
            .iter()
            .map(|entry| entry.items.as_slice())
            .collect();
        renderer.render_slices(size, &slices, target, gpu_color(clear))
    }

    /// The coverage of a transparent recording in device coordinates.
    /// Backdrop-dependent recordings keep their original sampling domain.
    pub fn content_region(&self) -> Result<Option<Region>, String> {
        let recording = self.recorded()?;
        if reads_backdrop(&recording.items) {
            return Ok(Some(Region::full(self.size)));
        }
        Ok(self.layer_region(&recording.items, &LayerEffect::Normal))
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

    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba(&self, clear: Color) -> Result<Vec<u8>, String> {
        self.readback(clear, None)?.into_pixels()
    }

    /// Read an RGBA frame with straight alpha.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_straight_rgba(&self, clear: Color) -> Result<Vec<u8>, String> {
        self.readback(clear, None)?.into_straight_pixels()
    }

    /// Whether the recording will change its result when drawn over a native frame.
    pub fn reads_backdrop(&self) -> bool {
        reads_backdrop(&self.recording.borrow().items)
    }

    /// Composite over tightly packed premultiplied RGBA pixels in Ika color order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba_with_backdrop(&self, pixels: &[u8]) -> Result<Vec<u8>, String> {
        self.readback(Color::TRANSPARENT, Some(pixels))?
            .into_pixels()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn readback(
        &self,
        clear: Color,
        background: Option<&[u8]>,
    ) -> Result<crate::RgbaReadback, String> {
        crate::scene::headless::copy_with_background(
            self.size,
            &self.recorded()?.items,
            gpu_color(clear),
            background,
        )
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

pub fn flat_geometry(
    mesh: Arc<Mesh>,
    brush: Brush,
    transform: Affine2,
    clips: Arc<Vec<Clip>>,
) -> Geometry {
    Geometry {
        bounds: mesh_bounds(&mesh),
        mesh,
        depth: None,
        normal: None,
        transform,
        clips,
        brush,
        opacity: 1.,
    }
}

fn mesh_bounds(mesh: &Mesh) -> Rect {
    Rect::from_points(mesh.vertices.iter().copied().map(ika_2d::Point::from))
}

fn gpu_color(color: Color) -> wgpu::Color {
    let [r, g, b, a] = color.premultiply().to_array().map(f64::from);
    wgpu::Color { r, g, b, a }
}
