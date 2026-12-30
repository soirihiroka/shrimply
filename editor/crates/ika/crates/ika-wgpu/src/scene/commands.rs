use ika_2d::{Corners, Mesh, Rect, box_contains};
pub use ika_compositing::{Region, RetainedLayers};
use panko::{Affine2, Color, LayerBlendMode, Vec2, Vec3};
use std::sync::Arc;

#[derive(Clone, PartialEq)]
pub struct Clip {
    pub inverse: Affine2,
    pub bounds: Rect,
    pub corners: Corners,
    pub exclude: bool,
}

impl Clip {
    /// Cut out the inset first, then clip the exterior if the mesh needs rounding.
    pub fn box_clips(
        parent: &[Self],
        inverse: Affine2,
        bounds: Rect,
        corners: Corners,
        hole: Option<(Rect, Corners)>,
    ) -> Arc<Vec<Self>> {
        let mut clips = Vec::with_capacity(
            parent.len() + usize::from(hole.is_some()) + usize::from(corners.radius() > 0.),
        );
        clips.extend_from_slice(parent);
        if let Some((bounds, corners)) = hole {
            clips.push(Self {
                inverse,
                bounds,
                corners,
                exclude: true,
            });
        }
        if corners.radius() > 0. {
            clips.push(Self {
                inverse,
                bounds,
                corners,
                exclude: false,
            });
        }
        Arc::new(clips)
    }

    pub fn contains(&self, point: Vec2) -> bool {
        let local = self.inverse.transform_point2(point);
        box_contains(self.bounds, self.corners, local.to_array()) != self.exclude
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
#[repr(u32)]
pub enum Spread {
    #[default]
    Pad,
    Reflect,
    Repeat,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Gradient {
    Linear([f32; 3]),
    Radial { inverse: Affine2, focus: Vec2 },
}

#[derive(Clone, PartialEq)]
pub enum BrushStops {
    Solid([f32; 5]),
    Gradient(Vec<[f32; 5]>),
}

impl BrushStops {
    fn capacity_bytes(&self) -> usize {
        match self {
            Self::Solid(_) => 0,
            Self::Gradient(stops) => stops.capacity() * size_of::<[f32; 5]>(),
        }
    }
}

impl std::ops::Deref for BrushStops {
    type Target = [[f32; 5]];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Solid(stop) => std::slice::from_ref(stop),
            Self::Gradient(stops) => stops,
        }
    }
}

impl std::ops::DerefMut for BrushStops {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Solid(stop) => std::slice::from_mut(stop),
            Self::Gradient(stops) => stops,
        }
    }
}

impl<'a> IntoIterator for &'a BrushStops {
    type Item = &'a [f32; 5];
    type IntoIter = std::slice::Iter<'a, [f32; 5]>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut BrushStops {
    type Item = &'a mut [f32; 5];
    type IntoIter = std::slice::IterMut<'a, [f32; 5]>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[derive(Clone, PartialEq)]
pub struct Brush {
    pub stops: BrushStops,
    pub(super) gradient: Gradient,
    pub(super) spread: Spread,
}

impl Brush {
    pub fn transformed(&self, transform: Affine2) -> Self {
        let gradient = match self.gradient {
            Gradient::Linear([x, y, offset]) => {
                let axis = Vec2::new(x, y);
                Gradient::Linear([
                    transform.matrix2.x_axis.dot(axis),
                    transform.matrix2.y_axis.dot(axis),
                    offset + transform.translation.dot(axis),
                ])
            }
            Gradient::Radial { inverse, focus } => Gradient::Radial {
                inverse: inverse * transform,
                focus,
            },
        };
        Self {
            stops: self.stops.clone(),
            gradient,
            spread: self.spread,
        }
    }

    pub fn solid(color: Color) -> Self {
        let [r, g, b, a] = color.to_array();
        Self {
            stops: BrushStops::Solid([r, g, b, a, 0.]),
            gradient: Gradient::Linear([0.; 3]),
            spread: Spread::Pad,
        }
    }

    pub fn linear(stops: Vec<[f32; 5]>, axis: [f32; 3], spread: Spread) -> Self {
        Self {
            stops: BrushStops::Gradient(stops),
            gradient: Gradient::Linear(axis),
            spread,
        }
    }

