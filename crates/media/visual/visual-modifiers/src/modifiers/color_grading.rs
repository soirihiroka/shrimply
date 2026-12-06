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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColorGradingModifier {
    #[serde(default)]
    pub input_transfer: ColorGradingTransfer,
    #[serde(default)]
    pub output_transfer: ColorGradingTransfer,
    pub kelvin: TimelineValue<f32>,
    pub tint: TimelineValue<f32>,
    pub exposure: TimelineValue<f32>,
    pub highlight_recovery: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    pub midpoint: TimelineValue<f32>,
    pub highlights: TimelineValue<f32>,
    pub shadows: TimelineValue<f32>,
    pub saturation: TimelineValue<f32>,
    #[serde(default)]
    pub lut_path: String,
    pub lut_intensity: TimelineValue<f32>,
}

impl Default for ColorGradingModifier {
    fn default() -> Self {
        Self {
            input_transfer: ColorGradingTransfer::Srgb,
            output_transfer: ColorGradingTransfer::Srgb,
            kelvin: TimelineValue::<f32>::new_const(5600.0),
            tint: TimelineValue::<f32>::new_const(0.0),
            exposure: TimelineValue::<f32>::new_const(0.0),
            highlight_recovery: TimelineValue::<f32>::new_const(0.0),
            contrast: TimelineValue::<f32>::new_const(1.0),
            midpoint: TimelineValue::<f32>::new_const(0.5),
            highlights: TimelineValue::<f32>::new_const(0.0),
            shadows: TimelineValue::<f32>::new_const(0.0),
            saturation: TimelineValue::<f32>::new_const(1.0),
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
            &self.lut_intensity,
        ]
        .into_iter()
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
            &mut self.lut_intensity,
        ]
        .into_iter()
    }
}
