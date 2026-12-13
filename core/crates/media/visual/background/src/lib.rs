use hashbrown::HashSet;
use panko::Vec2;
use serde::{Deserialize, Serialize};
use shrimply_property_model::{
    Color,
    timeline_value::{
        KeyframeSpan, TimelineBool, TimelineStepVariant, TimelineValue, TimelineVisitor,
        TimelineVisitorMut, VisitTimelines, deserialize_timeline_value, impl_visit_timelines,
    },
};

pub const DEFAULT_GRID_SPACING: f32 = 64.0;
pub const DEFAULT_GRID_LINE_WIDTH: f32 = 2.0;
pub const DEFAULT_CENTERED_LINE_COUNT: u32 = 96;
pub const DEFAULT_CENTERED_LINE_WIDTH: f32 = 3.0;
pub const DEFAULT_CENTERED_LINE_LENGTH: f32 = 512.0;
pub const DEFAULT_CENTERED_LINE_OFFSET: f32 = 128.0;
pub const DEFAULT_CENTERED_LINE_OFFSET_RANDOMNESS: f32 = 64.0;
pub const DEFAULT_CENTERED_LINE_FADE_LENGTH: f32 = 192.0;
pub const DEFAULT_PERLIN_SCALE: f32 = 256.0;
pub const DEFAULT_CHECKER_SIZE: f32 = 64.0;
pub const DEFAULT_VORONOI_SIZE: f32 = 96.0;

macro_rules! step_enum {
    (pub enum $name:ident { $( $(#[$attr:meta])* $var:ident ($key:expr, $label:expr) ),+ $(,)? } default = $def:ident) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $( $(#[$attr])* $var ),+
        }
        shrimply_property_model::timeline_value::timeline_step_type!(
            $name,
            $name::$def,
            &[$(TimelineStepVariant { value: $name::$var, key: $key, label: $label, icon: None }),+]
        );
    };
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Background {
    #[serde(default)]
    pub generator: BackgroundGenerator,
}

impl_visit_timelines!(Background, fields: [generator]);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, strum::Display, strum::EnumIter)]
pub enum BackgroundKind {
    #[default]
    #[strum(to_string = "Solid Color")]
    SolidColor,
    #[strum(to_string = "Color / Gradient")]
    ColorGradient,
    Grid,
    #[strum(to_string = "White Noise")]
    WhiteNoise,
    #[strum(to_string = "Perlin Noise")]
    PerlinNoise,
    #[strum(to_string = "Centered Lines")]
    CenteredLines,
    Rainbow,
    Checkerboard,
    Voronoi,
    #[strum(to_string = "Test Pattern")]
    TestPattern,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum BackgroundGenerator {
    SolidColor(Box<SolidColor>),
    ColorGradient(Box<ColorGradient>),
    Grid(Box<Grid>),
    WhiteNoise(Box<WhiteNoise>),
    PerlinNoise(Box<PerlinNoise>),
    CenteredLines(Box<CenteredLines>),
    Rainbow(Box<Rainbow>),
    Checkerboard(Box<Checkerboard>),
    Voronoi(Box<Voronoi>),
    TestPattern,
}

impl Default for BackgroundGenerator {
    fn default() -> Self {
        Self::SolidColor(Box::default())
    }
}

macro_rules! dispatch_background {
    ($($var:ident),+ $(,)?) => {
        impl BackgroundKind {
            pub fn generator(self) -> BackgroundGenerator {
                match self {
                    $(Self::$var => BackgroundGenerator::$var(Box::default()),)+
                    Self::TestPattern => BackgroundGenerator::TestPattern,
                }
            }
        }

        impl BackgroundGenerator {
            pub fn kind(&self) -> BackgroundKind {
                match self {
                    $(Self::$var(_) => BackgroundKind::$var,)+
                    Self::TestPattern => BackgroundKind::TestPattern,
                }
            }
        }

        impl VisitTimelines for BackgroundGenerator {
            fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
                match self {
                    $(Self::$var(inner) => inner.visit_timelines(v),)+
                    Self::TestPattern => {}
                }
            }
            fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
                match self {
                    $(Self::$var(inner) => inner.visit_timelines_mut(v),)+
                    Self::TestPattern => {}
                }
            }
        }
    };
}

dispatch_background!(
    SolidColor,
    ColorGradient,
    Grid,
    WhiteNoise,
    PerlinNoise,
    CenteredLines,
    Rainbow,
    Checkerboard,
    Voronoi,
);