    pub fn radial(stops: Vec<[f32; 5]>, inverse: Affine2, focus: Vec2, spread: Spread) -> Self {
        let focus = panko::math::gradient::radial_focus(focus);
        Self {
            stops: BrushStops::Gradient(stops),
            gradient: Gradient::Radial { inverse, focus },
            spread,
        }
    }

    pub fn linear_axis(start: Vec2, end: Vec2, inverse: Affine2) -> [f32; 3] {
        let direction = end - start;
        let direction = direction
            .try_normalize()
            .map_or(Vec2::ZERO, |unit| unit / direction.length());
        [
            inverse.matrix2.x_axis.dot(direction),
            inverse.matrix2.y_axis.dot(direction),
            (inverse.translation - start).dot(direction),
        ]
    }

    pub fn alpha(&self, point: Vec2) -> f32 {
        let (a, b, t) = self.stops_at(point);
        a[3] + (b[3] - a[3]) * t
    }

    pub(crate) fn luminance(&self, point: Vec2) -> f32 {
        let (a, b, t) = self.stops_at(point);
        let rgb = |index: usize| a[index] + (b[index] - a[index]) * t;
        rgb(0) * 0.2126 + rgb(1) * 0.7152 + rgb(2) * 0.0722
    }

    fn stops_at(&self, point: Vec2) -> (&[f32; 5], &[f32; 5], f32) {
        let t = match self.gradient {
            Gradient::Linear([x, y, offset]) => point.x * x + point.y * y + offset,
            Gradient::Radial { inverse, focus } => {
                panko::math::gradient::radial_offset(inverse.transform_point2(point), focus)
            }
        };
        let t = match self.spread {
            Spread::Pad => t,
            Spread::Reflect => 1. - (2. * (0.5 * t - (0.5 * t).floor()) - 1.).abs(),
            Spread::Repeat => t - t.floor(),
        };
        let upper = self.stops.partition_point(|stop| stop[4] <= t);
        let a = &self.stops[upper.saturating_sub(1)];
        let b = &self.stops[upper.min(self.stops.len() - 1)];
        let fraction = if a[4] < b[4] {
            ((t - a[4]) / (b[4] - a[4])).clamp(0., 1.)
        } else {
            0.
        };
        (a, b, fraction)
    }
}

/// Tessellated 2D geometry with optional depth and lighting.
#[derive(Clone)]
pub struct Geometry {
    pub mesh: Arc<Mesh>,
    pub outline: Option<Box<crate::canvas::PreparedFill>>,
    pub depth: Option<[f32; 3]>,
    pub normal: Option<[f32; 3]>,
    pub transform: Affine2,
    pub clips: Arc<Vec<Clip>>,
    pub brush: Brush,
    pub opacity: f32,
    pub bounds: Rect,
}

impl Geometry {
    pub fn visible_local(&self, point: Vec2) -> Option<Vec2> {
        if self.clips.iter().any(|clip| !clip.contains(point)) {
            return None;
        }
        let local = self.transform.inverse().transform_point2(point);
        (self.brush.alpha(local) * self.opacity > 0.).then_some(local)
    }

    pub fn bitmap_pixel(&self, local: Vec2, size: [u32; 2], pixels: &[u8]) -> Option<[u8; 4]> {
        let index = self.bitmap_index(local, size)?;
        pixels.as_chunks::<4>().0.get(index).copied()
    }

    pub(crate) fn bitmap_index(&self, local: Vec2, [width, height]: [u32; 2]) -> Option<usize> {
        let x = (local.x - self.bounds.min.x) / self.bounds.width() * width as f32;
        let y = (local.y - self.bounds.min.y) / self.bounds.height() * height as f32;
        (x >= 0. && y >= 0. && x < width as f32 && y < height as f32)
            .then(|| y as usize * width as usize + x as usize)
    }

