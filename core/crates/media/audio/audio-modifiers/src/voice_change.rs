use shrimply_property_model::{NumberRange, Param, define_modifier};

pub const PNEUMA_NO_MODEL: &str = "none";
pub const PNEUMA_MIN_PITCH_OFFSET: i32 = -32;
pub const PNEUMA_MAX_PITCH_OFFSET: i32 = 32;
pub const PNEUMA_MIN_SPEED: f32 = 0.5;
pub const PNEUMA_MAX_SPEED: f32 = 2.0;

selector_enum! {
    #[serde(rename_all = "kebab-case")]
    pub enum F0Method {
        Crepe => ("crepe", "CREPE"),
        #[default]
        Rmvpe => ("rmvpe", "RMVPE"),
        Fcpe => ("fcpe", "FCPE"),
        SwiftF0 => ("swift-f0", "Swift F0"),
    }
}

define_modifier! {
    #[derive(PartialEq)]
    #[serde(default)]
    pub struct VoiceChangeModifier(
        "Voice Change",
        ["Pneuma", "voice conversion", "RVC", "speaker"]
    ) {
        plain model: String = PNEUMA_NO_MODEL.to_string(),
        plain pitch_offset: i32 = 0,
        plain f0_method: F0Method = F0Method::default(),
        plain speed: f32 = 1.0,
        plain maintain_pitch: bool = true,
    }
    params(self) => vec![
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
            NumberRange::int_range(
                f64::from(PNEUMA_MIN_PITCH_OFFSET),
                f64::from(PNEUMA_MAX_PITCH_OFFSET),
                "",
            ),
        ),
        self.f0_method.param("f0_method", "F0 method"),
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
    ];
}
