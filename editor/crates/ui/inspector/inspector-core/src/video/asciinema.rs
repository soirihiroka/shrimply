use shrimply_project_document::project::{
    AsciinemaCursorStyle, AsciinemaItem, CodeTheme, VideoItem, VideoItemContent,
};

use crate::present::{SectionBuilder, fields, json_fields, num};
use crate::{ControlKind, InspectorControl, InspectorItem, InspectorRuntime};

const THEME_PATH: &str = "/content/theme";
const FONT_FAMILIES_PATH: &str = "/content/font_families";
const CURSOR_STYLE_PATH: &str = "/content/cursor_style";

pub(crate) fn card(asciinema: &AsciinemaItem, rt: InspectorRuntime) -> InspectorItem {
    let d = AsciinemaItem::default();
    let mut b = SectionBuilder::new("/content", rt)
        .commits(
            "edit-asciinema-scalar",
            "edit-asciinema-scalar",
            "edit-asciinema-color",
        )
        .scalar_width(9);

    b.add(
        InspectorControl::new(ControlKind::Selector, THEME_PATH, "Code theme")
            .value(asciinema.theme.as_str())
            .choices(
                CodeTheme::ALL
                    .iter()
                    .map(|t| t.as_str().to_owned())
                    .collect(),
                CodeTheme::ALL
                    .iter()
                    .map(|t| {
                        if *t == CodeTheme::Auto {
                            "Auto (Recording)"
                        } else {
                            t.label()
                        }
                        .to_owned()
                    })
                    .collect(),
            )
            .immediate_commit("edit-asciinema-theme"),
    )
    .add(
        InspectorControl::new(ControlKind::FontFamilies, FONT_FAMILIES_PATH, "Fonts")
            .value(
                serde_json::to_string(&asciinema.font_families)
                    .expect("asciinema font families must serialize"),
            )
            .immediate_commit("edit-asciinema-font"),
    );

    fields!(b, asciinema;
        f32 font_size => "Font size", num(4.0, 256.0, 0.5, 1, "px");
    );
    b.pct_f32(
        "line_height",
        "Line height",
        &asciinema.line_height,
        num(80.0, 400.0, 1.0, 0, "%"),
        Some((0.8, 4.0)),
    );
    fields!(b, asciinema;
        f32 padding => "Padding", num(0.0, 512.0, 1.0, 0, "px");
    );
    b.bool_tl("show_cursor", "Show cursor", &asciinema.show_cursor)
        .add(
            InspectorControl::new(ControlKind::Selector, CURSOR_STYLE_PATH, "Cursor style")
                .value(asciinema.cursor_style.as_str())
                .choices(
                    AsciinemaCursorStyle::ALL
                        .iter()
                        .map(|s| s.as_str().to_owned())
                        .collect(),
                    AsciinemaCursorStyle::ALL
                        .iter()
                        .map(|s| s.label().to_owned())
                        .collect(),
                )
                .immediate_commit("edit-asciinema-cursor-style"),
        )
        .bool_tl("cursor_blink", "Cursor blink", &asciinema.cursor_blink);

    InspectorItem::new("asciinema", "Asciinema", b.finish(None)).reset_video_fields(
        json_fields!("/content", d;
            theme, font_families, font_size, line_height, padding,
            show_cursor, cursor_style, cursor_blink
        ),
        "reset-asciinema",
    )
}

pub(super) fn set_field(
    item: &mut VideoItem,
    path: &str,
    value: &str,
) -> Option<Result<bool, String>> {
    let VideoItemContent::Asciinema(asciinema) = &mut item.content else {
        return None;
    };
    if path == FONT_FAMILIES_PATH {
        return Some(crate::generated::text::set_font_families(
            &mut asciinema.font_families,
            value,
        ));
    }
    None
}
