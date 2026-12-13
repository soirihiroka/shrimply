use shrimply_project_document::project::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, Color, HorizontalAlign,
    ItemAddress, Time, VerticalAlign,
};

use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorSection,
    InspectorTarget, NumberSpec,
    model::{EditKind, parsed_value, target_value},
};

pub const EDIT_COMMIT: &str = "caption";

pub fn default_caption() -> CaptionItem {
    CaptionItem::new(Time::ZERO, Time::ZERO, String::new())
}

fn selector<T: Copy + Eq>(
    path: &str,
    label: &str,
    selected: T,
    choices: &[(T, &str, &str, Option<&str>)],
) -> InspectorControl {
    let key = choices
        .iter()
        .find(|(v, ..)| *v == selected)
        .expect("caption value must have a declared choice")
        .1;
    crate::selector::step_selector(
        path,
        label,
        key,
        choices
            .iter()
            .map(|&(_, k, l, icon)| (k.to_string(), l.to_string(), icon.map(str::to_string))),
    )
    .live_commit(EDIT_COMMIT)
}

fn number(path: &str, label: &str, value: u16, min: u16, max: u16) -> InspectorControl {
    InspectorControl::new(ControlKind::Number, path, label)
        .value(value.to_string())
        .number(NumberSpec {
            minimum: f64::from(min),
            maximum: f64::from(max),
            drag_step: 1.0,
            digits: 0,
            unit: "%",
        })
        .accepted_range(f64::from(min), f64::from(max))
        .width_characters(6)
        .live_commit(EDIT_COMMIT)
}

fn color(path: &str, label: &str, color: Color<u8>) -> InspectorControl {
    InspectorControl::new(ControlKind::Color, path, label)
        .components(
            [color.r, color.g, color.b, color.a]
                .map(|c| c.to_string())
                .to_vec(),
        )
        .tooltip("Caption text color")
        .live_commit(EDIT_COMMIT)
}

pub fn text_section(caption: &CaptionItem) -> InspectorSection {
    let mut section = InspectorSection::default();
    section.add(
        InspectorControl::new(ControlKind::MultilineText, "/text", "Text")
            .value(&caption.text)
            .live_commit(EDIT_COMMIT),
    );
    section.add(selector(
        "/writing_direction",
        "Writing",
        caption.writing_direction,
        &[
            (CaptionWritingDirection::Horizontal, "horizontal", "Horizontal", None),
            (CaptionWritingDirection::VerticalRightToLeft, "vertical_right_to_left", "Vertical RTL", None),
            (CaptionWritingDirection::VerticalLeftToRight, "vertical_left_to_right", "Vertical LTR", None),
            (CaptionWritingDirection::RotatedLeftToRight, "rotated_left_to_right", "Rotated LTR", None),
            (CaptionWritingDirection::RotatedRightToLeft, "rotated_right_to_left", "Rotated RTL", None),
        ],
    ));
    section
}

pub fn layout_section(caption: &CaptionItem) -> InspectorSection {
    let mut section = InspectorSection::default();
    section.add(selector(
        "/h_align",
        "H align",
        caption.h_align,
        &[
            (HorizontalAlign::Left, "left", "Left", Some("text-left-symbolic")),
            (HorizontalAlign::Center, "center", "Center", Some("text-center-symbolic")),
            (HorizontalAlign::Right, "right", "Right", Some("text-right-symbolic")),
        ],
    ));
    section.add(selector(
        "/v_align",
        "V align",
        caption.v_align,
        &[
            (VerticalAlign::Top, "top", "Top", Some("valign-start-symbolic")),
            (VerticalAlign::Middle, "middle", "Middle", Some("valign-center-symbolic")),
            (VerticalAlign::Bottom, "bottom", "Bottom", Some("valign-end-symbolic")),
        ],
    ));
    section.add(number("/position_x", "Position X", u16::from(caption.position_x), 0, 100));
    section.add(number("/position_y", "Position Y", u16::from(caption.position_y), 0, 100));
    section.set_sensitive(caption.layout_enabled);
    section
}

