use shrimply_project_document::project::{AlphaMaskShape, VisualAlphaMask, VisualAlphaMaskTarget};

use crate::{
    InspectorController, InspectorRuntime, InspectorTarget, NumberConstraint, NumberMapping,
    NumberSpec,
    item::{ControlPreviewFocus, PreviewFocusTarget},
    present::{SectionBuilder, num},
};

const SHAPE_COMMIT: &str = "alpha-mask-shape";
const INVERT_COMMIT: &str = "invert-alpha-mask";
const VECTOR_COMMIT: &str = "visual-alpha-mask-vector";
const SCALAR_COMMIT: &str = "visual-alpha-mask-scalar";
const SHAPE_CHOICES: [(AlphaMaskShape, &str, &str); 3] = [
    (AlphaMaskShape::Rectangle, "rectangle", "Rectangle"),
    (AlphaMaskShape::Ellipse, "ellipse", "Ellipse"),
    (AlphaMaskShape::Polygon, "polygon", "Polygon"),
];

pub(crate) fn attach(
    mut item: crate::InspectorItem,
    target: VisualAlphaMaskTarget,
    mask: Option<&VisualAlphaMask>,
    base: &str,
    owner_id: Option<uuid::Uuid>,
    preview_focus: ControlPreviewFocus,
    runtime: InspectorRuntime,
) -> crate::InspectorItem {
    let active = mask.is_some_and(|mask| mask.enabled);
    item.button_toggle = Some(crate::item::HeaderButtonToggle {
        icon: "edit-select-all-symbolic",
        active,
        tooltip: "Mask",
        activate: crate::document::InspectorToggleAction::AlphaMask(target),
    });
    let Some(mask) = mask.filter(|mask| mask.enabled) else {
        return item;
    };

    let shape_key = SHAPE_CHOICES
        .iter()
        .find_map(|(shape, value, _)| (*shape == mask.shape).then_some(*value))
        .expect("current alpha-mask shape must be a declared choice");
    let shape_opts: Vec<_> = SHAPE_CHOICES.iter().map(|&(_, v, l)| (v, l)).collect();
    let def = NumberSpec::default();
    let pct = num(0.0, 100.0, 1.0, 1, "%");
    let mut b = SectionBuilder::new(base, runtime).commits(SCALAR_COMMIT, VECTOR_COMMIT, "");
    b.choice("shape", "Shape", shape_key, &shape_opts, SHAPE_COMMIT)
        .toggle("invert", "Invert", mask.invert, INVERT_COMMIT)
        .vec2(
            "center",
            "Center",
            &mask.center,
            num(def.minimum, def.maximum, 0.01, 2, "x"),
            false,
        )
        .vec2_prefixes(
            "size",
            "Size",
            &mask.size,
            num(0.0, def.maximum, 0.01, 2, "x"),
            ["W", "H"],
            false,
        )
        .f32_mapped(
            "rotation_degrees",
            "Rotation",
            &mask.rotation_degrees,
            num(def.minimum, def.maximum, 1.0, 1, "°"),
            NumberMapping::Linear,
            true,
            false,
        );
    for (include, field, label, tl) in [
        (
            mask.shape == AlphaMaskShape::Rectangle,
            "rounding",
            "Roundness",
            &mask.rounding,
        ),
        (true, "feather", "Feather", &mask.feather),
    ] {
        if include {
            b.add(
                crate::present::layered_scalar(
                    b.path(field),
                    label,
                    tl,
                    runtime,
                    pct,
                    8,
                    SCALAR_COMMIT,
                )
                .number_constraint(NumberConstraint {
                    minimum: Some(0.0),
                    maximum: Some(1.0),
                    integer: false,
                })
                .scale_number_display(100.0),
            );
        }
    }
    let mut section = b.finish(owner_id);
    section.set_preview_focus(preview_focus);
    item.section.controls.extend(section.controls);
    item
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
        let commit = if enabled {
            "add-alpha-mask"
        } else {
            "remove-alpha-mask"
        };
        self.edit_video_item(target, commit, true, |item| {
            if let VisualAlphaMaskTarget::Modifier(id) = mask_target
                && !item.modifiers.iter().any(|m| m.id == id)
            {
                return Err("alpha-mask modifier is no longer available".into());
            }
            if enabled {
                if let Some(mask) = item.alpha_mask_mut(mask_target) {
                    if mask.enabled {
                        return Ok(false);
                    }
                    mask.enabled = true;
                } else if !item.set_alpha_mask(mask_target, Some(VisualAlphaMask::default())) {
                    return Err("alpha-mask target is no longer available".into());
                }
            } else if item.alpha_mask(mask_target).is_none() {
                return Ok(false);
            } else if !item.set_alpha_mask(mask_target, None) {
                return Err("alpha-mask target is no longer available".into());
            }
            Ok(true)
        })
    }
}
