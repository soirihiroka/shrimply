mod math;
pub mod plot;
pub mod rational;

pub use math::{cubic_bezier, ease_in_out_sine, ease_out_cubic};

use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    Linear,
    #[default]
    ManimSmooth,
    SineIn,
    SineOut,
    #[serde(alias = "accelerate_decelerate")]
    SineInOut,
    #[serde(alias = "accelerate_quad")]
    QuadIn,
    #[serde(alias = "decelerate_quad")]
    QuadOut,
    QuadInOut,
    #[serde(alias = "accelerate_cubic")]
    CubicIn,
    #[serde(alias = "decelerate_cubic")]
    CubicOut,
    CubicInOut,
    #[serde(alias = "accelerate_quart")]
    QuartIn,
    #[serde(alias = "decelerate_quart")]
    QuartOut,
    QuartInOut,
    #[serde(alias = "accelerate_quint")]
    QuintIn,
    #[serde(alias = "decelerate_quint")]
    QuintOut,
    QuintInOut,
    ExpoIn,
    ExpoOut,
    ExpoInOut,
    CircIn,
    CircOut,
    CircInOut,
    BackIn,
    BackOut,
    BackInOut,
    ElasticIn,
    ElasticOut,
    ElasticInOut,
    BounceIn,
    BounceOut,
    BounceInOut,
    Spring,
    Jump,
    FastOutSlowIn,
    FastOutLinearIn,
    LinearOutSlowIn,
    #[serde(alias = "fast_out_extra_slow_in")]
    Emphasized,
    EmphasizedAccelerate,
    EmphasizedDecelerate,
    #[serde(alias = "aggressive_ease")]
    Standard,
    StandardAccelerate,
    StandardDecelerate,
    Anticipate,
    AnticipateOvershoot,
    Overshoot,
    Bounce,
    /// One full sine cycle returns to its starting value.
    Cycle,
}

impl Interpolation {
    pub const CONTINUOUS: &'static [Self] = Self::KEYFRAME.split_last().unwrap().1;

    pub const KEYFRAME: [Self; 47] = [
        Self::Linear,
        Self::ManimSmooth,
        Self::SineIn,
        Self::SineOut,
        Self::SineInOut,
        Self::QuadIn,
        Self::QuadOut,
        Self::QuadInOut,
        Self::CubicIn,
        Self::CubicOut,
        Self::CubicInOut,
        Self::QuartIn,
        Self::QuartOut,
        Self::QuartInOut,
        Self::QuintIn,
        Self::QuintOut,
        Self::QuintInOut,
        Self::ExpoIn,
        Self::ExpoOut,
        Self::ExpoInOut,
        Self::CircIn,
        Self::CircOut,
        Self::CircInOut,
        Self::BackIn,
        Self::BackOut,
        Self::BackInOut,
        Self::ElasticIn,
        Self::ElasticOut,
        Self::ElasticInOut,
        Self::BounceIn,
        Self::BounceOut,
        Self::BounceInOut,
        Self::Spring,
        Self::FastOutSlowIn,
        Self::FastOutLinearIn,
        Self::LinearOutSlowIn,
        Self::Emphasized,
        Self::EmphasizedAccelerate,
        Self::EmphasizedDecelerate,
        Self::Standard,
        Self::StandardAccelerate,
        Self::StandardDecelerate,
        Self::Anticipate,
        Self::AnticipateOvershoot,
        Self::Overshoot,
        Self::Bounce,
        Self::Jump,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::ManimSmooth => "Manim Smooth",
            Self::SineIn => "Sine In",
            Self::SineOut => "Sine Out",
            Self::SineInOut => "Sine In Out",
            Self::QuadIn => "Quad In",
            Self::QuadOut => "Quad Out",
            Self::QuadInOut => "Quad In Out",
            Self::CubicIn => "Cubic In",
            Self::CubicOut => "Cubic Out",
            Self::CubicInOut => "Cubic In Out",
            Self::QuartIn => "Quart In",
            Self::QuartOut => "Quart Out",
            Self::QuartInOut => "Quart In Out",
            Self::QuintIn => "Quint In",
            Self::QuintOut => "Quint Out",
            Self::QuintInOut => "Quint In Out",
            Self::ExpoIn => "Exponential In",
            Self::ExpoOut => "Exponential Out",
            Self::ExpoInOut => "Exponential In Out",
            Self::CircIn => "Circular In",
            Self::CircOut => "Circular Out",
            Self::CircInOut => "Circular In Out",
            Self::BackIn => "Back In",
            Self::BackOut => "Back Out",
            Self::BackInOut => "Back In Out",
            Self::ElasticIn => "Elastic In",
            Self::ElasticOut => "Elastic Out",
            Self::ElasticInOut => "Elastic In Out",
            Self::BounceIn => "Bounce In",
            Self::BounceOut => "Bounce Out",
            Self::BounceInOut => "Bounce In Out",
            Self::Spring => "Spring",
            Self::Jump => "Jump",
            Self::FastOutSlowIn => "Fast Out Slow In",
            Self::FastOutLinearIn => "Fast Out Linear In",
            Self::LinearOutSlowIn => "Linear Out Slow In",
            Self::Emphasized => "Emphasized",
            Self::EmphasizedAccelerate => "Emphasized Accelerate",
            Self::EmphasizedDecelerate => "Emphasized Decelerate",
            Self::Standard => "Standard",
            Self::StandardAccelerate => "Standard Accelerate",
            Self::StandardDecelerate => "Standard Decelerate",
            Self::Anticipate => "Anticipate",
            Self::AnticipateOvershoot => "Anticipate Overshoot",
            Self::Overshoot => "Overshoot",
            Self::Bounce => "Bounce",
            Self::Cycle => "Cycle",
        }
    }

    pub fn value(self, progress: f64) -> f64 {
        math::value(self, progress)
    }

    pub fn derivative(self, progress: f64) -> Option<f64> {
        math::derivative(self, progress)
    }

    pub fn derivative_breakpoints(self) -> &'static [f64] {
        math::derivative_breakpoints(self)
    }
}
