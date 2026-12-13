use hashbrown::HashSet;
use panko::Vec2;
use serde::{Deserialize, Serialize};
use shrimply_property_model::{
    Color,
    timeline_value::{
        KeyframeSpan, TimelineBool, TimelineStepVariant, TimelineValue, TimelineVisitor,
        TimelineVisitorMut, VisitTimelines, deserialize_timeline_value, impl_visit_timelines,
        timeline_struct,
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

timeline_struct! {
    pub struct SolidColor {
        tl color: Color<u8> = Color::<u8>::BLACK,
    }
}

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

timeline_struct! {
    pub struct ColorGradient {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl mode: GradientMode = GradientMode::Linear,
        tl color_a: Color<u8> = Color::<u8>::BLACK,
        tl color_b: Color<u8> = Color::<u8>::WHITE,
        tl center: Vec2 = Vec2::splat(0.5),
        tl angle_degrees: f32 = 0.0,
        tl scale: f32 = 1.0,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl curve: Curve = Curve::Linear,
        #[serde(alias = "drift")]
        tl position: Vec2 = Vec2::ZERO,
        #[serde(alias = "cycle_speed")]
        tl cycle_position: f32 = 0.0,
    }
}

step_enum!(pub enum GridLineStyle {
    #[default] Solid("solid", "Solid"),
    Dashed("dashed", "Dashed"),
    Dotted("dotted", "Dotted"),
} default = Solid);

timeline_struct! {
    pub struct Grid {
        tl background_color: Color<u8> = Color::<u8>::BLACK,
        tl horizontal_color: Color<u8> = Color::<u8>::from_rgba(255, 255, 255, 96),
        tl vertical_color: Color<u8> = Color::<u8>::from_rgba(255, 255, 255, 96),
        tl spacing: Vec2 = Vec2::splat(DEFAULT_GRID_SPACING),
        tl line_width: Vec2 = Vec2::splat(DEFAULT_GRID_LINE_WIDTH),
        #[serde(alias = "speed")]
        tl position: Vec2 = Vec2::ZERO,
        tl rotation_degrees: f32 = 0.0,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl line_style: GridLineStyle = GridLineStyle::Solid,
        tl dash_length: f32 = 24.0,
        tl dash_gap: f32 = 16.0,
        #[serde(alias = "dash_speed")]
        tl dash_position: f32 = 0.0,
        tl wobble_amount: f32 = 0.0,
        tl wobble_scale: f32 = 160.0,
        #[serde(alias = "wobble_speed")]
        tl wobble_position: f32 = 0.0,
        #[serde(default)]
        tl middle_padding: Vec2 = Vec2::ZERO,
        #[serde(default)]
        tl padding_randomness: Vec2 = Vec2::ZERO,
        tl seed: u32 = 0,
    }
}

timeline_struct! {
    pub struct CenteredLines {
        tl background_color: Color<u8> = Color::<u8>::BLACK,
        tl line_color: Color<u8> = Color::<u8>::from_rgba(255, 255, 255, 128),
        tl center: Vec2 = Vec2::splat(0.5),
        #[serde(default)]
        tl rotation_degrees: f32 = 0.0,
        tl line_count: u32 = DEFAULT_CENTERED_LINE_COUNT,
        tl line_width: f32 = DEFAULT_CENTERED_LINE_WIDTH,
        tl line_width_randomness: f32 = 0.4,
        tl line_length: f32 = DEFAULT_CENTERED_LINE_LENGTH,
        tl line_length_randomness: f32 = 0.5,
        tl line_offset: f32 = DEFAULT_CENTERED_LINE_OFFSET,
        tl line_offset_randomness: f32 = DEFAULT_CENTERED_LINE_OFFSET_RANDOMNESS,
        #[serde(alias = "angular_uniformity")]
        tl angular_randomness: f32 = 0.5,
        #[serde(alias = "inner_fade")]
        tl fade_length: f32 = DEFAULT_CENTERED_LINE_FADE_LENGTH,
        tl seed: u32 = 0,
    }
}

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

timeline_struct! {
    pub struct WhiteNoise {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl distribution: NoiseDistribution = NoiseDistribution::Uniform,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl color_mode: NoiseColorMode = NoiseColorMode::Monochrome,
        tl color_a: Color<u8> = Color::<u8>::BLACK,
        tl color_b: Color<u8> = Color::<u8>::WHITE,
        tl pixel_size: u32 = 1,
        tl brightness: f32 = 0.0,
        tl contrast: f32 = 1.0,
        tl animated: TimelineBool = TimelineBool::True,
        tl refresh_interval: f32 = 1.0 / 30.0,
        tl seed: u32 = 0,
    }
}

step_enum!(pub enum PerlinMode {
    #[default] Fbm("fbm", "fBm"),
    Turbulence("turbulence", "Turbulence"),
    Ridged("ridged", "Ridged"),
} default = Fbm);

timeline_struct! {
    pub struct PerlinNoise {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl mode: PerlinMode = PerlinMode::Fbm,
        tl color_a: Color<u8> = Color::<u8>::BLACK,
        tl color_b: Color<u8> = Color::<u8>::WHITE,
        tl scale: f32 = DEFAULT_PERLIN_SCALE,
        tl octaves: u32 = 5,
        tl lacunarity: f32 = 2.0,
        tl persistence: f32 = 0.5,
        tl contrast: f32 = 1.0,
        #[serde(alias = "drift")]
        tl position: Vec2 = Vec2::ZERO,
        #[serde(alias = "evolution_speed")]
        tl evolution: f32 = 0.0,
        tl warp_amount: f32 = 0.0,
        tl warp_scale: f32 = DEFAULT_PERLIN_SCALE,
        tl seed: u32 = 0,
    }
}

step_enum!(pub enum RainbowFill {
    #[default] Linear("linear", "Linear"),
    Radial("radial", "Radial"),
    Conic("conic", "Conic"),
} default = Linear);

step_enum!(pub enum RainbowBands {
    #[default] Smooth("smooth", "Smooth"),
    Stepped("stepped", "Stepped"),
} default = Smooth);

timeline_struct! {
    pub struct Rainbow {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl fill: RainbowFill = RainbowFill::Linear,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl bands: RainbowBands = RainbowBands::Smooth,
        tl band_count: u32 = 7,
        tl center: Vec2 = Vec2::splat(0.5),
        tl angle_degrees: f32 = 0.0,
        tl scale: f32 = 1.0,
        tl saturation: f32 = 1.0,
        tl brightness: f32 = 1.0,
        tl alpha: f32 = 1.0,
        #[serde(alias = "drift")]
        tl position: Vec2 = Vec2::ZERO,
        #[serde(alias = "hue_speed")]
        tl hue_position: f32 = 0.0,
    }
}

timeline_struct! {
    pub struct Checkerboard {
        tl color_a: Color<u8> = Color::<u8>::from_rgb(32, 32, 32),
        tl color_b: Color<u8> = Color::<u8>::WHITE,
        tl cell_size: Vec2 = Vec2::splat(DEFAULT_CHECKER_SIZE),
        tl edge_softness: f32 = 0.0,
        #[serde(alias = "speed")]
        tl position: Vec2 = Vec2::ZERO,
        tl rotation_degrees: f32 = 0.0,
    }
}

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

timeline_struct! {
    pub struct Voronoi {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl fill: VoronoiFill = VoronoiFill::Cells,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl metric: VoronoiMetric = VoronoiMetric::Euclidean,
        tl color_a: Color<u8> = Color::<u8>::BLACK,
        tl color_b: Color<u8> = Color::<u8>::WHITE,
        tl edge_color: Color<u8> = Color::<u8>::BLACK,
        tl cell_size: f32 = DEFAULT_VORONOI_SIZE,
        tl jitter: f32 = 1.0,
        tl edge_width: f32 = 2.0,
        #[serde(alias = "drift")]
        tl position: Vec2 = Vec2::ZERO,
        tl motion_amount: f32 = 0.0,
        #[serde(alias = "motion_speed")]
        tl motion_position: f32 = 0.0,
        tl seed: u32 = 0,
    }
}
