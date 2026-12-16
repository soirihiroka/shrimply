//! Borrow the channels a scene element exposes to spatial editors.
//! A missing channel has no handle and cannot receive an edit.
use super::{GroundKind, Scene3dModifierEffect};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_scene_3d::{AnimatedVec3, RotationOrder, Transform3d};

pub struct Spatial<'a, V> {
    pub position: Option<V>,
    pub rotation_degrees: Option<V>,
    pub scale: Option<V>,
    pub anchor: Option<&'a AnimatedVec3>,
    pub rotation_order: Option<&'a TimelineValue<RotationOrder>>,
    pub square_size: Option<&'a TimelineValue<f32>>,
}

// Keep read and edit access tied to the same fields, without cloning timelines.
macro_rules! spatial {
    ($method:ident $(, $mut:tt)?) => {
        impl<'a> From<&'a $($mut)? Transform3d> for Spatial<'a, &'a $($mut)? AnimatedVec3> {
            fn from(model: &'a $($mut)? Transform3d) -> Self {
                Self {
                    position: Some(&$($mut)? model.position),
                    rotation_degrees: Some(&$($mut)? model.rotation_degrees),
                    scale: Some(&$($mut)? model.scale),
                    anchor: Some(&model.anchor),
                    rotation_order: Some(&model.rotation_order),
                    square_size: None,
                }
            }
        }

        impl Scene3dModifierEffect {
            pub fn $method(&$($mut)? self) -> Option<Spatial<'_, &$($mut)? AnimatedVec3>> {
                let mut channels = Spatial {
                    position: None, rotation_degrees: None, scale: None,
                    anchor: None, rotation_order: None, square_size: None,
                };
                match self {
                    Self::Object(v) => return v.file.is_some().then(|| Spatial::from(&$($mut)? v.transform)),
                    Self::Shape(v) => return Some(Spatial::from(&$($mut)? v.transform)),
                    Self::Text(v) => return Some(Spatial::from(&$($mut)? v.transform)),
                    Self::Ground(v) => {
                        channels.position = Some(&$($mut)? v.position);
                        channels.rotation_degrees = Some(&$($mut)? v.rotation_degrees);
                        channels.square_size = (v.kind == GroundKind::Square).then_some(&v.size);
                    }
                    Self::PointLight(v) => channels.position = Some(&$($mut)? v.position),
                    Self::SunLight(v) => channels.rotation_degrees = Some(&$($mut)? v.rotation_degrees),
                }
                Some(channels)
            }
        }
    };
}
spatial!(spatial);
spatial!(spatial_mut, mut);
