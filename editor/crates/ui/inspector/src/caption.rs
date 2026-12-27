use shrimply_project_document::project::{
    CaptionEdgeStyle as Edge, CaptionFont as Font, CaptionItem, CaptionWritingDirection as Dir,
    Color, HorizontalAlign as HAlign, Time, VerticalAlign as VAlign,
};

use crate::{ControlKind, InspectorControl, InspectorSection};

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
            .map(|&(_, k, l, icon)| (k.into(), l.into(), icon.map(str::to_string))),
    )
    .live_commit(EDIT_COMMIT)
}

fn number(path: &str, label: &str, value: u16, min: u16, max: u16) -> InspectorControl {
    InspectorControl::new(ControlKind::Number, path, label)
        .value(value.to_string())
        .number(crate::present::int_range(
            f64::from(min),
            f64::from(max),
            "%",
        ))
        .accepted_range(f64::from(min), f64::from(max))
        .integer()
        .width_characters(6)
        .live_commit(EDIT_COMMIT)
}

fn color(path: &str, label: &str, color: Color<u8>, tooltip: &'static str) -> InspectorControl {
    crate::present::color_control(path, label, color)
        .tooltip(tooltip)
        .live_commit(EDIT_COMMIT)
}

pub fn text_section(caption: &CaptionItem) -> InspectorSection {
    InspectorSection {
        controls: vec![
            InspectorControl::new(ControlKind::MultilineText, "/text", "Text")
                .value(&caption.text)
                .live_commit(EDIT_COMMIT),
            selector(
                "/writing_direction",
                "Writing",
                caption.writing_direction,
                &[
                    (Dir::Horizontal, "horizontal", "Horizontal", None),
                    (
                        Dir::VerticalRightToLeft,
                        "vertical_right_to_left",
                        "Vertical RTL",
                        None,
                    ),
                    (
                        Dir::VerticalLeftToRight,
                        "vertical_left_to_right",
                        "Vertical LTR",
                        None,
                    ),
                    (
                        Dir::RotatedLeftToRight,
                        "rotated_left_to_right",
                        "Rotated LTR",
                        None,
                    ),
                    (
                        Dir::RotatedRightToLeft,
                        "rotated_right_to_left",
                        "Rotated RTL",
                        None,
                    ),
                ],
            ),
        ],
    }
}

pub fn layout_section(caption: &CaptionItem) -> InspectorSection {
    let mut section = InspectorSection {
        controls: vec![
            selector(
                "/h_align",
                "H align",
                caption.h_align,
                &[
                    (HAlign::Left, "left", "Left", Some("text-left-symbolic")),
                    (
                        HAlign::Center,
                        "center",
                        "Center",
                        Some("text-center-symbolic"),
                    ),
                    (HAlign::Right, "right", "Right", Some("text-right-symbolic")),
                ],
            ),
            selector(
                "/v_align",
                "V align",
                caption.v_align,
                &[
                    (VAlign::Top, "top", "Top", Some("valign-start-symbolic")),
                    (
                        VAlign::Middle,
                        "middle",
                        "Middle",
                        Some("valign-center-symbolic"),
                    ),
                    (
                        VAlign::Bottom,
                        "bottom",
                        "Bottom",
                        Some("valign-end-symbolic"),
                    ),
                ],
            ),
            number(
                "/position_x",
                "Position X",
                u16::from(caption.position_x),
                0,
                100,
            ),
            number(
                "/position_y",
                "Position Y",
                u16::from(caption.position_y),
                0,
                100,
            ),
        ],
    };
    section.set_sensitive(caption.layout_enabled);
    section
}

pub fn appearance_section(caption: &CaptionItem) -> InspectorSection {
    let mut section = InspectorSection {
        controls: vec![
            number("/font_scale", "Font size", caption.font_scale, 75, 300),
            selector(
                "/font",
                "Font",
                caption.font,
                &[
                    (Font::Roboto, "roboto", "Roboto", None),
                    (
                        Font::MonospaceSerif,
                        "monospace_serif",
                        "Monospace Serif",
                        None,
                    ),
                    (Font::Serif, "serif", "Serif", None),
                    (
                        Font::MonospaceSans,
                        "monospace_sans",
                        "Monospace Sans",
                        None,
                    ),
                    (Font::Casual, "casual", "Casual", None),
                    (Font::Cursive, "cursive", "Cursive", None),
                    (
                        Font::SmallCapitals,
                        "small_capitals",
                        "Small Capitals",
                        None,
                    ),
                ],
            ),
            selector(
                "/edge_style",
                "Edge",
                caption.edge_style,
                &[
                    (Edge::None, "none", "None", None),
                    (Edge::HardShadow, "hard_shadow", "Hard shadow", None),
                    (Edge::Bevel, "bevel", "Bevel", None),
                    (Edge::Glow, "glow", "Glow / outline", None),
                    (Edge::SoftShadow, "soft_shadow", "Soft shadow", None),
                ],
            ),
            color(
                "/text_color",
                "Text color",
                caption.text_color,
                "Caption text color",
            ),
            color(
                "/background_color",
                "Background",
                caption.background_color,
                "Caption background color",
            ),
            color(
                "/edge_color",
                "Edge color",
                caption.edge_color,
                "Caption edge color",
            ),
        ],
    };
    section.set_sensitive(caption.styling_enabled);
    section
}
