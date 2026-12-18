#[cfg(feature = "expressions")]
mod expressions;
mod shapes;
#[cfg(feature = "expressions")]
pub use ebi_core as expression;
#[cfg(feature = "expressions")]
pub use expressions::{TimelineExpressionValue, expression_f32, expression_number};
pub use shapes::{ShapeKind, ShapeRoundingStrategy};
use std::fmt::Debug;

use num_traits::{Bounded, ToPrimitive};
use panko::{Color, LayerBlendMode};
use panko::{Vec2, Vec3};
use panko_geometry::{ScalarValue, Vector2Value};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use shrimply_project_types::VideoSampleMethod;
use shrimply_transform_3d::{
    RotationOrder, RotationOrderValue, ScalarValue as Scalar3DValue, Vector3Value,
};
use uuid::Uuid;

mod edit;
mod math;
mod visit;

pub use visit::{
    KeyframeSpan, TimelineVisitor, TimelineVisitorMut, VisitTimelines, combine_spans,
    ensure_timeline_value_ids, ensure_unique_id, timeline_value_span,
};

pub use edit::{
    CurveEditPolicy, CurveKeyframeInsert, DiscreteEditPolicy, add_curve_keyframe, edit_curve_value,
    edit_discrete_value, insert_curve_keyframe, remove_keyframes, set_expression_enabled,
    set_expression_source, set_keyframes_enabled,
};
use math::{fraction_value_at, scalar_value_at, text_value_at};
pub use math::{text_edit_count, vector_value_at};
pub use panko_interpolation::Interpolation;

pub use panko_core::{
    FRACTION_ZERO, Fraction, Time, deserialize_fraction, fraction_as_f64, fraction_as_label,
    fraction_denominator, fraction_from_f64, fraction_from_integer, fraction_is_finite,
    fraction_new, fraction_numerator, serialize_fraction,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "TimelineBase<T>: Serialize",
    deserialize = "TimelineBase<T>: Deserialize<'de>"
))]
pub struct TimelineValue<T: TimelineValueType> {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub base: TimelineBase<T>,
    #[serde(default)]
    pub expression: Option<TimelineExpression>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    bound(
        serialize = "T: Serialize, T::Keyframe: Serialize",
        deserialize = "T: Deserialize<'de>, T::Keyframe: Deserialize<'de>"
    )
)]
pub enum TimelineBase<T: TimelineValueType> {
    Const(T),
    Keyframes(Vec<T::Keyframe>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineExpression {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub enabled: bool,
    pub source: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parameters: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "SignalLinks::is_empty")]
    pub connections: SignalLinks,
}

pub type SignalLinks = std::collections::BTreeMap<String, SignalSource>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalSource {
    pub item: Uuid,
    /// A missing expression identifies the Ebi scene itself.
    pub expression: Option<Uuid>,
    pub output: Box<str>,
}

impl TimelineExpression {
    pub fn new(source: String, enabled: bool) -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled,
            source,
            parameters: Default::default(),
            connections: Default::default(),
        }
    }

    pub fn update(&mut self, source: Option<String>, enabled: Option<bool>) -> bool {
        let mut changed = false;
        if let Some(source) = source.filter(|source| *source != self.source) {
            self.source = source;
            changed = true;
        }
        if let Some(enabled) = enabled.filter(|enabled| *enabled != self.enabled) {
            self.enabled = enabled;
            changed = true;
        }
        changed
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct TimelineCurveKeyframe<T: TimelineValueType> {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub time: Time,
    pub value: T,
    pub interpolation_to_next: Interpolation,
}

pub type TimelineScalarKeyframe<T> = TimelineCurveKeyframe<T>;
pub type TimelineVectorKeyframe<T> = TimelineCurveKeyframe<T>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct TimelineStepKeyframe<T: TimelineValueType> {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub time: Time,
    pub value: T,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineTextKeyframe {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub time: Time,
    pub value: String,
    #[serde(default)]
    pub text_interpolation_to_next: TextInterpolation,
    #[serde(default)]
    pub interpolation_to_next: Interpolation,
}

#[shrimply_project_types::model_enum]
pub enum TextInterpolation {
    Jump,
    #[default]
    Type,
    Append,
    Insert,
    Diff,
    Decode,
}

impl TextInterpolation {
    pub const ALL: [Self; 6] = [
        Self::Jump,
        Self::Type,
        Self::Append,
        Self::Insert,
        Self::Diff,
        Self::Decode,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Jump => "Jump",
            Self::Type => "Rewrite",
            Self::Append => "Append",
            Self::Insert => "Insert",
            Self::Diff => "Diff",
            Self::Decode => "Decode",
        }
    }

    pub const fn tooltip(self) -> &'static str {
        match self {
            Self::Jump => "Change all at once",
            Self::Type => "Clear and rewrite the whole text",
            Self::Append => "Edit after the shared beginning",
            Self::Insert => "Edit between the shared ends",
            Self::Diff => "Edit only the changed characters",
            Self::Decode => "Scramble, resize, then reveal the new text",
        }
    }
}

