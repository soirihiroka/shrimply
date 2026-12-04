use ika_2d::{Corners, Mesh, Rect, box_contains};
use panko::{Affine2, Color, LayerBlendMode, Vec2};
use std::sync::Arc;

#[derive(Clone)]
pub struct Clip {
    pub inverse: Affine2,
    pub bounds: Rect,
    pub corners: Corners,
}

impl Clip {
    pub fn contains(&self, point: Vec2) -> bool {
        let local = self.inverse.transform_point2(point);
        box_contains(self.bounds, self.corners, local.to_array())
    }
}

pub struct Brush {
    pub stops: Vec<[f32; 5]>,
    pub axis: [f32; 3],
}

impl Brush {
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
        let t = point.x * self.axis[0] + point.y * self.axis[1] + self.axis[2];
        let upper = self.stops.partition_point(|stop| stop[4] <= t);
        let a = self.stops[upper.saturating_sub(1)];
        let b = self.stops[upper.min(self.stops.len() - 1)];
        if a[4] < b[4] {
            a[3] + (b[3] - a[3]) * ((t - a[4]) / (b[4] - a[4])).clamp(0., 1.)
        } else {
            a[3]
        }
    }
}

#[derive(Clone, Copy)]
pub struct Region {
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

/// Tessellated 2D geometry with optional depth and lighting.
pub struct Geometry {
    pub mesh: Mesh,
    pub depth: Option<[f32; 3]>,
    pub normal: Option<[f32; 3]>,
    pub transform: Affine2,
    pub clips: Arc<Vec<Clip>>,
    pub brush: Brush,
    pub opacity: f32,
    pub bounds: Rect,
}

/// Camera-space vertex positions matching the mesh vertex order.
pub struct Projection<'a> {
    pub positions: &'a [[f32; 3]],
    pub zoom: f32,
    pub weight_z: f32,
    pub clip_depth: [f32; 2],
}

pub enum Image<'a> {
    Bitmap {
        /// Unique to these pixels and dimensions for the renderer’s lifetime.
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
#[derive(Clone, Copy)]
pub struct Material<'a> {
    pub wgsl: &'a str,
    pub inputs: [[f32; 4]; 4],
    pub backdrop: bool,
}

/// A filter or blend applied once to the resolved contents of a 2D layer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LayerEffect {
    #[default]
    Normal,
    Blend(LayerBlendMode),
    Add,
    DestinationOut,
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
    pub(crate) fn is_normal(self) -> bool {
        matches!(
            self,
            Self::Normal
                | Self::Blend(
                    LayerBlendMode::PassThrough | LayerBlendMode::Normal | LayerBlendMode::Dissolve
                )
        )
    }
}

/// Allows an application to keep metadata on its retained tree without copying it.
pub trait DrawCommand: Sized {
    fn draw_command(&self) -> Command<'_, Self>;

    /// Whether this command or any nested command samples its layer's backdrop.
    fn reads_backdrop(&self) -> bool {
        match self.draw_command() {
            Command::Material { material, .. } => material.backdrop,
            Command::Layer {
                commands, effect, ..
            } => effect.is_normal() && commands.iter().any(Self::reads_backdrop),
            Command::Replay(commands) => commands.iter().any(Self::reads_backdrop),
            Command::Draw { .. } => false,
        }
    }
}

pub enum Command<'a, C> {
    Draw {
        geometry: &'a Geometry,
        projection: Option<Projection<'a>>,
        image: Option<Image<'a>>,
    },
    Material {
        geometry: &'a Geometry,
        material: Material<'a>,
    },
    Layer {
        depth: bool,
        commands: &'a [C],
        opacity: f32,
        region: Region,
        effect: LayerEffect,
    },
    Replay(&'a [C]),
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
