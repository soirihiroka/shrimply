use panko_geometry::{ResolvedTransform2D, Transform2D};
use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Inochi2DModifier {
    pub file: Option<shrimply_asset::Asset>,
    pub server: Box<str>,
    pub transform: Transform2D<TimelineValue<panko::Vec2>, TimelineValue<f32>>,
    pub physics: TimelineValue<TimelineBool>,
    pub strength: TimelineValue<f32>,
}

impl Default for Inochi2DModifier {
    fn default() -> Self {
        Self {
            file: None,
            server: Box::default(),
            transform: Transform2D::from_resolved(ResolvedTransform2D::IDENTITY),
            physics: TimelineValue::new_const(TimelineBool::True),
            strength: TimelineValue::new_const(1.),
        }
    }
}

impl Inochi2DModifier {
    pub fn checked_model(asset: shrimply_asset::Asset) -> Result<shrimply_asset::Asset, String> {
        use std::io::Read;
        let mut header = [0; 8];
        asset
            .snapshot()?
            .open_reader()
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|e| e.to_string())?;
        if &header != b"TRNSRTS\0" {
            return Err("Select an Inochi2D .inp or .inx model".into());
        }
        Ok(asset)
    }
}

shrimply_property_model::impl_modifier_model!(
    Inochi2DModifier,
    "Inochi2D",
    keywords: ["puppet","face","capture","tracking","avatar"],
    fields: [transform, physics, strength],
);
