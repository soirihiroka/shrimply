use shrimply_editor_state::player_state;
use shrimply_project_document::project::{
    AlphaMaskShape, VideoItem, VisualAlphaMask, VisualAlphaMaskTarget,
};
use shrimply_property_model::timeline_value::TimelineValue;

use crate::{
    InspectorControl, InspectorController, InspectorRuntime, InspectorSection, InspectorTarget,
    NumberConstraint, NumberSpec,
    item::{ControlPreviewFocus, PreviewFocusTarget},
    present::{choice, layered_scalar, layered_vec2, num, toggle},
};

pub const SHAPE_COMMIT: &str = "alpha-mask-shape";
pub const INVERT_COMMIT: &str = "invert-alpha-mask";
pub const VECTOR_COMMIT: &str = "visual-alpha-mask-vector";
pub const SCALAR_COMMIT: &str = "visual-alpha-mask-scalar";
pub const SHAPE_CHOICES: [(AlphaMaskShape, &str, &str); 3] = [
    (AlphaMaskShape::Rectangle, "rectangle", "Rectangle"),
    (AlphaMaskShape::Ellipse, "ellipse", "Ellipse"),
    (AlphaMaskShape::Polygon, "polygon", "Polygon"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct AlphaMaskPresentation {
    pub active: bool,
    pub section: InspectorSection,
}

pub fn presentation(
    mask: Option<&VisualAlphaMask>,
    base: &str,
    owner_id: Option<uuid::Uuid>,
    preview_focus: ControlPreviewFocus,
    runtime: InspectorRuntime,
) -> AlphaMaskPresentation {
    let active = mask.is_some_and(|mask| mask.enabled);
    let mut section = InspectorSection::default();
    let Some(mask) = mask.filter(|mask| mask.enabled) else {
        return AlphaMaskPresentation { active, section };
    };

    let shape_key = SHAPE_CHOICES
        .iter()
        .find_map(|(shape, value, _)| (*shape == mask.shape).then_some(*value))
        .expect("current alpha-mask shape must be a declared choice");
    let shape_opts: Vec<_> = SHAPE_CHOICES.iter().map(|&(_, v, l)| (v, l)).collect();
    section.add(choice(format!("{base}/shape"), "Shape", shape_key, &shape_opts, SHAPE_COMMIT));
    section.add(toggle(format!("{base}/invert"), "Invert", mask.invert, INVERT_COMMIT));
    let def = NumberSpec::default();
    section.add(layered_vec2(
        format!("{base}/center"),
        "Center",
        &mask.center,
        runtime,
        num(def.minimum, def.maximum, 0.01, 2, "x"),
        (["X", "Y"], false),
        VECTOR_COMMIT,
    ));
    section.add(layered_vec2(
        format!("{base}/size"),
        "Size",
        &mask.size,
        runtime,
        num(0.0, def.maximum, 0.01, 2, "x"),
        (["W", "H"], false),
        VECTOR_COMMIT,
    ));
    let pct = num(0.0, 100.0, 1.0, 1, "%");
    section.add(scalar_control(
        format!("{base}/rotation_degrees"),
        "Rotation",
        &mask.rotation_degrees,
        runtime,
        num(def.minimum, def.maximum, 1.0, 1, "°"),
        1.0,
    ));
    if mask.shape == AlphaMaskShape::Rectangle {
        section.add(scalar_control(format!("{base}/rounding"), "Roundness", &mask.rounding, runtime, pct, 100.0));
    }
    section.add(scalar_control(format!("{base}/feather"), "Feather", &mask.feather, runtime, pct, 100.0));
    if let Some(owner_id) = owner_id {
        section.set_target(owner_id);
    }
    section.set_preview_focus(preview_focus);
    AlphaMaskPresentation { active, section }
}

pub fn preview_focus(
    item_id: uuid::Uuid,
    target: VisualAlphaMaskTarget,
    mask: bool,
) -> ControlPreviewFocus {
    let (card_key, owner_id, facet) = match (target, mask) {
        (VisualAlphaMaskTarget::Compositing, true) => (
            "compositing".to_string(),
            item_id,
            shrimply_project_document::project::COMPOSITING_ALPHA_MASK_PREVIEW_FACET,
        ),
        (VisualAlphaMaskTarget::Compositing, false) => (
            "compositing".to_string(),
            item_id,
            shrimply_project_document::project::ITEM_PREVIEW_FACET,
        ),
        (VisualAlphaMaskTarget::Modifier(id), true) => (
            format!("modifier:{id}"),
            id,
            shrimply_project_document::project::MODIFIER_ALPHA_MASK_PREVIEW_FACET,
        ),
        (VisualAlphaMaskTarget::Modifier(id), false) => (
            format!("modifier:{id}"),
            id,
            shrimply_visual_modifiers::MODIFIER_PREVIEW_FACET,
        ),
    };
    ControlPreviewFocus::new(
        card_key,
        PreviewFocusTarget::target(shrimply_preview_provider_nori::PreviewTarget::new(
            owner_id, facet,
        )),
    )
}

impl InspectorController {
    pub fn set_alpha_mask_enabled(
        &self,
        target: &InspectorTarget,
        mask_target: VisualAlphaMaskTarget,
        enabled: bool,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(crate::timeline::video_item_address(target)?)
            .ok_or_else(|| "alpha-mask item is no longer available".to_string())?;
        target_path(item, mask_target)?;
        if enabled {
            if let Some(mask) = item.alpha_mask_mut(mask_target) {
                if mask.enabled {
                    return Ok(());
                }
                mask.enabled = true;
            } else if !item.set_alpha_mask(mask_target, Some(VisualAlphaMask::default())) {
                return Err("alpha-mask target is no longer available".to_string());
            }
        } else if item.alpha_mask(mask_target).is_none() {
            return Ok(());
        } else if !item.set_alpha_mask(mask_target, None) {
            return Err("alpha-mask target is no longer available".to_string());
        }
        shrimply_project_document::project::commit_edit(
            &project,
            if enabled {
                "add-alpha-mask"
            } else {
                "remove-alpha-mask"
            },
        );
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            crate::refresh::target_change(target, None, true),
        );
        Ok(())
    }

    pub fn set_alpha_mask_shape(
        &self,
        target: &InspectorTarget,
        mask_target: VisualAlphaMaskTarget,
        shape: AlphaMaskShape,
    ) -> Result<(), String> {
        self.edit_alpha_mask(target, mask_target, SHAPE_COMMIT, |mask| {
            if mask.shape == shape {
                return false;
            }
            mask.shape = shape;
            true
        })
    }

    pub fn set_alpha_mask_inverted(
        &self,
        target: &InspectorTarget,
        mask_target: VisualAlphaMaskTarget,
        invert: bool,
    ) -> Result<(), String> {
        self.edit_alpha_mask(target, mask_target, INVERT_COMMIT, |mask| {
            if mask.invert == invert {
                return false;
            }
            mask.invert = invert;
            true
        })
    }

    fn edit_alpha_mask(
        &self,
        target: &InspectorTarget,
        mask_target: VisualAlphaMaskTarget,
        commit_name: &'static str,
        edit: impl FnOnce(&mut VisualAlphaMask) -> bool,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(crate::timeline::video_item_address(target)?)
            .ok_or_else(|| "alpha-mask item is no longer available".to_string())?;
        target_path(item, mask_target)?;
        let mask = item
            .alpha_mask_mut(mask_target)
            .filter(|mask| mask.enabled)
            .ok_or_else(|| "alpha mask is no longer enabled".to_string())?;
        if !edit(mask) {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, commit_name);
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            crate::refresh::target_change(target, None, true),
        );
        Ok(())
    }
}

