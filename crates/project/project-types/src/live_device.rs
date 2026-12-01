use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use shrimply_math_core::Time;

pub const SCREEN_DEVICE_ID: &str = "screen";

#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LiveMediaKind {
    Video,
    Audio,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DeviceFeatureOption {
    pub value: String,
    pub label: String,
}

impl DeviceFeatureOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum DeviceFeatureKind {
    Bool {
        default: bool,
    },
    Int {
        min: i64,
        max: i64,
        step: i64,
        default: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Float {
        min: f64,
        max: f64,
        step: f64,
        default: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Choice {
        options: Vec<DeviceFeatureOption>,
        default: String,
    },
    Action {
        label: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum DeviceFeatureValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Choice(String),
    Trigger,
}

impl DeviceFeatureValue {
    pub fn default_for_kind(kind: &DeviceFeatureKind) -> Self {
        match kind {
            DeviceFeatureKind::Bool { default } => Self::Bool(*default),
            DeviceFeatureKind::Int { default, .. } => Self::Int(*default),
            DeviceFeatureKind::Float { default, .. } => Self::Float(*default),
            DeviceFeatureKind::Choice { default, .. } => Self::Choice(default.clone()),
            DeviceFeatureKind::Action { .. } => Self::Trigger,
        }
    }

    pub fn from_f32_for_kind(kind: &DeviceFeatureKind, value: f32) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        match kind {
            DeviceFeatureKind::Int { min, max, step, .. } if min <= max => {
                let raw = f64::from(value).round() as i64;
                let step = (*step).max(1);
                let snapped = if step > 1 {
                    let offset = raw.saturating_sub(*min);
                    min.saturating_add((offset / step) * step)
                } else {
                    raw
                };
                Some(Self::Int(snapped.clamp(*min, *max)))
            }
            DeviceFeatureKind::Float { min, max, .. } if min <= max => {
                Some(Self::Float(f64::from(value).clamp(*min, *max)))
            }
            DeviceFeatureKind::Bool { .. } => Some(Self::Bool(value >= 0.5)),
            DeviceFeatureKind::Choice { options, .. } => options
                .iter()
                .filter_map(|option| {
                    let number = parse_numeric_option(&option.value)?;
                    Some(((f64::from(value) - number).abs(), option))
                })
                .min_by(|(left, _), (right, _)| left.total_cmp(right))
                .map(|(_, option)| Self::Choice(option.value.clone())),
            _ => None,
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Int(v) => Some(*v as f32),
            Self::Float(v) => Some(*v as f32),
            Self::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            Self::Choice(value) => parse_numeric_option(value).map(|value| value as f32),
            Self::Trigger => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(v) => Some(*v as f64),
            Self::Float(v) => Some(*v),
            Self::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            Self::Choice(value) => parse_numeric_option(value),
            Self::Trigger => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::Float(v) => Some(v.round() as i64),
            Self::Bool(v) => Some(i64::from(*v)),
            Self::Choice(s) => s.parse().ok(),
            Self::Trigger => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            Self::Int(v) => Some(*v != 0),
            Self::Float(v) => Some(*v != 0.0),
            Self::Choice(s) => match s.as_str() {
                "true" | "1" | "on" | "yes" => Some(true),
                "false" | "0" | "off" | "no" => Some(false),
                _ => None,
            },
            Self::Trigger => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Choice(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn validated_for(&self, kind: &DeviceFeatureKind) -> Option<Self> {
        match (self, kind) {
            (Self::Int(v), DeviceFeatureKind::Int { min, max, .. }) if min <= v && v <= max => {
                Some(self.clone())
            }
            (Self::Float(v), DeviceFeatureKind::Float { min, max, .. }) if min <= v && v <= max => {
                Some(self.clone())
            }
            (Self::Bool(_), DeviceFeatureKind::Bool { .. }) => Some(self.clone()),
            (Self::Choice(value), DeviceFeatureKind::Choice { options, .. })
                if options.iter().any(|option| option.value == *value) =>
            {
                Some(self.clone())
            }
            _ => None,
        }
    }
}

fn parse_numeric_option(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DeviceFeatureDescriptor {
    pub id: String,
    pub label: String,
    pub kind: DeviceFeatureKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<DeviceFeatureValue>,
    #[serde(default)]
    pub keyframeable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_feature_id: Option<String>,
    #[serde(default)]
    pub read_only: bool,
}

impl DeviceFeatureDescriptor {
    pub fn supports_automation(&self) -> bool {
        self.keyframeable
            && (matches!(self.kind, DeviceFeatureKind::Bool { .. })
                || self.numeric_bounds().is_some())
    }

    pub fn is_adjustable(&self) -> bool {
        !self.read_only
            && match &self.kind {
                DeviceFeatureKind::Int { min, max, .. } => min < max,
                DeviceFeatureKind::Float { min, max, .. } => {
                    min.is_finite() && max.is_finite() && min < max
                }
                DeviceFeatureKind::Choice { options, .. } => options.len() > 1,
                DeviceFeatureKind::Bool { .. } | DeviceFeatureKind::Action { .. } => true,
            }
    }

    pub fn default_value(&self) -> DeviceFeatureValue {
        self.current
            .clone()
            .unwrap_or_else(|| DeviceFeatureValue::default_for_kind(&self.kind))
    }

    pub fn numeric_bounds(&self) -> Option<(f64, f64, f64, u32, Option<&str>)> {
        match &self.kind {
            DeviceFeatureKind::Int {
                min,
                max,
                step,
                unit,
                ..
            } => Some((
                *min as f64,
                *max as f64,
                (*step).max(1) as f64,
                0,
                unit.as_deref(),
            )),
            DeviceFeatureKind::Float {
                min,
                max,
                step,
                unit,
                ..
            } => {
                let digits = if *step >= 1.0 {
                    0
                } else if *step >= 0.1 {
                    1
                } else {
                    2
                };
                Some((*min, *max, step.max(0.01), digits, unit.as_deref()))
            }
            DeviceFeatureKind::Choice { options, .. } if self.keyframeable => {
                let mut values = options
                    .iter()
                    .map(|option| parse_numeric_option(&option.value))
                    .collect::<Option<Vec<_>>>()?;
                values.sort_by(f64::total_cmp);
                let step = values
                    .windows(2)
                    .map(|values| values[1] - values[0])
                    .filter(|step| *step > 0.0)
                    .min_by(f64::total_cmp)
                    .unwrap_or(1.0);
                Some((*values.first()?, *values.last()?, step, 0, None))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LiveDeviceDescriptor {
    pub id: String,
    pub name: String,
    pub media: LiveMediaKind,
    #[serde(default)]
    pub device_type: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<DeviceFeatureDescriptor>,
}

impl LiveDeviceDescriptor {
    pub fn feature(&self, id: &str) -> Option<&DeviceFeatureDescriptor> {
        self.features.iter().find(|feature| feature.id == id)
    }

    pub fn is_linked_auto(&self, id: &str) -> bool {
        self.features.iter().any(|feature| {
            feature.is_adjustable()
                && feature.keyframeable
                && feature.auto_feature_id.as_deref() == Some(id)
        })
    }
}

pub type LiveTelemetryMap = BTreeMap<String, DeviceFeatureValue>;
pub type RecordedFeatureTelemetry = BTreeMap<String, Vec<(Time, DeviceFeatureValue)>>;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveVideoCodec {
    Hevc,
    H264,
    Vp9,
}

impl LiveVideoCodec {
    pub const fn wire_id(self) -> u8 {
        match self {
            Self::Hevc => 1,
            Self::H264 => 2,
            Self::Vp9 => 3,
        }
    }

    pub const fn from_wire_id(id: u8) -> Option<Self> {
        match id {
            1 => Some(Self::Hevc),
            2 => Some(Self::H264),
            3 => Some(Self::Vp9),
            _ => None,
        }
    }
}
