use crate::{
    InspectorControlAction as Action, InspectorController, InspectorRuntime, InspectorSection,
    InspectorTarget,
    present::{SectionBuilder, action_button, choice, range, transform_section},
};
use shrimply_visual_modifiers::{ModifierEffect, inochi::Inochi2DModifier};
use uuid::Uuid;

pub(super) fn presentation(
    model: &Inochi2DModifier,
    index: usize,
    modifier_id: Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect"), runtime);
    let label = model
        .file
        .as_deref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("Select model");
    b.add(action_button(
        b.path("file/select"),
        "Model",
        label,
        "folder-open-symbolic",
        Action::SelectPuppet { modifier_id },
    ));
    b.add(
        choice(
            b.path("server"),
            "Capture server",
            model.server.as_ref(),
            &[("", "Localhost")],
            "edit-puppet-server",
        )
        .action(Action::SetPuppetServer { modifier_id }),
    );
    b.bool_tl("physics", "Physics", &model.physics).f32(
        "strength",
        "Expression strength",
        &model.strength,
        range(0., 2., "x"),
    );
    let transform = transform_section(
        b.path("transform"),
        &model.transform,
        runtime,
        Some(modifier_id),
    );
    let mut section = b.finish(Some(modifier_id));
    section.controls.extend(transform.controls);
    section
}

impl InspectorController {
    pub(crate) fn edit_puppet(
        &self,
        target: &InspectorTarget,
        id: Uuid,
        edit: impl FnOnce(&mut Inochi2DModifier),
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            id,
            "edit-inochi2d",
            "Inochi2D modifier is no longer available",
            |effect| match effect {
                ModifierEffect::Inochi2D(v) => Some(v.as_mut()),
                _ => None,
            },
            |v| {
                edit(v);
                Ok(true)
            },
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_puppet(
        &self,
        target: &InspectorTarget,
        id: Uuid,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let asset = Inochi2DModifier::checked_model(shrimply_asset::Asset::new(path))?;
        self.edit_puppet(target, id, |v| v.file = Some(asset))
    }
}