impl BackgroundGenerator {
    pub fn number(&self, id: uuid::Uuid) -> Option<&TimelineValue<f32>> {
        self.timeline(id)
    }
    pub fn number_mut(&mut self, id: uuid::Uuid) -> Option<&mut TimelineValue<f32>> {
        self.timeline_mut(id)
    }
    pub fn number2(&self, id: uuid::Uuid) -> Option<&TimelineValue<Vec2>> {
        self.timeline(id)
    }
    pub fn number2_mut(&mut self, id: uuid::Uuid) -> Option<&mut TimelineValue<Vec2>> {
        self.timeline_mut(id)
    }
    pub fn color(&self, id: uuid::Uuid) -> Option<&TimelineValue<Color<u8>>> {
        self.timeline(id)
    }
    pub fn color_mut(&mut self, id: uuid::Uuid) -> Option<&mut TimelineValue<Color<u8>>> {
        self.timeline_mut(id)
    }
    pub fn integer(&self, id: uuid::Uuid) -> Option<&TimelineValue<u32>> {
        self.timeline(id)
    }
    pub fn integer_mut(&mut self, id: uuid::Uuid) -> Option<&mut TimelineValue<u32>> {
        self.timeline_mut(id)
    }
    pub fn boolean(&self, id: uuid::Uuid) -> Option<&TimelineValue<TimelineBool>> {
        self.timeline(id)
    }
    pub fn boolean_mut(&mut self, id: uuid::Uuid) -> Option<&mut TimelineValue<TimelineBool>> {
        self.timeline_mut(id)
    }
    pub fn ensure_ids(&mut self, seen: &mut HashSet<uuid::Uuid>) {
        VisitTimelines::ensure_ids(self, seen);
    }
    pub fn keyframe_span(&self) -> KeyframeSpan {
        VisitTimelines::keyframe_span(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolidColor {
    pub color: TimelineValue<Color<u8>>,
}

impl Default for SolidColor {
    fn default() -> Self {
        Self {
            color: TimelineValue::new_const(Color::<u8>::BLACK),
        }
    }
}

impl_visit_timelines!(SolidColor, fields: [color]);

step_enum!(pub enum GradientMode {
    Solid("solid", "Solid"),
    #[default] Linear("linear", "Linear"),
    Radial("radial", "Radial"),
    Conic("conic", "Conic"),
} default = Linear);

step_enum!(pub enum Curve {
    Step("step", "Step"),
    Linear("linear", "Linear"),
    #[default] Smooth("smooth", "Smooth"),
    Smoother("smoother", "Smoother"),
} default = Smooth);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColorGradient {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub mode: TimelineValue<GradientMode>,
    pub color_a: TimelineValue<Color<u8>>,
    pub color_b: TimelineValue<Color<u8>>,
    pub center: TimelineValue<Vec2>,
    pub angle_degrees: TimelineValue<f32>,
    pub scale: TimelineValue<f32>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub curve: TimelineValue<Curve>,
    #[serde(alias = "drift")]
    pub position: TimelineValue<Vec2>,
    #[serde(alias = "cycle_speed")]
    pub cycle_position: TimelineValue<f32>,
}

impl Default for ColorGradient {
    fn default() -> Self {
        Self {
            mode: TimelineValue::new_const(GradientMode::Linear),
            color_a: TimelineValue::new_const(Color::<u8>::BLACK),
            color_b: TimelineValue::new_const(Color::<u8>::WHITE),
            center: TimelineValue::new_const(Vec2::splat(0.5)),
            angle_degrees: TimelineValue::new_const(0.0),
            scale: TimelineValue::new_const(1.0),
            curve: TimelineValue::new_const(Curve::Linear),
            position: TimelineValue::new_const(Vec2::ZERO),
            cycle_position: TimelineValue::new_const(0.0),
        }
    }
}

impl_visit_timelines!(
    ColorGradient,
    fields: [mode, curve, color_a, color_b, center, angle_degrees, scale, position, cycle_position]
);

step_enum!(pub enum GridLineStyle {
    #[default] Solid("solid", "Solid"),
    Dashed("dashed", "Dashed"),
    Dotted("dotted", "Dotted"),
} default = Solid);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grid {
    pub background_color: TimelineValue<Color<u8>>,
    pub horizontal_color: TimelineValue<Color<u8>>,
    pub vertical_color: TimelineValue<Color<u8>>,
    pub spacing: TimelineValue<Vec2>,
    pub line_width: TimelineValue<Vec2>,
    #[serde(alias = "speed")]
    pub position: TimelineValue<Vec2>,
    pub rotation_degrees: TimelineValue<f32>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub line_style: TimelineValue<GridLineStyle>,
    pub dash_length: TimelineValue<f32>,
    pub dash_gap: TimelineValue<f32>,
    #[serde(alias = "dash_speed")]
    pub dash_position: TimelineValue<f32>,
    pub wobble_amount: TimelineValue<f32>,
    pub wobble_scale: TimelineValue<f32>,
    #[serde(alias = "wobble_speed")]
    pub wobble_position: TimelineValue<f32>,
    #[serde(default)]
    pub middle_padding: TimelineValue<Vec2>,
    #[serde(default)]
    pub padding_randomness: TimelineValue<Vec2>,
    pub seed: TimelineValue<u32>,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            background_color: TimelineValue::new_const(Color::<u8>::BLACK),
            horizontal_color: TimelineValue::new_const(Color::<u8>::from_rgba(255, 255, 255, 96)),
            vertical_color: TimelineValue::new_const(Color::<u8>::from_rgba(255, 255, 255, 96)),
            spacing: TimelineValue::new_const(Vec2::splat(DEFAULT_GRID_SPACING)),
            line_width: TimelineValue::new_const(Vec2::splat(DEFAULT_GRID_LINE_WIDTH)),
            position: TimelineValue::new_const(Vec2::ZERO),
            rotation_degrees: TimelineValue::new_const(0.0),
            line_style: TimelineValue::new_const(GridLineStyle::Solid),
            dash_length: TimelineValue::new_const(24.0),
            dash_gap: TimelineValue::new_const(16.0),
            dash_position: TimelineValue::new_const(0.0),
            wobble_amount: TimelineValue::new_const(0.0),
            wobble_scale: TimelineValue::new_const(160.0),
            wobble_position: TimelineValue::new_const(0.0),
            middle_padding: TimelineValue::new_const(Vec2::ZERO),
            padding_randomness: TimelineValue::new_const(Vec2::ZERO),
            seed: TimelineValue::new_const(0),
        }
    }
}

impl_visit_timelines!(
    Grid,
    fields: [
        line_style, background_color, horizontal_color, vertical_color, spacing, line_width,
        position, rotation_degrees, dash_length, dash_gap, dash_position, wobble_amount,
        wobble_scale, wobble_position, middle_padding, padding_randomness, seed
    ]
);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CenteredLines {
    pub background_color: TimelineValue<Color<u8>>,
    pub line_color: TimelineValue<Color<u8>>,
    pub center: TimelineValue<Vec2>,
    #[serde(default)]
    pub rotation_degrees: TimelineValue<f32>,
    pub line_count: TimelineValue<u32>,
    pub line_width: TimelineValue<f32>,
    pub line_width_randomness: TimelineValue<f32>,
    pub line_length: TimelineValue<f32>,
    pub line_length_randomness: TimelineValue<f32>,
    pub line_offset: TimelineValue<f32>,
    pub line_offset_randomness: TimelineValue<f32>,
    #[serde(alias = "angular_uniformity")]
    pub angular_randomness: TimelineValue<f32>,
    #[serde(alias = "inner_fade")]
    pub fade_length: TimelineValue<f32>,
    pub seed: TimelineValue<u32>,
}

impl Default for CenteredLines {
    fn default() -> Self {
        Self {
            background_color: TimelineValue::new_const(Color::<u8>::BLACK),
            line_color: TimelineValue::new_const(Color::<u8>::from_rgba(255, 255, 255, 128)),
            center: TimelineValue::new_const(Vec2::splat(0.5)),
            rotation_degrees: TimelineValue::new_const(0.0),
            line_count: TimelineValue::new_const(DEFAULT_CENTERED_LINE_COUNT),
            line_width: TimelineValue::new_const(DEFAULT_CENTERED_LINE_WIDTH),
            line_width_randomness: TimelineValue::new_const(0.4),
            line_length: TimelineValue::new_const(DEFAULT_CENTERED_LINE_LENGTH),
            line_length_randomness: TimelineValue::new_const(0.5),
            line_offset: TimelineValue::new_const(DEFAULT_CENTERED_LINE_OFFSET),
            line_offset_randomness: TimelineValue::new_const(
                DEFAULT_CENTERED_LINE_OFFSET_RANDOMNESS,
            ),
            angular_randomness: TimelineValue::new_const(0.5),
            fade_length: TimelineValue::new_const(DEFAULT_CENTERED_LINE_FADE_LENGTH),
            seed: TimelineValue::new_const(0),
        }
    }
}

impl_visit_timelines!(
    CenteredLines,
    fields: [
        background_color, line_color, center, rotation_degrees, line_count, line_width,
        line_width_randomness, line_length, line_length_randomness, line_offset,
        line_offset_randomness, angular_randomness, fade_length, seed
    ]
);

step_enum!(pub enum NoiseDistribution {
    #[default] Uniform("uniform", "Uniform"),
    Gaussian("gaussian", "Gaussian"),
    Binary("binary", "Binary"),
} default = Uniform);

step_enum!(pub enum NoiseColorMode {
    #[default] Monochrome("monochrome", "Monochrome"),
    Rgb("rgb", "RGB"),
    Duotone("duotone", "Duotone"),
} default = Monochrome);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WhiteNoise {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub distribution: TimelineValue<NoiseDistribution>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub color_mode: TimelineValue<NoiseColorMode>,
    pub color_a: TimelineValue<Color<u8>>,
    pub color_b: TimelineValue<Color<u8>>,
    pub pixel_size: TimelineValue<u32>,
    pub brightness: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    pub animated: TimelineValue<TimelineBool>,
    pub refresh_interval: TimelineValue<f32>,
    pub seed: TimelineValue<u32>,
}

impl Default for WhiteNoise {
    fn default() -> Self {
        Self {
            distribution: TimelineValue::new_const(NoiseDistribution::Uniform),
            color_mode: TimelineValue::new_const(NoiseColorMode::Monochrome),
            color_a: TimelineValue::new_const(Color::<u8>::BLACK),
            color_b: TimelineValue::new_const(Color::<u8>::WHITE),
            pixel_size: TimelineValue::new_const(1),
            brightness: TimelineValue::new_const(0.0),
            contrast: TimelineValue::new_const(1.0),
            animated: TimelineValue::new_const(TimelineBool::True),
            refresh_interval: TimelineValue::new_const(1.0 / 30.0),
            seed: TimelineValue::new_const(0),
        }
    }
}

impl_visit_timelines!(
    WhiteNoise,
    fields: [
        distribution, color_mode, color_a, color_b, pixel_size, brightness, contrast, animated,
        refresh_interval, seed
    ]
);

step_enum!(pub enum PerlinMode {
    #[default] Fbm("fbm", "fBm"),
    Turbulence("turbulence", "Turbulence"),
    Ridged("ridged", "Ridged"),
} default = Fbm);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PerlinNoise {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub mode: TimelineValue<PerlinMode>,
    pub color_a: TimelineValue<Color<u8>>,
    pub color_b: TimelineValue<Color<u8>>,
    pub scale: TimelineValue<f32>,
    pub octaves: TimelineValue<u32>,
    pub lacunarity: TimelineValue<f32>,
    pub persistence: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    #[serde(alias = "drift")]
    pub position: TimelineValue<Vec2>,
    #[serde(alias = "evolution_speed")]
    pub evolution: TimelineValue<f32>,
    pub warp_amount: TimelineValue<f32>,
    pub warp_scale: TimelineValue<f32>,
    pub seed: TimelineValue<u32>,
}

impl Default for PerlinNoise {
    fn default() -> Self {
        Self {
            mode: TimelineValue::new_const(PerlinMode::Fbm),
            color_a: TimelineValue::new_const(Color::<u8>::BLACK),
            color_b: TimelineValue::new_const(Color::<u8>::WHITE),
            scale: TimelineValue::new_const(DEFAULT_PERLIN_SCALE),
            octaves: TimelineValue::new_const(5),
            lacunarity: TimelineValue::new_const(2.0),
            persistence: TimelineValue::new_const(0.5),
            contrast: TimelineValue::new_const(1.0),
            position: TimelineValue::new_const(Vec2::ZERO),
            evolution: TimelineValue::new_const(0.0),
            warp_amount: TimelineValue::new_const(0.0),
            warp_scale: TimelineValue::new_const(DEFAULT_PERLIN_SCALE),
            seed: TimelineValue::new_const(0),
        }
    }
}

impl_visit_timelines!(
    PerlinNoise,
    fields: [
        mode, color_a, color_b, scale, octaves, lacunarity, persistence, contrast, position,
        evolution, warp_amount, warp_scale, seed
    ]
);

step_enum!(pub enum RainbowFill {
    #[default] Linear("linear", "Linear"),
    Radial("radial", "Radial"),
    Conic("conic", "Conic"),
} default = Linear);

step_enum!(pub enum RainbowBands {
    #[default] Smooth("smooth", "Smooth"),
    Stepped("stepped", "Stepped"),
} default = Smooth);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rainbow {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub fill: TimelineValue<RainbowFill>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub bands: TimelineValue<RainbowBands>,
    pub band_count: TimelineValue<u32>,
    pub center: TimelineValue<Vec2>,
    pub angle_degrees: TimelineValue<f32>,
    pub scale: TimelineValue<f32>,
    pub saturation: TimelineValue<f32>,
    pub brightness: TimelineValue<f32>,
    pub alpha: TimelineValue<f32>,
    #[serde(alias = "drift")]
    pub position: TimelineValue<Vec2>,
    #[serde(alias = "hue_speed")]
    pub hue_position: TimelineValue<f32>,
}

impl Default for Rainbow {
    fn default() -> Self {
        Self {
            fill: TimelineValue::new_const(RainbowFill::Linear),
            bands: TimelineValue::new_const(RainbowBands::Smooth),
            band_count: TimelineValue::new_const(7),
            center: TimelineValue::new_const(Vec2::splat(0.5)),
            angle_degrees: TimelineValue::new_const(0.0),
            scale: TimelineValue::new_const(1.0),
            saturation: TimelineValue::new_const(1.0),
            brightness: TimelineValue::new_const(1.0),
            alpha: TimelineValue::new_const(1.0),
            position: TimelineValue::new_const(Vec2::ZERO),
            hue_position: TimelineValue::new_const(0.0),
        }
    }
}

impl_visit_timelines!(
    Rainbow,
    fields: [
        fill, bands, band_count, center, angle_degrees, scale, saturation, brightness, alpha,
        position, hue_position
    ]
);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Checkerboard {
    pub color_a: TimelineValue<Color<u8>>,
    pub color_b: TimelineValue<Color<u8>>,
    pub cell_size: TimelineValue<Vec2>,
    pub edge_softness: TimelineValue<f32>,
    #[serde(alias = "speed")]
    pub position: TimelineValue<Vec2>,
    pub rotation_degrees: TimelineValue<f32>,
}

impl Default for Checkerboard {
    fn default() -> Self {
        Self {
            color_a: TimelineValue::new_const(Color::<u8>::from_rgb(32, 32, 32)),
            color_b: TimelineValue::new_const(Color::<u8>::WHITE),
            cell_size: TimelineValue::new_const(Vec2::splat(DEFAULT_CHECKER_SIZE)),
            edge_softness: TimelineValue::new_const(0.0),
            position: TimelineValue::new_const(Vec2::ZERO),
            rotation_degrees: TimelineValue::new_const(0.0),
        }
    }
}

impl_visit_timelines!(
    Checkerboard,
    fields: [color_a, color_b, cell_size, edge_softness, position, rotation_degrees]
);

step_enum!(pub enum VoronoiFill {
    Distance("distance", "Distance"),
    #[default] Cells("cells", "Cells"),
    Edges("edges", "Edges"),
} default = Cells);

step_enum!(pub enum VoronoiMetric {
    #[default] Euclidean("euclidean", "Euclidean"),
    Manhattan("manhattan", "Manhattan"),
    Chebyshev("chebyshev", "Chebyshev"),
} default = Euclidean);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Voronoi {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub fill: TimelineValue<VoronoiFill>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub metric: TimelineValue<VoronoiMetric>,
    pub color_a: TimelineValue<Color<u8>>,
    pub color_b: TimelineValue<Color<u8>>,
    pub edge_color: TimelineValue<Color<u8>>,
    pub cell_size: TimelineValue<f32>,
    pub jitter: TimelineValue<f32>,
    pub edge_width: TimelineValue<f32>,
    #[serde(alias = "drift")]
    pub position: TimelineValue<Vec2>,
    pub motion_amount: TimelineValue<f32>,
    #[serde(alias = "motion_speed")]
    pub motion_position: TimelineValue<f32>,
    pub seed: TimelineValue<u32>,
}

impl Default for Voronoi {
    fn default() -> Self {
        Self {
            fill: TimelineValue::new_const(VoronoiFill::Cells),
            metric: TimelineValue::new_const(VoronoiMetric::Euclidean),
            color_a: TimelineValue::new_const(Color::<u8>::BLACK),
            color_b: TimelineValue::new_const(Color::<u8>::WHITE),
            edge_color: TimelineValue::new_const(Color::<u8>::BLACK),
            cell_size: TimelineValue::new_const(DEFAULT_VORONOI_SIZE),
            jitter: TimelineValue::new_const(1.0),
            edge_width: TimelineValue::new_const(2.0),
            position: TimelineValue::new_const(Vec2::ZERO),
            motion_amount: TimelineValue::new_const(0.0),
            motion_position: TimelineValue::new_const(0.0),
            seed: TimelineValue::new_const(0),
        }
    }
}

impl_visit_timelines!(
    Voronoi,
    fields: [
        fill, metric, color_a, color_b, edge_color, cell_size, jitter, edge_width, position,
        motion_amount, motion_position, seed
    ]
);
