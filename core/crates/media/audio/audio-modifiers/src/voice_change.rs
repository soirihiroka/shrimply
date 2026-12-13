use hashbrown::HashSet;
use serde::{Deserialize, Serialize};
use shrimply_property_model::modifier_model::{KeyframeSpan, ModifierModel};
use uuid::Uuid;

pub const PNEUMA_NO_MODEL: &str = "none";
pub const PNEUMA_MIN_PITCH_OFFSET: i32 = -32;
pub const PNEUMA_MAX_PITCH_OFFSET: i32 = 32;
pub const PNEUMA_MIN_SPEED: f32 = 0.5;
pub const PNEUMA_MAX_SPEED: f32 = 2.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoiceChangeModifier {
    pub model: String,
    #[serde(default)]
    pub pitch_offset: i32,
    #[serde(default)]
    pub f0_method: F0Method,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default = "crate::default_true")]
    pub maintain_pitch: bool,
}

impl Default for VoiceChangeModifier {
    fn default() -> Self {
        Self {
            model: PNEUMA_NO_MODEL.to_string(),
            pitch_offset: 0,
            f0_method: F0Method::default(),
            speed: default_speed(),
            maintain_pitch: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum F0Method {
    Crepe,
    #[default]
    Rmvpe,
    Fcpe,
    SwiftF0,
}

impl F0Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crepe => "crepe",
            Self::Rmvpe => "rmvpe",
            Self::Fcpe => "fcpe",
            Self::SwiftF0 => "swift-f0",
        }
    }
}

impl ModifierModel for VoiceChangeModifier {
    fn display_name(&self) -> &'static str {
        "Voice Change"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &["Pneuma", "voice conversion", "RVC", "speaker"]
    }

    fn ensure_ids(&mut self, _seen: &mut HashSet<Uuid>) {}

    fn keyframe_span(&self) -> KeyframeSpan {
        KeyframeSpan::default()
    }

    fn params(&self) -> Vec<shrimply_property_model::Param<'_>> {
        use shrimply_property_model::{NumberRange, Param};
        vec![
            Param::Resource {
                field: "model",
                label: "Model",
                kind: "voice_model",
                value: &self.model,
            },
            Param::number(
                "pitch_offset",
                "Pitch offset",
                f64::from(self.pitch_offset),
                NumberRange::new(
                    f64::from(PNEUMA_MIN_PITCH_OFFSET),
                    f64::from(PNEUMA_MAX_PITCH_OFFSET),
                    1.0,
                    0,
                    "",
                ),
            ),
            Param::selector(
                "f0_method",
                "F0 method",
                self.f0_method.as_str(),
                &[
                    ("crepe", "CREPE"),
                    ("rmvpe", "RMVPE"),
                    ("fcpe", "FCPE"),
                    ("swift-f0", "Swift F0"),
                ],
                "",
            ),
            Param::number(
                "speed",
                "Speed",
                f64::from(self.speed),
                NumberRange::new(
                    f64::from(PNEUMA_MIN_SPEED),
                    f64::from(PNEUMA_MAX_SPEED),
                    0.1,
                    1,
                    "",
                ),
            ),
            Param::boolean(
                "maintain_pitch",
                "Maintain pitch while changing speed",
                self.maintain_pitch,
                "",
            ),
        ]
    }
}

fn default_speed() -> f32 {
    1.0
}