    pub fn mesh_contains(&self, point: Vec2, local: Vec2, tolerance: f32) -> bool {
        if let Some(fill) = &self.outline {
            let mut winding = 0i32;
            let tol_sq = tolerance * tolerance;
            for &[ax, ay, bx, by] in fill.edges.iter() {
                if (ay > local.y) != (by > local.y)
                    && ax + (local.y - ay) * (bx - ax) / (by - ay) > local.x
                {
                    winding += if by > ay { 1 } else { -1 };
                }
                if tolerance > 0. {
                    let a = self.transform.transform_point2(Vec2::new(ax, ay));
                    let b = self.transform.transform_point2(Vec2::new(bx, by));
                    let edge = b - a;
                    let len_sq = edge.length_squared();
                    let t = if len_sq > 0. {
                        ((point - a).dot(edge) / len_sq).clamp(0., 1.)
                    } else {
                        0.
                    };
                    if point.distance_squared(a + t * edge) <= tol_sq {
                        return true;
                    }
                }
            }
            return if fill.even_odd {
                winding % 2 != 0
            } else {
                winding != 0
            };
        }
        for triangle in self.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] =
                triangle.map(|index| Vec2::from_array(self.mesh.vertices[index as usize]));
            if (b - a).perp_dot(c - a) == 0. {
                continue;
            }
            let sides = [(a, b), (b, c), (c, a)];
            let cross = sides.map(|(a, b)| (b - a).perp_dot(local - a));
            if cross.iter().all(|v| *v >= 0.) || cross.iter().all(|v| *v <= 0.) {
                return true;
            }
            if tolerance > 0.
                && sides.into_iter().any(|(a, b)| {
                    let a = self.transform.transform_point2(a);
                    let b = self.transform.transform_point2(b);
                    let edge = b - a;
                    let t = ((point - a).dot(edge) / edge.length_squared()).clamp(0., 1.);
                    point.distance_squared(a + t * edge) <= tolerance * tolerance
                })
            {
                return true;
            }
        }
        false
    }

    pub fn retained_bytes(&self) -> usize {
        self.outline
            .as_ref()
            .map_or(0, |fill| fill.retained_bytes())
            + ika_2d::mesh_bytes(&self.mesh)
            + self.brush.stops.capacity_bytes()
            + self.clips.capacity() * size_of::<Clip>()
    }

    pub fn supports_retained_stroke(&self) -> bool {
        self.depth.is_some()
            && self.normal.is_none()
            && self.opacity == 1.
            && matches!(&*self.brush.stops, [[_, _, _, 1., _]])
            && self
                .clips
                .iter()
                .all(|clip| clip.corners.fitted_radius(clip.bounds) == 0.)
    }
}

/// Camera-space vertex positions matching the mesh vertex order.
pub struct Projection<'a> {
    pub positions: &'a [[f32; 3]],
    pub normals: &'a [[f32; 3]],
    pub zoom: f32,
    pub weight: [f32; 2],
    pub clip_depth: [f32; 2],
}

pub struct MeshShader<'a> {
    pub source: &'a str,
    pub words: &'a [u32],
}

pub struct MeshGenerator<'a> {
    pub counts: [u32; 2],
    pub vertices: MeshShader<'a>,
    pub triangles: MeshShader<'a>,
}

pub struct MeshTexture<'a, C = crate::canvas::Operation> {
    pub revision: u64,
    pub size: [u32; 2],
    pub pixels: MeshPixels<'a, C>,
}

impl<'a, C> From<&'a crate::canvas::Bitmap> for MeshTexture<'a, C> {
    fn from(bitmap: &'a crate::canvas::Bitmap) -> Self {
        Self {
            revision: bitmap.revision(),
            size: bitmap.size(),
            pixels: MeshPixels::Bitmap(bitmap),
        }
    }
}