#[shrimply_project_types::model_enum]
pub enum TimelineBool {
    False,
    #[default]
    True,
}

impl TimelineBool {
    pub const fn get(self) -> bool {
        matches!(self, Self::True)
    }
}

impl std::fmt::Display for TimelineBool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.get(), formatter)
    }
}

impl From<bool> for TimelineBool {
    fn from(value: bool) -> Self {
        if value { Self::True } else { Self::False }
    }
}

pub struct TimelineStepVariant<T> {
    pub value: T,
    pub key: &'static str,
    pub label: &'static str,
    pub icon: Option<&'static str>,
}

pub trait TimelineKeyframe<T>: Clone + Debug + PartialEq + Serialize + DeserializeOwned
where
    T: TimelineValueType,
{
    fn id(&self) -> Uuid;
    fn id_mut(&mut self) -> &mut Uuid;
    fn time(&self) -> Time;
    fn time_mut(&mut self) -> &mut Time;
    fn value(&self) -> &T;
    fn value_mut(&mut self) -> &mut T;
}

#[cfg(not(feature = "expressions"))]
pub trait TimelineExpressionValue {}
#[cfg(not(feature = "expressions"))]
impl<T> TimelineExpressionValue for T {}

pub trait TimelineValueType:
    TimelineExpressionValue + Clone + Debug + PartialEq + Sized + 'static
{
    type Keyframe: TimelineKeyframe<Self>;

    fn default_value() -> Self;
    fn keyframe(time: Time, value: Self) -> Self::Keyframe;
    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self;
}

pub trait TimelineScalar: TimelineValueType<Keyframe = TimelineCurveKeyframe<Self>> {
    fn to_f64(&self) -> f64;
    fn from_f64(value: f64) -> Self;
}

pub trait TimelineVector: TimelineValueType<Keyframe = TimelineCurveKeyframe<Self>> {
    fn distance(left: &Self, right: &Self) -> f64;
    fn mix(left: &Self, right: &Self, progress: f64) -> Self;
}

pub trait TimelineStep:
    TimelineValueType<Keyframe = TimelineStepKeyframe<Self>> + Copy + Eq
{
    fn variants() -> &'static [TimelineStepVariant<Self>];
}

/// Step values exposed through their stable string keys.
pub trait TimelineEnum: TimelineStep {}

impl<T: TimelineValueType> TimelineValue<T> {
    pub fn active_expression(&self) -> Option<&TimelineExpression> {
        self.expression
            .as_ref()
            .filter(|e| e.enabled && !e.source.trim().is_empty())
    }

    pub fn new(base: TimelineBase<T>) -> Self {
        Self {
            id: Uuid::new_v4(),
            base,
            expression: None,
        }
    }

    pub fn new_const(value: T) -> Self {
        Self::new(TimelineBase::Const(value))
    }

    pub fn set_const(&mut self, value: T) -> bool {
        let next = TimelineBase::Const(value);
        if self.base == next {
            return false;
        }
        self.base = next;
        true
    }

    pub fn fallback(&self) -> T {
        match &self.base {
            TimelineBase::Const(value) => value.clone(),
            TimelineBase::Keyframes(keyframes) => keyframes
                .first()
                .map(|keyframe| keyframe.value().clone())
                .unwrap_or_else(T::default_value),
        }
    }

    pub fn value_at(&self, time: Time) -> T {
        match &self.base {
            TimelineBase::Const(value) => value.clone(),
            TimelineBase::Keyframes(keyframes) => T::value_at(keyframes, time),
        }
    }

    pub fn expression_source(&self) -> Option<&str> {
        self.expression
            .as_ref()
            .map(|expression| expression.source.as_str())
    }
}

impl<T: TimelineValueType> Default for TimelineValue<T> {
    fn default() -> Self {
        Self::new_const(T::default_value())
    }
}

