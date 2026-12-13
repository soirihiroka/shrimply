use std::path::Path;

use serde::de::DeserializeOwned;
use shrimply_scene_3d::{MAX_IOR, MIN_IOR, MIN_ROUGHNESS, PbrMaterial, Transform3d};
use shrimply_visual_modifiers::{
    ModifierEffect,
    scene_3d::{Object3dModifier, Scene3dModifierEffect},
};

use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget, NumberSpec,
    present::{DEG_SYM, POS_3D, SectionBuilder, UNIT, enum_text, range},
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
    b.vec3("transform/position", "Position", &transform.position, POS_3D)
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

pub(super) fn set_field_value<T: PartialEq>(
    field: &mut T,
    next: Result<T, String>,
) -> Result<bool, String> {
    let next = next?;
    if *field == next {
        return Ok(false);
    }
    *field = next;
    Ok(true)
}

pub(super) fn enum_value<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(text.to_string()))
        .map_err(|error| error.to_string())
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
    let mut select = InspectorControl::new(ControlKind::Action, b.path("file/select"), "")
        .value(if value.file.is_some() {
            "Replace model"
        } else {
            "Select model"
        })
        .action(InspectorControlAction::SelectObject3dModel { modifier_id });
    select.prefix_icon = "folder-open-symbolic".to_string();
    b.add(select);
    let mut clear = InspectorControl::new(ControlKind::Action, b.path("file/clear"), "")
        .value("Clear model")
        .tooltip("Clear model")
        .sensitive(value.file.is_some())
        .action(InspectorControlAction::ClearObject3dModel { modifier_id });
    clear.prefix_icon = "window-close-symbolic".to_string();
    b.add(clear);
    add_transform_and_material(
        &mut b,
        &value.transform,
        &value.material,
        "edit-3d-object-normals",
    );
    b.finish(Some(modifier_id))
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
        let mut project = self.project.borrow_mut();
        object_mut(&mut project, target, modifier_id)?.file = Some(asset);
        shrimply_project_document::project::commit_edit(&project, "edit-3d-object-file");
        drop(project);
        super::refresh(&self.player_state);
        Ok(())
    }

    pub fn clear_object_3d_model(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        object_mut(&mut project, target, modifier_id)?.file = None;
        shrimply_project_document::project::commit_edit(&project, "clear-3d-object-file");
        drop(project);
        super::refresh(&self.player_state);
        Ok(())
    }
}

fn object_mut<'a>(
    project: &'a mut shrimply_project_document::project::Project,
    target: &InspectorTarget,
    modifier_id: uuid::Uuid,
) -> Result<&'a mut Object3dModifier, String> {
    project
        .video_item_mut(super::video_address(target)?)
        .and_then(|item| item.modifiers.iter_mut().find(|m| m.id == modifier_id))
        .and_then(|modifier| match &mut modifier.effect {
            ModifierEffect::Scene3d(effect) => match &mut **effect {
                Scene3dModifierEffect::Object(value) => Some(&mut **value),
                _ => None,
            },
            _ => None,
        })
        .ok_or_else(|| "3D object modifier is no longer available".to_string())
}
