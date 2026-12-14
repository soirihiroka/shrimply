use std::path::Path;

use shrimply_scene_3d::{MAX_IOR, MIN_IOR, MIN_ROUGHNESS, PbrMaterial, Transform3d};
use shrimply_visual_modifiers::{
    ModifierEffect,
    scene_3d::{Object3dModifier, Scene3dModifierEffect},
};

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget, NumberSpec,
    present::{DEG_SYM, POS_3D, SectionBuilder, UNIT, action_button, enum_text, range},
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
    let scale = NumberSpec {
        minimum: 0.0,
        ..POS_3D
    };
    b.vec3(
        "transform/position",
        "Position",
        &transform.position,
        POS_3D,
    )
    .vec3("transform/anchor", "Anchor", &transform.anchor, POS_3D)
    .vec3(
        "transform/rotation_degrees",
        "Rotation",
        &transform.rotation_degrees,
        DEG_SYM,
    )
    .vec3_locked("transform/scale", "Scale", &transform.scale, scale, true)
    .color("material/base_color", "Base color", &material.base_color);
    for (field, label, tl, spec) in [
        ("metallic", "Metallic", &material.metallic, UNIT),
        (
            "roughness",
            "Roughness",
            &material.roughness,
            range(f64::from(MIN_ROUGHNESS), 1.0, ""),
        ),
        ("subsurface", "Subsurface", &material.subsurface, UNIT),
        ("clearcoat", "Clearcoat", &material.clearcoat, UNIT),
        ("sheen", "Sheen", &material.sheen, UNIT),
        ("transmission", "Transmission", &material.transmission, UNIT),
        (
            "ior",
            "Index of refraction",
            &material.ior,
            range(f64::from(MIN_IOR), f64::from(MAX_IOR), ""),
        ),
    ] {
        b.f32(&format!("material/{field}"), label, tl, spec);
    }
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
        .map(|name| name.to_string_lossy().into_owned())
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
    pub fn set_object_3d_model(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        path: &Path,
    ) -> Result<(), String> {
        let asset = shrimply_project_document::project::Asset::new(path);
        shrimply_scene_3d::load_model(&asset.snapshot()?)?;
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
