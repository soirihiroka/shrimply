mod math;
pub mod plot;
pub mod rational;

pub use math::{cubic_bezier, ease_in_out_sine, ease_out_cubic};

use serde::{Deserialize, Serialize};

// Define API names, aliases, and display labels alongside the variants.
macro_rules! interpolations {
    ($($(#[$attr:meta])* $variant:ident => $name:literal $(| $alias:literal)*, $label:literal;)*) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
        pub enum Interpolation {
            $(
                $(#[$attr])*
                #[serde(rename = $name $(, alias = $alias)*)]
                $variant,
            )*
        }

        impl Interpolation {
            const VARIANTS: &'static [Self] = &[$(Self::$variant,)*];
            pub const NAMES: &'static [&'static str] = &[$($name, $($alias,)*)*];

            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name $(| $alias)* => Some(Self::$variant),)*
                    _ => None,
                }
            }

            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)*
                }
            }
        }
    };
}

interpolations! {
    Linear => "linear" | "accelerate_0_5", "Linear";
    #[default] ManimSmooth => "manim_smooth", "Manim Smooth";
    SineIn => "sine_in", "Sine In";
    SineOut => "sine_out", "Sine Out";
    SineInOut => "sine_in_out" | "accelerate_decelerate", "Sine In Out";
    QuadIn => "quad_in" | "accelerate_quad" | "accelerate", "Quad In";
    QuadOut => "quad_out" | "decelerate_quad" | "decelerate", "Quad Out";
    QuadInOut => "quad_in_out", "Quad In Out";
    CubicIn => "cubic_in" | "accelerate_cubic" | "accelerate_1_5", "Cubic In";
    CubicOut => "cubic_out" | "decelerate_cubic" | "decelerate_1_5" | "scroll_cubic", "Cubic Out";
    CubicInOut => "cubic_in_out", "Cubic In Out";
    QuartIn => "quart_in" | "accelerate_quart" | "accelerate_2", "Quart In";
    QuartOut => "quart_out" | "decelerate_quart" | "decelerate_2", "Quart Out";
    QuartInOut => "quart_in_out", "Quart In Out";
    QuintIn => "quint_in" | "accelerate_quint", "Quint In";
    QuintOut => "quint_out" | "decelerate_quint" | "scroll", "Quint Out";
    QuintInOut => "quint_in_out", "Quint In Out";
    ExpoIn => "expo_in", "Exponential In";
    ExpoOut => "expo_out", "Exponential Out";
    ExpoInOut => "expo_in_out", "Exponential In Out";
    CircIn => "circ_in", "Circular In";
    CircOut => "circ_out", "Circular Out";
    CircInOut => "circ_in_out", "Circular In Out";
    BackIn => "back_in", "Back In";
    BackOut => "back_out", "Back Out";
    BackInOut => "back_in_out", "Back In Out";
    ElasticIn => "elastic_in", "Elastic In";
    ElasticOut => "elastic_out", "Elastic Out";
    ElasticInOut => "elastic_in_out", "Elastic In Out";
    BounceIn => "bounce_in", "Bounce In";
    BounceOut => "bounce_out", "Bounce Out";
    BounceInOut => "bounce_in_out", "Bounce In Out";
    Spring => "spring", "Spring";
    Jump => "jump" | "final_frame", "Jump";
    FastOutSlowIn => "fast_out_slow_in" | "legacy" | "control_state", "Fast Out Slow In";
    FastOutLinearIn => "fast_out_linear_in" | "legacy_accelerate" | "accelerated_ease" | "alpha_in", "Fast Out Linear In";
    LinearOutSlowIn => "linear_out_slow_in" | "legacy_decelerate" | "decelerated_ease", "Linear Out Slow In";
    Emphasized => "emphasized" | "fast_out_extra_slow_in", "Emphasized";
    EmphasizedAccelerate => "emphasized_accelerate", "Emphasized Accelerate";
    EmphasizedDecelerate => "emphasized_decelerate", "Emphasized Decelerate";
    Standard => "standard" | "aggressive_ease", "Standard";
    StandardAccelerate => "standard_accelerate", "Standard Accelerate";
    StandardDecelerate => "standard_decelerate", "Standard Decelerate";
    Anticipate => "anticipate", "Anticipate";
    AnticipateOvershoot => "anticipate_overshoot", "Anticipate Overshoot";
    Overshoot => "overshoot", "Overshoot";
    Bounce => "bounce", "Bounce";
    Cycle => "cycle", "Cycle";
    EmphasizedComplement => "emphasized_complement", "Emphasized Complement";
    ExaggeratedEase => "exaggerated_ease", "Exaggerated Ease";
    FastOutSlowInReverse => "fast_out_slow_in_reverse", "Fast Out Slow In Reverse";
    SlowOutLinearIn => "slow_out_linear_in", "Slow Out Linear In";
    AggressiveEaseInOut => "aggressive_ease_in_out", "Aggressive Ease In Out";
    AlphaOut => "alpha_out", "Alpha Out";
    Accelerate075 => "accelerate_0_75", "Accelerate 0.75";
    Decelerate17 => "decelerate_1_7", "Decelerate 1.7";
    Decelerate3 => "decelerate_3", "Decelerate 3";
    Custom4040 => "custom_40_40", "Custom 40 40";
    IconOvershot => "icon_overshot", "Icon Overshot";
    IconOvershotLess => "icon_overshot_less", "Icon Overshot Less";
    PanelCloseAccelerated => "panel_close_accelerated", "Panel Close Accelerated";
    TouchResponse => "touch_response", "Touch Response";
    TouchResponseReverse => "touch_response_reverse", "Touch Response Reverse";
    TouchResponseAccelDeaccel => "touch_response_accel_deaccel", "Touch Response Accel Deaccel";
    ZoomIn => "zoom_in", "Zoom In";
    ZoomOut => "zoom_out", "Zoom Out";
    BackGesture => "back_gesture", "Back Gesture";
    Overshoot075 => "overshoot_0_75", "Overshoot 0.75";
    Overshoot12 => "overshoot_1_2", "Overshoot 1.2";
    Overshoot17 => "overshoot_1_7", "Overshoot 1.7";
    SlowdownInterpolator => "slowdown_interpolator", "Slowdown Interpolator";
    DimInterpolator => "dim_interpolator", "Dim Interpolator";
    FastDimInterpolator => "fast_dim_interpolator", "Fast Dim Interpolator";
    Instant => "instant", "Instant";
}

