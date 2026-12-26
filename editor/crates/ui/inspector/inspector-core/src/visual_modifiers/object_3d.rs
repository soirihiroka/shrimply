use std::path::Path;

use shrimply_scene_3d::{MAX_IOR, MIN_IOR, MIN_ROUGHNESS, PbrMaterial, Transform3d};
use shrimply_visual_modifiers::{
    ModifierEffect,
    scene_3d::{Object3dModifier, Scene3dModifierEffect},
};

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget, NumberSpec,
    present::{DEG_SYM, POS_3D, SectionBuilder, UNIT, action_button, enum_text, fields, range},
};

pub(super) const NORMAL_MODES: &[(&str, &str)] = &[
    ("smooth", "Phong"),
    ("spherical", "SLERP"),
    ("pn_triangle", "PN triangles"),
    ("flat", "Flat"),
];

pub(super) fn add_transform_and_material(
    b: &mut SectionBuilder,
    transform: &Transform3d,
    material: &PbrMaterial,
    normals_commit: &'static str,
) {
    fields!(b, transform, "transform/";
        vec3 position => "Position", POS_3D;
        vec3 anchor => "Anchor", POS_3D;
        vec3 rotation_degrees => "Rotation", DEG_SYM;
        vec3_lock scale => "Scale", NumberSpec { minimum: 0.0, ..POS_3D };
    );
    fields!(b, material, "material/";
        color base_color => "Base color";
        f32 metallic => "Metallic", UNIT;
        f32 roughness => "Roughness", range(f64::from(MIN_ROUGHNESS), 1.0, "");
        f32 subsurface => "Subsurface", UNIT;
        f32 clearcoat => "Clearcoat", UNIT;
        f32 sheen => "Sheen", UNIT;
        f32 transmission => "Transmission", UNIT;
        f32 ior => "Index of refraction", range(f64::from(MIN_IOR), f64::from(MAX_IOR), "");
    );
    b.choice(
        "material/normal_mode",
        "Normals",
        enum_text(material.normal_mode),
        NORMAL_MODES,
        normals_commit,
    );
}

pub(super) fn presentation(
    value: &Object3dModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime)
        .commits(
            "visual-modifier-value",
            "edit-scene-3d-vec3",
            "visual-modifier-color",
        );
    let filename = value
        .file
        .as_deref()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    b.add(
        InspectorControl::new(ControlKind::ReadOnly, b.path("file"), "Model")
            .value(&filename)
            .tooltip(filename),
    );
    b.add(action_button(
        b.path("file/select"),
        "",
        if value.file.is_some() {
            "Replace model"
        } else {
            "Select model"
        },
        "folder-open-symbolic",
        InspectorControlAction::SelectObject3dModel { modifier_id },
    ));
    b.add(
        action_button(
            b.path("file/clear"),
            "",
            "Clear model",
            "window-close-symbolic",
            InspectorControlAction::ClearObject3dModel { modifier_id },
        )
        .tooltip("Clear model")
        .sensitive(value.file.is_some()),
    );
    add_transform_and_material(
        &mut b,
        &value.transform,
        &value.material,
        "edit-3d-object-normals",
    );
    b.finish(Some(modifier_id))
}

fn extract_object(effect: &mut ModifierEffect) -> Option<&mut Object3dModifier> {
    match effect {
        ModifierEffect::Scene3d(e) => match &mut **e {
            Scene3dModifierEffect::Object(v) => Some(&mut **v),
            _ => None,
        },
        _ => None,
    }
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_object_3d_model(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        path: &Path,
    ) -> Result<(), String> {
        let asset = shrimply_project_document::project::Asset::new(path);
        ika_3d::load_model(&asset.snapshot()?)?;
        self.edit_visual_modifier(
            target,
            modifier_id,
            "edit-3d-object-file",
            "3D object modifier is no longer available",
            extract_object,
            |v| {
                v.file = Some(asset);
                Ok(true)
            },
        )
    }

    pub fn clear_object_3d_model(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            modifier_id,
            "clear-3d-object-file",
            "3D object modifier is no longer available",
            extract_object,
            |v| {
                v.file = None;
                Ok(true)
            },
        )
    }
}
