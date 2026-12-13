use serde::{Deserialize, Serialize};
use shrimply_asset::Asset;
use shrimply_scene_3d::{PbrMaterial, Transform3d};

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

shrimply_property_model::impl_modifier_model!(
    Object3dModifier,
    "3D Object",
    keywords: ["model", "mesh", "OBJ", "geometry"],
    fields: [transform, material],
);