pub fn deserialize_timeline_value<'de, D, T>(deserializer: D) -> Result<TimelineValue<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: TimelineValueType + Deserialize<'de>,
    T::Keyframe: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(
        untagged,
        bound(
            deserialize = "T: TimelineValueType + Deserialize<'de>, T::Keyframe: Deserialize<'de>"
        )
    )]
    enum Stored<T: TimelineValueType> {
        Timeline(TimelineValue<T>),
        Plain(T),
    }

    Ok(match Stored::deserialize(deserializer)? {
        Stored::Timeline(value) => value,
        Stored::Plain(value) => TimelineValue::new_const(value),
    })
}

impl Vector2Value for TimelineValue<panko::Vec2> {
    fn constant(value: Vec2) -> Self {
        Self::new_const(value)
    }

    fn fallback(&self) -> Vec2 {
        self.fallback()
    }
}

impl Vector3Value for TimelineValue<panko::Vec3> {
    fn constant(value: Vec3) -> Self {
        Self::new_const(value)
    }

    fn fallback(&self) -> Vec3 {
        self.fallback()
    }
}

impl RotationOrderValue for TimelineValue<RotationOrder> {
    fn constant(value: RotationOrder) -> Self {
        Self::new_const(value)
    }

    fn fallback(&self) -> RotationOrder {
        self.fallback()
    }
}

impl Scalar3DValue for TimelineValue<f32> {
    fn constant(value: f32) -> Self {
        Self::new_const(value)
    }

    fn fallback(&self) -> f32 {
        self.fallback()
    }
}

impl TimelineValueType for RotationOrder {
    type Keyframe = TimelineStepKeyframe<Self>;

    fn default_value() -> Self {
        Self::default()
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineStepKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        step_value_at(keyframes, time)
    }
}

impl TimelineStep for RotationOrder {
    fn variants() -> &'static [TimelineStepVariant<Self>] {
        &[
            TimelineStepVariant {
                value: Self::Xyz,
                key: "xyz",
                label: "XYZ",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Xzy,
                key: "xzy",
                label: "XZY",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Yxz,
                key: "yxz",
                label: "YXZ",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Yzx,
                key: "yzx",
                label: "YZX",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Zxy,
                key: "zxy",
                label: "ZXY",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Zyx,
                key: "zyx",
                label: "ZYX",
                icon: None,
            },
        ]
    }
}

impl TimelineEnum for RotationOrder {}

impl TimelineValueType for VideoSampleMethod {
    type Keyframe = TimelineStepKeyframe<Self>;

    fn default_value() -> Self {
        Self::default()
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineStepKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        step_value_at(keyframes, time)
    }
}

impl TimelineStep for VideoSampleMethod {
    fn variants() -> &'static [TimelineStepVariant<Self>] {
        &[
            TimelineStepVariant {
                value: Self::Nearest,
                key: "nearest",
                label: "Nearest",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Bilinear,
                key: "bilinear",
                label: "Bilinear",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Bicubic,
                key: "bicubic",
                label: "Bicubic",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Mitchell,
                key: "mitchell",
                label: "Mitchell",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Lanczos2,
                key: "lanczos2",
                label: "Lanczos 2",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Fsr1Easu,
                key: "fsr1_easu",
                label: "AMD FSR 1 EASU",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::NvidiaImageScaling,
                key: "nvidia_image_scaling",
                label: "NVIDIA Image Scaling",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Anime4k,
                key: "anime4k",
                label: "Anime4K",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Anime4kSrgan,
                key: "anime4k_srgan",
                label: "Anime4K SRGAN UUL",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Xbrz,
                key: "xbrz",
                label: "xBRZ",
                icon: None,
            },
            TimelineStepVariant {
                value: Self::Lanczos3,
                key: "lanczos3",
                label: "Lanczos 3",
                icon: None,
            },
        ]
    }
}

impl TimelineEnum for VideoSampleMethod {}

impl ScalarValue for TimelineValue<f32> {
    fn constant(value: f32) -> Self {
        Self::new_const(value)
    }

    fn fallback(&self) -> f32 {
        self.fallback()
    }
}

macro_rules! impl_keyframe {
    ($keyframe:ident) => {
        impl<T> TimelineKeyframe<T> for $keyframe<T>
        where
            T: TimelineValueType<Keyframe = Self> + Serialize + DeserializeOwned,
        {
            fn id(&self) -> Uuid {
                self.id
            }

            fn id_mut(&mut self) -> &mut Uuid {
                &mut self.id
            }

            fn time(&self) -> Time {
                self.time
            }

            fn time_mut(&mut self) -> &mut Time {
                &mut self.time
            }

            fn value(&self) -> &T {
                &self.value
            }

            fn value_mut(&mut self) -> &mut T {
                &mut self.value
            }
        }
    };
}