fn target_path(
    item: &VideoItem,
    target: VisualAlphaMaskTarget,
) -> Result<(String, Option<uuid::Uuid>), String> {
    match target {
        VisualAlphaMaskTarget::Compositing => Ok(("/compositing/alpha_mask".to_string(), None)),
        VisualAlphaMaskTarget::Modifier(id) => item
            .modifiers
            .iter()
            .position(|modifier| modifier.id == id)
            .map(|index| (format!("/modifiers/{index}/alpha_mask"), Some(id)))
            .ok_or_else(|| "alpha-mask modifier is no longer available".to_string()),
    }
}

fn scalar_control(
    path: String,
    label: &'static str,
    timeline: &TimelineValue<f32>,
    runtime: InspectorRuntime,
    number: NumberSpec,
    display_multiplier: f64,
) -> InspectorControl {
    let defaults = NumberSpec::default();
    let constraint = NumberConstraint {
        minimum: (number.minimum != defaults.minimum).then_some(number.minimum / display_multiplier),
        maximum: (number.maximum != defaults.maximum).then_some(number.maximum / display_multiplier),
        ..NumberConstraint::default()
    };
    let control = layered_scalar(path, label, timeline, runtime, number, 8, SCALAR_COMMIT)
        .number_constraint(constraint);
    if display_multiplier == 1.0 {
        control
    } else {
        control.scale_number_display(display_multiplier)
    }
}