pub fn appearance_section(caption: &CaptionItem) -> InspectorSection {
    let mut section = InspectorSection::default();
    section.add(number("/font_scale", "Font size", caption.font_scale, 75, 300));
    section.add(selector(
        "/font",
        "Font",
        caption.font,
        &[
            (CaptionFont::Roboto, "roboto", "Roboto", None),
            (CaptionFont::MonospaceSerif, "monospace_serif", "Monospace Serif", None),
            (CaptionFont::Serif, "serif", "Serif", None),
            (CaptionFont::MonospaceSans, "monospace_sans", "Monospace Sans", None),
            (CaptionFont::Casual, "casual", "Casual", None),
            (CaptionFont::Cursive, "cursive", "Cursive", None),
            (CaptionFont::SmallCapitals, "small_capitals", "Small Capitals", None),
        ],
    ));
    section.add(selector(
        "/edge_style",
        "Edge",
        caption.edge_style,
        &[
            (CaptionEdgeStyle::None, "none", "None", None),
            (CaptionEdgeStyle::HardShadow, "hard_shadow", "Hard shadow", None),
            (CaptionEdgeStyle::Bevel, "bevel", "Bevel", None),
            (CaptionEdgeStyle::Glow, "glow", "Glow / outline", None),
            (CaptionEdgeStyle::SoftShadow, "soft_shadow", "Soft shadow", None),
        ],
    ));
    section.add(color("/text_color", "Text color", caption.text_color));
    section.add(color("/background_color", "Background", caption.background_color));
    section.add(color("/edge_color", "Edge color", caption.edge_color));
    section.set_sensitive(caption.styling_enabled);
    section
}

impl InspectorController {
    pub(crate) fn set_caption_control_value(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        text: &str,
    ) -> Option<Result<(), String>> {
        if !matches!(target, InspectorTarget::Item(ItemAddress::Caption { .. }))
            || control.commit_name != EDIT_COMMIT
        {
            return None;
        }
        Some((|| {
            let replacement = {
                let project = self.project.borrow();
                let root = target_value(&project, target)
                    .ok_or("caption is no longer available")?
                    .1;
                let current = root
                    .pointer(&control.path)
                    .ok_or("caption field is no longer available")?;
                if control.kind == ControlKind::Number {
                    let value = text.parse::<f64>().map_err(|_| "invalid caption number")?;
                    if !value.is_finite() {
                        return Err("caption number must be finite".into());
                    }
                    serde_json::Value::from(control.store_number(value) as u16)
                } else {
                    parsed_value(current, text)?
                }
            };
            self.replace_value_with_commit(
                target,
                EditKind::Live,
                &control.path,
                replacement,
                None,
                if control.kind == ControlKind::MultilineText {
                    InspectorCommit::Deferred
                } else {
                    InspectorCommit::Coalesced(EDIT_COMMIT)
                },
            )
        })())
    }

    pub(crate) fn set_caption_control_components(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        values: &[f64],
    ) -> Option<Result<(), String>> {
        if !matches!(target, InspectorTarget::Item(ItemAddress::Caption { .. }))
            || control.kind != ControlKind::Color
            || control.commit_name != EDIT_COMMIT
        {
            return None;
        }
        Some((|| {
            let [red, green, blue, alpha] = values else {
                return Err("caption color needs four components".into());
            };
            if values
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=f64::from(u8::MAX)).contains(v))
            {
                return Err("caption color components must be between 0 and 255".into());
            }
            self.replace_value_with_commit(
                target,
                EditKind::Live,
                &control.path,
                serde_json::to_value(Color::from_rgba(
                    *red as u8,
                    *green as u8,
                    *blue as u8,
                    *alpha as u8,
                ))
                .expect("caption color must serialize"),
                None,
                InspectorCommit::Coalesced(EDIT_COMMIT),
            )
        })())
    }

    pub(crate) fn commit_caption_control(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Option<Result<(), String>> {
        if !matches!(target, InspectorTarget::Item(ItemAddress::Caption { .. }))
            || control.commit_name != EDIT_COMMIT
        {
            return None;
        }
        Some((|| {
            let project = self.project.borrow();
            target_value(&project, target)
                .and_then(|(_, root)| root.pointer(&control.path).cloned())
                .ok_or("caption field is no longer available")?;
            if control.kind == ControlKind::MultilineText {
                shrimply_project_document::project::commit_edit(&project, EDIT_COMMIT);
            }
            Ok(())
        })())
    }
}