impl_keyframe!(TimelineCurveKeyframe);
impl_keyframe!(TimelineStepKeyframe);

impl TimelineKeyframe<String> for TimelineTextKeyframe {
    fn id(&self) -> Uuid {
        self.id
    }

    fn id_mut(&mut self) -> &mut Uuid {
        &mut self.id
    }

    fn time(&self) -> Time {
        self.time
    }

    fn time_mut(&mut self) -> &mut Time {
        &mut self.time
    }

    fn value(&self) -> &String {
        &self.value
    }

    fn value_mut(&mut self) -> &mut String {
        &mut self.value
    }
}

impl TimelineValueType for String {
    type Keyframe = TimelineTextKeyframe;

    fn default_value() -> Self {
        Self::new()
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineTextKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
            text_interpolation_to_next: TextInterpolation::default(),
            interpolation_to_next: Interpolation::default(),
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        text_value_at(keyframes, time)
    }
}

macro_rules! scalar_type {
    ($ty:ty, $default:expr) => {
        impl TimelineValueType for $ty {
            type Keyframe = TimelineCurveKeyframe<Self>;

            fn default_value() -> Self {
                $default
            }

            fn keyframe(time: Time, value: Self) -> Self::Keyframe {
                TimelineCurveKeyframe {
                    id: Uuid::new_v4(),
                    time,
                    value,
                    interpolation_to_next: Interpolation::default(),
                }
            }

            fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
                scalar_value_at(keyframes, time)
            }
        }
    };
}

scalar_type!(f32, 0.0);
scalar_type!(u32, 0);
scalar_type!(i64, 0);

/// Exact rational value for keyframable timing properties such as playback speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimelineFraction(pub Fraction);

impl Default for TimelineFraction {
    fn default() -> Self {
        Self(FRACTION_ZERO)
    }
}

impl From<Fraction> for TimelineFraction {
    fn from(value: Fraction) -> Self {
        Self(value)
    }
}

impl From<TimelineFraction> for Fraction {
    fn from(value: TimelineFraction) -> Self {
        value.0
    }
}

impl From<Fraction> for TimelineValue<TimelineFraction> {
    fn from(value: Fraction) -> Self {
        Self::new_const(TimelineFraction(value))
    }
}

impl Serialize for TimelineFraction {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_fraction(&self.0, serializer)
    }
}

impl<'de> Deserialize<'de> for TimelineFraction {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_fraction(deserializer).map(Self)
    }
}

impl TimelineValueType for TimelineFraction {
    type Keyframe = TimelineCurveKeyframe<Self>;

    fn default_value() -> Self {
        Self::default()
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineCurveKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
            interpolation_to_next: Interpolation::default(),
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        fraction_value_at(keyframes, time)
    }
}

impl TimelineScalar for TimelineFraction {
    fn to_f64(&self) -> f64 {
        fraction_as_f64(self.0)
    }

    fn from_f64(value: f64) -> Self {
        Self(bounded_fraction_from_f64(value))
    }
}

/// Convert a finite `f64` into a compact exact fraction (denominator <= 10_000)
/// so rational arithmetic stays numerically stable and never overflows `u64`.
pub fn bounded_fraction_from_f64(value: f64) -> Fraction {
    const SCALE: f64 = 10_000.0;
    const MAX_NUM: f64 = 1_000_000_000_000.0;
    if !value.is_finite() {
        return FRACTION_ZERO;
    }
    let scaled = (value * SCALE).round().clamp(-MAX_NUM, MAX_NUM) as i64;
    fraction_new(scaled, SCALE as i64)
}

impl TimelineScalar for f32 {
    fn to_f64(&self) -> f64 {
        *self as f64
    }

    fn from_f64(value: f64) -> Self {
        value as f32
    }
}

macro_rules! integer_scalar {
    ($ty:ty) => {
        impl TimelineScalar for $ty {
            fn to_f64(&self) -> f64 {
                ToPrimitive::to_f64(self).unwrap_or_default()
            }

            fn from_f64(value: f64) -> Self {
                let minimum =
                    ToPrimitive::to_f64(&<$ty as Bounded>::min_value()).unwrap_or(f64::MIN);
                let maximum =
                    ToPrimitive::to_f64(&<$ty as Bounded>::max_value()).unwrap_or(f64::MAX);
                num_traits::NumCast::from(value.round().clamp(minimum, maximum)).unwrap_or_default()
            }
        }
    };
}

integer_scalar!(u32);
integer_scalar!(i64);

impl TimelineValueType for Color<u8> {
    type Keyframe = TimelineCurveKeyframe<Self>;

