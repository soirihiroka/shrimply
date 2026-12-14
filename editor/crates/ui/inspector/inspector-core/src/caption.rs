use shrimply_project_document::project::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, Color, HorizontalAlign,
    Time, VerticalAlign,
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
            .map(|&(_, k, l, icon)| (k.to_string(), l.to_string(), icon.map(str::to_string))),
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
    InspectorControl::new(ControlKind::Color, path, label)
        .components(
            [color.r, color.g, color.b, color.a]
                .map(|c| c.to_string())
                .to_vec(),
        )
        .tooltip(tooltip)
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
            (
                CaptionWritingDirection::Horizontal,
                "horizontal",
                "Horizontal",
                None,
            ),
            (
                CaptionWritingDirection::VerticalRightToLeft,
                "vertical_right_to_left",
                "Vertical RTL",
                None,
            ),
            (
                CaptionWritingDirection::VerticalLeftToRight,
                "vertical_left_to_right",
                "Vertical LTR",
                None,
            ),
            (
                CaptionWritingDirection::RotatedLeftToRight,
                "rotated_left_to_right",
                "Rotated LTR",
                None,
            ),
            (
                CaptionWritingDirection::RotatedRightToLeft,
                "rotated_right_to_left",
                "Rotated RTL",
                None,
            ),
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
            (
                HorizontalAlign::Left,
                "left",
                "Left",
                Some("text-left-symbolic"),
            ),
            (
                HorizontalAlign::Center,
                "center",
                "Center",
                Some("text-center-symbolic"),
            ),
            (
                HorizontalAlign::Right,
                "right",
                "Right",
                Some("text-right-symbolic"),
            ),
        ],
    ));
    section.add(selector(
        "/v_align",
        "V align",
        caption.v_align,
        &[
            (
                VerticalAlign::Top,
                "top",
                "Top",
                Some("valign-start-symbolic"),
            ),
            (
                VerticalAlign::Middle,
                "middle",
                "Middle",
                Some("valign-center-symbolic"),
            ),
            (
                VerticalAlign::Bottom,
                "bottom",
                "Bottom",
                Some("valign-end-symbolic"),
            ),
        ],
    ));
    section.add(number(
        "/position_x",
        "Position X",
        u16::from(caption.position_x),
        0,
        100,
    ));
    section.add(number(
        "/position_y",
        "Position Y",
        u16::from(caption.position_y),
        0,
        100,
    ));
    section.set_sensitive(caption.layout_enabled);
    section
}

pub fn appearance_section(caption: &CaptionItem) -> InspectorSection {
    let mut section = InspectorSection::default();
    section.add(number(
        "/font_scale",
        "Font size",
        caption.font_scale,
        75,
        300,
    ));
    section.add(selector(
        "/font",
        "Font",
        caption.font,
        &[
            (CaptionFont::Roboto, "roboto", "Roboto", None),
            (
                CaptionFont::MonospaceSerif,
                "monospace_serif",
                "Monospace Serif",
                None,
            ),
            (CaptionFont::Serif, "serif", "Serif", None),
            (
                CaptionFont::MonospaceSans,
                "monospace_sans",
                "Monospace Sans",
                None,
            ),
            (CaptionFont::Casual, "casual", "Casual", None),
            (CaptionFont::Cursive, "cursive", "Cursive", None),
            (
                CaptionFont::SmallCapitals,
                "small_capitals",
                "Small Capitals",
                None,
            ),
        ],
    ));
    section.add(selector(
        "/edge_style",
        "Edge",
        caption.edge_style,
        &[
            (CaptionEdgeStyle::None, "none", "None", None),
            (
                CaptionEdgeStyle::HardShadow,
                "hard_shadow",
                "Hard shadow",
                None,
            ),
            (CaptionEdgeStyle::Bevel, "bevel", "Bevel", None),
            (CaptionEdgeStyle::Glow, "glow", "Glow / outline", None),
            (
                CaptionEdgeStyle::SoftShadow,
                "soft_shadow",
                "Soft shadow",
                None,
            ),
        ],
    ));
    section.add(color(
        "/text_color",
        "Text color",
        caption.text_color,
        "Caption text color",
    ));
    section.add(color(
        "/background_color",
        "Background",
        caption.background_color,
        "Caption background color",
    ));
    section.add(color(
        "/edge_color",
        "Edge color",
        caption.edge_color,
        "Caption edge color",
    ));
    section.set_sensitive(caption.styling_enabled);
    section
}
