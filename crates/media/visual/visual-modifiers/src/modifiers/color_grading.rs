use hashbrown::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{KeyframeSpan, ModifierModel, combine, ensure_timeline_value_ids, timeline_value_span};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorGradingTransfer {
    #[default]
    Srgb,
    Linear,
    BmdFilmGen5,
    BmdFilmGen4,
    BmdExtendedVideo,
    AcesCct,
    #[serde(rename = "red_log3g10")]
    RedLog3G10,
    Rec709,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorGradingGamut {
    #[default]
    Rec709,
    Rec2020,
    RedWideGamutRgb,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColorGradingModifier {
    #[serde(default)]
    pub input_transfer: ColorGradingTransfer,
    #[serde(default)]
    pub output_transfer: ColorGradingTransfer,
    #[serde(default)]
    pub input_gamut: ColorGradingGamut,
    #[serde(default)]
    pub output_gamut: ColorGradingGamut,
    pub kelvin: TimelineValue<f32>,
    pub tint: TimelineValue<f32>,
    pub exposure: TimelineValue<f32>,
    pub highlight_recovery: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    pub midpoint: TimelineValue<f32>,
    pub highlights: TimelineValue<f32>,
    pub shadows: TimelineValue<f32>,
    pub saturation: TimelineValue<f32>,
    #[serde(default = "zero_rgb")]
    pub lift: [TimelineValue<f32>; 3],
    #[serde(default = "one_rgb")]
    pub gamma: [TimelineValue<f32>; 3],
    #[serde(default = "one_rgb")]
    pub gain: [TimelineValue<f32>; 3],
    #[serde(default = "zero_rgb")]
    pub offset: [TimelineValue<f32>; 3],
    #[serde(default = "zero")]
    pub hue_shift: TimelineValue<f32>,
    #[serde(default = "zero")]
    pub vibrance: TimelineValue<f32>,
    #[serde(default = "one")]
    pub mix: TimelineValue<f32>,
    #[serde(default = "zero")]
    pub hue_center: TimelineValue<f32>,
    #[serde(default = "full_hue_range")]
    pub hue_range: TimelineValue<f32>,
    #[serde(default = "zero")]
    pub luma_min: TimelineValue<f32>,
    #[serde(default = "one")]
    pub luma_max: TimelineValue<f32>,
    #[serde(default)]
    pub lut_path: String,
    pub lut_intensity: TimelineValue<f32>,
}

impl Default for ColorGradingModifier {
    fn default() -> Self {
        Self {
            input_transfer: ColorGradingTransfer::Srgb,
            output_transfer: ColorGradingTransfer::Srgb,
            input_gamut: ColorGradingGamut::Rec709,
            output_gamut: ColorGradingGamut::Rec709,
            kelvin: TimelineValue::<f32>::new_const(5600.0),
            tint: TimelineValue::<f32>::new_const(0.0),
            exposure: TimelineValue::<f32>::new_const(0.0),
            highlight_recovery: TimelineValue::<f32>::new_const(0.0),
            contrast: TimelineValue::<f32>::new_const(1.0),
            midpoint: TimelineValue::<f32>::new_const(0.5),
            highlights: TimelineValue::<f32>::new_const(0.0),
            shadows: TimelineValue::<f32>::new_const(0.0),
            saturation: TimelineValue::<f32>::new_const(1.0),
            lift: zero_rgb(),
            gamma: one_rgb(),
            gain: one_rgb(),
            offset: zero_rgb(),
            hue_shift: zero(),
            vibrance: zero(),
            mix: one(),
            hue_center: zero(),
            hue_range: full_hue_range(),
            luma_min: zero(),
            luma_max: one(),
            lut_path: String::new(),
            lut_intensity: TimelineValue::<f32>::new_const(1.0),
        }
    }
}

impl ModifierModel for ColorGradingModifier {
    fn display_name(&self) -> &'static str {
        "Color grading"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &[
            "lut",
            "3d lut",
            "cube",
            "highlight recovery",
            "white balance",
            "kelvin",
            "log",
            "film",
            "braw",
            "raw",
            "color grade",
            "colour grade",
            "lift gamma gain",
            "primary colors",
            "hue qualifier",
        ]
    }

    fn ensure_ids(&mut self, seen: &mut HashSet<Uuid>) {
        for value in self.values_mut() {
            ensure_timeline_value_ids(value, seen);
        }
    }

    fn keyframe_span(&self) -> KeyframeSpan {
        combine(self.values().map(timeline_value_span))
    }

    fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        self.values().find(|value| value.id == id)
    }

    fn number_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<f32>> {
        self.values_mut().find(|value| value.id == id)
    }
}

impl ColorGradingModifier {
    fn values(&self) -> impl Iterator<Item = &TimelineValue<f32>> {
        [
            &self.kelvin,
            &self.tint,
            &self.exposure,
            &self.highlight_recovery,
            &self.contrast,
            &self.midpoint,
            &self.highlights,
            &self.shadows,
            &self.saturation,
            &self.hue_shift,
            &self.vibrance,
            &self.mix,
            &self.hue_center,
            &self.hue_range,
            &self.luma_min,
            &self.luma_max,
            &self.lut_intensity,
        ]
        .into_iter()
        .chain(&self.lift)
        .chain(&self.gamma)
        .chain(&self.gain)
        .chain(&self.offset)
    }

    fn values_mut(&mut self) -> impl Iterator<Item = &mut TimelineValue<f32>> {
        [
            &mut self.kelvin,
            &mut self.tint,
            &mut self.exposure,
            &mut self.highlight_recovery,
            &mut self.contrast,
            &mut self.midpoint,
            &mut self.highlights,
            &mut self.shadows,
            &mut self.saturation,
            &mut self.hue_shift,
            &mut self.vibrance,
            &mut self.mix,
            &mut self.hue_center,
            &mut self.hue_range,
            &mut self.luma_min,
            &mut self.luma_max,
            &mut self.lut_intensity,
        ]
        .into_iter()
        .chain(&mut self.lift)
        .chain(&mut self.gamma)
        .chain(&mut self.gain)
        .chain(&mut self.offset)
    }
}

fn zero() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(0.0)
}

fn one() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(1.0)
}

fn zero_rgb() -> [TimelineValue<f32>; 3] {
    std::array::from_fn(|_| zero())
}

fn one_rgb() -> [TimelineValue<f32>; 3] {
    std::array::from_fn(|_| one())
}

fn full_hue_range() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(360.0)
}
