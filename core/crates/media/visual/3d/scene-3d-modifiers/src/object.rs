use serde::{Deserialize, Serialize};
use shrimply_asset::Asset;
use shrimply_property_model::{
    Color,
    modifier_model::{
        KeyframeSpan, ModifierModel, combine, ensure_timeline_value_ids, timeline_value_span,
    },
    timeline_value::TimelineValue,
};
use shrimply_scene_3d::{
    PbrMaterial, Transform3d, material_colors, material_colors_mut, material_numbers,
    material_numbers_mut,
};

use hashbrown::HashSet;
use uuid::Uuid;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Object3dModifier {
    pub file: Option<Asset>,
    pub transform: Transform3d,
    pub material: PbrMaterial,
}

impl Object3dModifier {
    pub fn with_file(file: impl Into<Asset>) -> Self {
        Self {
            file: Some(file.into()),
            ..Self::default()
        }
    }
}

impl ModifierModel for Object3dModifier {
    fn display_name(&self) -> &'static str {
        "3D Object"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &["model", "mesh", "OBJ", "geometry"]
    }

    fn ensure_ids(&mut self, seen: &mut HashSet<Uuid>) {
        for value in [
            &mut self.transform.position,
            &mut self.transform.anchor,
            &mut self.transform.rotation_degrees,
            &mut self.transform.scale,
        ] {
            ensure_timeline_value_ids(value, seen);
        }
        ensure_timeline_value_ids(&mut self.transform.rotation_order, seen);
        for value in material_numbers_mut(&mut self.material) {
            ensure_timeline_value_ids(value, seen);
        }
        for value in material_colors_mut(&mut self.material) {
            ensure_timeline_value_ids(value, seen);
        }
    }

    fn keyframe_span(&self) -> KeyframeSpan {
        combine(
            [
                timeline_value_span(&self.transform.position),
                timeline_value_span(&self.transform.anchor),
                timeline_value_span(&self.transform.rotation_degrees),
                timeline_value_span(&self.transform.rotation_order),
                timeline_value_span(&self.transform.scale),
            ]
            .into_iter()
            .chain(
                material_numbers(&self.material)
                    .into_iter()
                    .map(timeline_value_span),
            )
            .chain(
                material_colors(&self.material)
                    .into_iter()
                    .map(timeline_value_span),
            ),
        )
    }

    fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        material_numbers(&self.material)
            .into_iter()
            .find(|value| value.id == id)
    }

    fn number_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<f32>> {
        material_numbers_mut(&mut self.material)
            .into_iter()
            .find(|value| value.id == id)
    }

    fn number3(&self, id: Uuid) -> Option<&TimelineValue<panko::Vec3>> {
        [
            &self.transform.position,
            &self.transform.anchor,
            &self.transform.rotation_degrees,
            &self.transform.scale,
        ]
        .into_iter()
        .find(|value| value.id == id)
    }

    fn number3_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<panko::Vec3>> {
        [
            &mut self.transform.position,
            &mut self.transform.anchor,
            &mut self.transform.rotation_degrees,
            &mut self.transform.scale,
        ]
        .into_iter()
        .find(|value| value.id == id)
    }

    fn color(&self, id: Uuid) -> Option<&TimelineValue<Color<u8>>> {
        material_colors(&self.material)
            .into_iter()
            .find(|value| value.id == id)
    }

    fn color_mut(&mut self, id: Uuid) -> Option<&mut TimelineValue<Color<u8>>> {
        material_colors_mut(&mut self.material)
            .into_iter()
            .find(|value| value.id == id)
    }
}
