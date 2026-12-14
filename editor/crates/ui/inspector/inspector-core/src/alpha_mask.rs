use shrimply_project_document::project::{AlphaMaskShape, VisualAlphaMask, VisualAlphaMaskTarget};

use crate::{
    InspectorController, InspectorRuntime, InspectorTarget, NumberSpec,
    item::{ControlPreviewFocus, PreviewFocusTarget},
    present::{SectionBuilder, num},
};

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

    let def = NumberSpec::default();
    let pct = num(0.0, 100.0, 1.0, 1, "%");
    let mut b = SectionBuilder::new(base, runtime).commits(
        "visual-alpha-mask-scalar",
        "visual-alpha-mask-vector",
        "",
    );
    b.enum_choice(
        "shape",
        "Shape",
        mask.shape,
        &[
            (AlphaMaskShape::Rectangle, "Rectangle"),
            (AlphaMaskShape::Ellipse, "Ellipse"),
            (AlphaMaskShape::Polygon, "Polygon"),
        ],
        "alpha-mask-shape",
    )
    .toggle("invert", "Invert", mask.invert, "invert-alpha-mask")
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
    .f32_c(
        "rotation_degrees",
        "Rotation",
        &mask.rotation_degrees,
        num(def.minimum, def.maximum, 1.0, 1, "°"),
    );
    if mask.shape == AlphaMaskShape::Rectangle {
        b.pct_f32(
            "rounding",
            "Roundness",
            &mask.rounding,
            pct,
            Some((0.0, 1.0)),
        );
    }
    b.pct_f32("feather", "Feather", &mask.feather, pct, Some((0.0, 1.0)));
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
    use shrimply_project_document::project as p;
    let (card_key, owner_id, facet) = match (target, mask) {
        (VisualAlphaMaskTarget::Compositing, true) => (
            "compositing".into(),
            item_id,
            p::COMPOSITING_ALPHA_MASK_PREVIEW_FACET,
        ),
        (VisualAlphaMaskTarget::Compositing, false) => {
            ("compositing".into(), item_id, p::ITEM_PREVIEW_FACET)
        }
        (VisualAlphaMaskTarget::Modifier(id), true) => (
            format!("modifier:{id}"),
            id,
            p::MODIFIER_ALPHA_MASK_PREVIEW_FACET,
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