pub enum MeshPixels<'a, C = crate::canvas::Operation> {
    Srgb8(&'a [u8]),
    Bitmap(&'a crate::canvas::Bitmap),
    Linear16(&'a [u8]),
    /// GPU-direct 2D scene commands rendered to a mipmapped linear texture.
    Scene {
        commands: &'a [C],
        background: [f32; 4],
    },
}

/// A diffuse surface with optional base-color texture. Colors are linear RGBA.
#[derive(Default)]
pub struct MeshSurface {
    pub colors: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    pub atlas: [f32; 4],
    pub wrap: [u32; 2],
    pub alpha_cutoff: Option<f32>,
    pub nearest: bool,
    pub ray_triplanar: Option<[f32; 2]>,
    pub ray_grain: Option<[f32; 2]>,
    pub ray_pbr: bool,
    pub ray_subsurface: f32,
    pub ray_ior: f32,
    pub ray_transmission: f32,
    pub lit: bool,
    pub texture: Option<crate::canvas::Bitmap>,
}

pub struct ProgrammableMesh<'a, C = crate::canvas::Operation> {
    pub surface: Option<&'a MeshSurface>,
    pub projection: Projection<'a>,
    pub indices: &'a [u32],
    pub instances: &'a [[[f32; 4]; 3]],
    pub tints: &'a [u32],
    pub camera: [[f32; 4]; 3],
    /// Set when the fragment shader (or default shaded fill) always outputs full opacity.
    pub opaque: bool,
    pub vertex: Option<MeshShader<'a>>,
    pub fragment: Option<MeshShader<'a>>,
    pub textures: Vec<MeshTexture<'a, C>>,
    pub generator: Option<MeshGenerator<'a>>,
}

/// A retained orthographic polyline with round joins and caps. Camera rows
/// map positions relative to the first point to local x, y and normalized depth.
pub struct Stroke<'a> {
    pub gradient: [f32; 2],
    pub points: &'a Arc<Vec<[f64; 3]>>,
    pub camera: [[f32; 4]; 3],
    pub width: f32,
}