impl Interpolation {
    pub const CONTINUOUS: &'static [Self] = Self::KEYFRAME.split_last().unwrap().1;

    pub const KEYFRAME: [Self; Self::VARIANTS.len() - 2] = {
        // Cycle and Instant do not interpolate from one key value to the next.
        // Leave the discontinuous Jump last so CONTINUOUS can omit it.
        let mut presets = [Self::Jump; Self::VARIANTS.len() - 2];
        let mut source = 0;
        let mut target = 0;
        while source < Self::VARIANTS.len() {
            let preset = Self::VARIANTS[source];
            if !matches!(preset, Self::Cycle | Self::Instant | Self::Jump) {
                presets[target] = preset;
                target += 1;
            }
            source += 1;
        }
        presets
    };

    pub fn fraction_value(
        self,
        progress: fraction::Fraction,
    ) -> Result<fraction::Fraction, String> {
        match self {
            Self::Linear => Ok(progress),
            Self::Spring => rational::spring(progress),
            Self::CubicIn => rational::visual_polynomial(progress, &[0, 0, 0, 1]),
            Self::CubicOut => rational::visual_polynomial(progress, &[0, 3, -3, 1]),
            _ => rational::approximate(self.value(rational::to_f64(progress)?)),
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

    /// Definite integral of `value(u)` over `u in [from, to]`, clamped to `[0, 1]`.
    pub fn integral(self, from: f64, to: f64) -> f64 {
        math::integral(self, from, to)
    }
}