    fn default_value() -> Self {
        Self::BLACK
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineCurveKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
            interpolation_to_next: Interpolation::default(),
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        vector_value_at(keyframes, time)
    }
}

impl TimelineVector for Color<u8> {
    fn distance(left: &Self, right: &Self) -> f64 {
        left.oklaba_distance(*right) as f64
    }

    fn mix(left: &Self, right: &Self, progress: f64) -> Self {
        left.mix_oklaba(*right, progress)
    }
}

impl TimelineValueType for Vec2 {
    type Keyframe = TimelineCurveKeyframe<Self>;

    fn default_value() -> Self {
        Self::ZERO
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineCurveKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
            interpolation_to_next: Interpolation::default(),
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        vector_value_at(keyframes, time)
    }
}

impl TimelineVector for Vec2 {
    fn distance(left: &Self, right: &Self) -> f64 {
        left.distance(*right) as f64
    }

    fn mix(left: &Self, right: &Self, progress: f64) -> Self {
        left.lerp(*right, progress as f32)
    }
}

impl TimelineValueType for Vec3 {
    type Keyframe = TimelineCurveKeyframe<Self>;

    fn default_value() -> Self {
        Self::ZERO
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineCurveKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
            interpolation_to_next: Interpolation::default(),
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        vector_value_at(keyframes, time)
    }
}

impl TimelineVector for Vec3 {
    fn distance(left: &Self, right: &Self) -> f64 {
        left.distance(*right) as f64
    }

    fn mix(left: &Self, right: &Self, progress: f64) -> Self {
        left.lerp(*right, progress as f32)
    }
}

#[macro_export]
macro_rules! timeline_step_type {
    ($ty:ty, $default:expr, $variants:expr) => {
        impl $crate::TimelineValueType for $ty {
            type Keyframe = $crate::TimelineStepKeyframe<Self>;

            fn default_value() -> Self {
                $default
            }

            fn keyframe(time: $crate::Time, value: Self) -> Self::Keyframe {
                $crate::TimelineStepKeyframe {
                    id: uuid::Uuid::new_v4(),
                    time,
                    value,
                }
            }

            fn value_at(keyframes: &[Self::Keyframe], time: $crate::Time) -> Self {
                $crate::step_value_at(keyframes, time)
            }
        }

        impl $crate::TimelineStep for $ty {
            fn variants() -> &'static [$crate::TimelineStepVariant<Self>] {
                $variants
            }
        }

        impl $crate::TimelineEnum for $ty {}
    };
}

timeline_step_type!(
    LayerBlendMode,
    LayerBlendMode::Normal,
    &[
        TimelineStepVariant {
            value: LayerBlendMode::Normal,
            key: "normal",
            label: "Normal",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Add,
            key: "add",
            label: "Add",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Multiply,
            key: "multiply",
            label: "Multiply",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Screen,
            key: "screen",
            label: "Screen",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Overlay,
            key: "overlay",
            label: "Overlay",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Darken,
            key: "darken",
            label: "Darken",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Lighten,
            key: "lighten",
            label: "Lighten",
            icon: None,
        },
        TimelineStepVariant {
            value: LayerBlendMode::Difference,
            key: "difference",
            label: "Difference",
            icon: None,
        },
    ]
);

impl TimelineValueType for TimelineBool {
    type Keyframe = TimelineStepKeyframe<Self>;

    fn default_value() -> Self {
        Self::True
    }

    fn keyframe(time: Time, value: Self) -> Self::Keyframe {
        TimelineStepKeyframe {
            id: Uuid::new_v4(),
            time,
            value,
        }
    }

    fn value_at(keyframes: &[Self::Keyframe], time: Time) -> Self {
        step_value_at(keyframes, time)
    }
}

impl TimelineStep for TimelineBool {
    fn variants() -> &'static [TimelineStepVariant<Self>] {
        &[
            TimelineStepVariant {
                value: TimelineBool::False,
                key: "false",
                label: "Off",
                icon: Some("view-conceal-symbolic"),
            },
            TimelineStepVariant {
                value: TimelineBool::True,
                key: "true",
                label: "On",
                icon: Some("view-reveal-symbolic"),
            },
        ]
    }
}

pub fn step_value_at<T: TimelineStep>(keyframes: &[TimelineStepKeyframe<T>], time: Time) -> T {
    keyframes
        .iter()
        .rev()
        .find(|keyframe| keyframe.time <= time)
        .or_else(|| keyframes.first())
        .map(|keyframe| keyframe.value)
        .unwrap_or_else(T::default_value)
}