impl Stroke<'_> {
    pub const VERTICES_PER_POINT: u32 = 12;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImageSampling {
    #[default]
    Nearest,
    Linear,
    Trilinear,
    Bicubic,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TileSampling {
    /// A device-aligned immutable display list, composed premultiplied at 1:1.
    Retained,
    /// Device-aligned coverage. Apply the destination brush to the cached alpha.
    RetainedMask,
    /// Immutable premultiplied display list, linearly sampled when scaled.
    RetainedLinear,
    Repeat,
    /// Cached 1x coverage mask sampled linearly for high-DPI displays.
    CachedMask,
    CachedMask4x,
}

impl TileSampling {
    pub(crate) const CACHE_PIXEL_LIMIT: usize = 256 * 1024;
    pub(crate) const FRAME_PIXEL_LIMIT: usize = 16 * 1024 * 1024;

    pub(crate) fn is_retained(self) -> bool {
        matches!(
            self,
            Self::Retained | Self::RetainedMask | Self::RetainedLinear
        )
    }

    pub const fn scale(self) -> u32 {
        match self {
            Self::Retained
            | Self::RetainedMask
            | Self::RetainedLinear
            | Self::Repeat
            | Self::CachedMask => 1,
            Self::CachedMask4x => 4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GlyphBlend {
    Normal,
    PlusDarker,
    Prominent,
    /// Smooth with the actual ink. An opaque solid fill, when known,
    /// supplies the RGB bytes for half-precision source-over.
    Tinted(Option<u32>),
}

pub enum Image<'a> {
    Bitmap {
        uvs: Option<&'a [[f32; 2]]>,
        /// Unique to these pixels and dimensions for the renderer’s lifetime.
        revision: u64,
        size: [u32; 2],
        pixels: &'a [u8],
        sampling: ImageSampling,
        premultiplied: bool,
    },
    /// Already initialized RGBA on the renderer's own WebGPU device.
    Texture {
        view: &'a wgpu::TextureView,
        sampling: ImageSampling,
        premultiplied: bool,
    },
    /// A texture imported on this renderer's device for the current submission.
    Input(u64),
    #[cfg(target_arch = "wasm32")]
    ExternalVideo(&'a wgpu::ExternalTexture, ImageSampling),
    #[cfg(target_arch = "wasm32")]
    WebVideo {
        frame: &'a wgpu::ExternalImageSource,
        id: u32,
        sampling: ImageSampling,
    },
    GlyphMask {
        blend: GlyphBlend,
        revision: u64,
        size: [u32; 2],
        pixels: &'a [u8],
    },
    /// Repeated single-byte alpha coverage tinted by the geometry's normal brush.
    AlphaPattern {
        revision: u64,
        size: [u32; 2],
        pixels: &'a [u8],
        /// Maps local vertices to normalized texture coordinates.
        uv: Affine2,
    },
    Shader {
        /// Unique to this shader and its sampled inputs within the frame.
        identity: usize,
        shader: Shader<'a>,
    },
}

pub struct Shader<'a> {
    pub wgsl: &'a str,
    pub inputs: &'a [f32],
    pub size: [u32; 2],
    pub groups: [u32; 2],
}

/// A WGSL surface function. See [`super::materials`] for its inputs and compositing rules.
#[derive(Clone, Copy, PartialEq)]
pub struct Material<'a> {
    pub wgsl: &'a str,
    pub inputs: [[f32; 4]; 4],
    pub backdrop: Option<Backdrop>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Backdrop {
    Raw,
    /// Gaussian standard deviation and maximum sample displacement in device pixels.
    Gaussian {
        sigma: f32,
        displacement: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Composite {
    Over,
    In,
    Out,
    Atop,
    Xor,
    Arithmetic([f32; 4]),
}

/// Immutable samples shared by prepared 2D layer effects.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerValues {
    pub(crate) key: std::sync::Arc<str>,
    pub(crate) samples: std::sync::Arc<[f32]>,
}

impl LayerValues {
    pub fn new(samples: impl Into<std::sync::Arc<[f32]>>) -> Self {
        let samples = samples.into();
        let key = shrimply_resource_pipeline::fingerprint::digest(bytemuck::cast_slice(&samples));
        Self::with_key(key, samples)
    }

    pub fn with_key(
        key: impl Into<std::sync::Arc<str>>,
        samples: impl Into<std::sync::Arc<[f32]>>,
    ) -> Self {
        Self {
            key: key.into(),
            samples: samples.into(),
        }
    }
}

/// Light position and direction in the layer's local coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightSource {
    Distant(Vec3),
    Point(Vec3),
    Spot {
        position: Vec3,
        direction: Vec3,
        exponent: f32,
        cone_cosine: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerLight {
    pub source: LightSource,
    pub color: Color,
    pub surface_scale: f32,
    pub strength: f32,
    pub specular_exponent: Option<f32>,
    pub linear: bool,
}

/// A filter or blend applied once to the resolved contents of a 2D layer.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LayerEffect {
    #[default]
    Normal,
    Pixel(ika_compositing::PixelEffect),
    Compute(Arc<ika_compositing::compute::Filter>),
    Blend(LayerBlendMode),
    BlendLinear(LayerBlendMode),
    Composite {
        operation: Composite,
        linear: bool,
    },
    Add,
    DestinationOut,
    AlphaThreshold {
        lower: f32,
        upper: f32,
    },
    Displace {
        amplitude: Vec2,
        frequency: Vec2,
    },
    /// Displace this layer using channel values from the destination.
    DisplacementMap {
        axes: [Vec2; 2],
        channels: [u8; 2],
        linear: bool,
    },
    /// One pass of a separable channel-wise minimum or maximum.
    Morphology {
        step: Vec2,
        radius: u32,
        erode: bool,
    },
    /// Remap the four straight RGBA channels using functions and shared table samples.
    ComponentTransfer {
        channels: [[f32; 4]; 4],
        values: LayerValues,
        linear: bool,
    },
    /// Shade the resolved layer's alpha channel as a height field.
    Lighting {
        light: LayerLight,
        to_local: Affine2,
    },
    /// Generate multichannel gradient noise in the layer's local space.
    Turbulence {
        to_local: Affine2,
        frequency: Vec2,
        tile: Option<Rect>,
        octaves: u32,
        fractal: bool,
        linear: bool,
        lattice: LayerValues,
    },
    /// Keep the destination through the resolved layer’s alpha or luminance.
    Mask {
        luminance: bool,
        invert: bool,
    },
    /// Apply a four-row RGBA transform to the resolved straight color.
    ColorMatrix {
        rows: [[f32; 5]; 4],
        linear: bool,
    },
    /// Move the resolved layer by a device-space vector, clearing newly exposed pixels.
    Offset(Vec2),
    /// Signed normalized edge stretch, positive at the left and top.
    /// Each axis stretches inside its own normalized interval, preserving frozen panes.
    Stretch {
        amount: Vec2,
        origin: Vec2,
        extent: Vec2,
    },
    /// Gaussian sampling along the resolved layer's device-space direction.
    DirectionalBlur {
        sigma: Vec2,
        linear: bool,
    },
    Hsv {
        hue_turns: f32,
        saturation: f32,
        value: f32,
    },
    Outline {
        sigma: f32,
        alpha_gain: f32,
        color: Color,
    },
    /// One axis of a separable Gaussian over a premultiplied layer.
    Blur {
        sigma: f32,
        horizontal: bool,
    },
}

impl LayerEffect {
    pub(crate) fn is_filter(&self) -> bool {
        matches!(self, Self::Pixel(_) | Self::Compute(_))
    }

    pub(crate) fn is_normal(&self) -> bool {
        matches!(
            self,
            Self::Normal | Self::Blend(LayerBlendMode::PassThrough | LayerBlendMode::Normal)
        )
    }

    pub(crate) fn uses_parent(&self) -> bool {
        matches!(
            self,
            Self::Blend(_)
                | Self::BlendLinear(_)
                | Self::Composite { .. }
                | Self::DisplacementMap { .. }
        ) && !self.is_normal()
    }
}

/// Allows an application to keep metadata on its retained tree without copying it.
pub trait DrawCommand: Sized {
    fn draw_command(&self) -> Command<'_, Self>;

    /// Whether this command or any nested command samples its layer's backdrop.
    fn reads_backdrop(&self) -> bool {
        match self.draw_command() {
            Command::Material { material, .. } => material.backdrop.is_some(),
            Command::Layer {
                commands, effect, ..
            } => {
                (effect.is_normal() || effect.is_filter())
                    && commands.iter().any(Self::reads_backdrop)
            }
            Command::Replay(commands) | Command::Transform { commands, .. } => {
                commands.iter().any(Self::reads_backdrop)
            }
            Command::Canvas(list) => list.reads_backdrop(),
            #[cfg(not(target_arch = "wasm32"))]
            Command::Raytrace { .. } => false,
            Command::Draw { .. }
            | Command::Discs { .. }
            | Command::Mesh { .. }
            | Command::Stroke { .. }
            | Command::Tile { .. } => false,
        }
    }
}

pub enum Command<'a, C> {
    Canvas(&'a crate::canvas::DisplayList),
    #[cfg(not(target_arch = "wasm32"))]
    Raytrace {
        geometry: &'a Geometry,
        plan: &'a std::sync::Arc<crate::raytrace::Plan>,
        textures: Vec<MeshTexture<'a, C>>,
    },
    Draw {
        geometry: &'a Geometry,
        projection: Option<Projection<'a>>,
        image: Option<Image<'a>>,
    },
    /// Flat, individually colored circles in painter order, sharing one transform and clip stack.
    Discs {
        geometry: &'a Geometry,
        discs: &'a [ika_2d::Disc],
    },
    Mesh {
        geometry: &'a Geometry,
        mesh: ProgrammableMesh<'a, C>,
    },
    /// Draw a continuous stroke with a single opaque color within a depth layer.
    Stroke {
        geometry: &'a Geometry,
        stroke: Stroke<'a>,
    },
    Tile {
        geometry: &'a Geometry,
        commands: &'a [C],
        size: [u32; 2],
        identity: u64,
        /// Earlier revision whose same-size backing can be repainted.
        replaces: Option<u64>,
        uv: Option<Affine2>,
        sampling: TileSampling,
    },
    Material {
        geometry: &'a Geometry,
        material: Material<'a>,
        values: Option<&'a LayerValues>,
    },
    Layer {
        depth: bool,
        commands: &'a [C],
        opacity: f32,
        region: Region,
        effect: LayerEffect,
    },
    Replay(&'a [C]),
    Transform {
        transform: Affine2,
        clip: Option<Clip>,
        commands: &'a [C],
    },
}

impl DrawCommand for Geometry {
    fn draw_command(&self) -> Command<'_, Self> {
        Command::Draw {
            geometry: self,
            projection: None,
            image: None,
        }
    }
}
