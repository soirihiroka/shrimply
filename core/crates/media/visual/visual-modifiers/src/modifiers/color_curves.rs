use shrimply_property_model::timeline_value::*;

// The channel order also determines the bits in the point pipeline's curve mask.
#[shrimply_property_model::model_enum]
pub enum CurveChannel {
    #[default]
    Rgb,
    Red,
    Green,
    Blue,
    Hue,
    Saturation,
    Value,
}

impl CurveChannel {
    pub const CHOICES: &[(Self, &str)] = &[
        (Self::Rgb, "RGB"),
        (Self::Red, "Red"),
        (Self::Green, "Green"),
        (Self::Blue, "Blue"),
        (Self::Hue, "Hue vs Hue"),
        (Self::Saturation, "Hue vs Saturation"),
        (Self::Value, "Hue vs Value"),
    ];

    pub fn cyclic(self) -> bool {
        matches!(self, Self::Hue | Self::Saturation | Self::Value)
    }
}

pub const IDENTITY: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

timeline_struct! {
    #[serde(default)]
    pub struct ColorCurvesModifier {
        plain channel: CurveChannel = CurveChannel::Rgb,
        sub rgb: [TimelineValue<f32>; 5] = IDENTITY.map(TimelineValue::new_const),
        sub red: [TimelineValue<f32>; 5] = IDENTITY.map(TimelineValue::new_const),
        sub green: [TimelineValue<f32>; 5] = IDENTITY.map(TimelineValue::new_const),
        sub blue: [TimelineValue<f32>; 5] = IDENTITY.map(TimelineValue::new_const),
        sub hue: [TimelineValue<f32>; 6] = [0.0; 6].map(TimelineValue::new_const),
        sub saturation: [TimelineValue<f32>; 6] = [0.0; 6].map(TimelineValue::new_const),
        sub value: [TimelineValue<f32>; 6] = [0.0; 6].map(TimelineValue::new_const),
        tl mix: f32 = 1.0,
    }
}

impl ColorCurvesModifier {
    pub fn points(&self, channel: CurveChannel) -> &[TimelineValue<f32>] {
        match channel {
            CurveChannel::Rgb => &self.rgb,
            CurveChannel::Red => &self.red,
            CurveChannel::Green => &self.green,
            CurveChannel::Blue => &self.blue,
            CurveChannel::Hue => &self.hue,
            CurveChannel::Saturation => &self.saturation,
            CurveChannel::Value => &self.value,
        }
    }
}

impl super::ModifierModel for ColorCurvesModifier {
    fn display_name(&self) -> &'static str {
        "Color curves"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &[
            "tone curve",
            "RGB curves",
            "hue",
            "saturation",
            "colour curves",
        ]
    }
}
