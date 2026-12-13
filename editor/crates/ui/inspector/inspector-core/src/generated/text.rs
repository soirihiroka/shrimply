use shrimply_project_document::project::{
    CanvasSize, TEXT_APPEARANCE_PREVIEW_FACET, TextItem, Time, VideoItem, VideoItemContent,
};
use shrimply_property_model::{Color, FontFamily, FontVariation, timeline_value::TimelineValue};

use crate::present::{SectionBuilder, json, layered_scalar, layered_text, min_px, num};
use crate::{
    ControlKind, InspectorControl, InspectorRuntime, NumberSpec, TextKeyframeCommits, VideoCard,
};

pub const FONT_EDIT_COMMIT: &str = "edit-text-font";
pub const SCALAR_EDIT_COMMIT: &str = "edit-text-scalar";
pub const TEXT_PATH: &str = "/content/text";
pub const FONT_FAMILIES_PATH: &str = "/content/font_families";
pub const HORIZONTAL_ALIGN_PATH: &str = "/content/h_align";
pub const VERTICAL_ALIGN_PATH: &str = "/content/v_align";
pub const DIRECTION_PATH: &str = "/content/direction";
pub const FONT_STYLE_PATH: &str = "/content/font_style";

const TEXT_KEYFRAME_COMMITS: TextKeyframeCommits = TextKeyframeCommits {
    toggle: "text-keyframes",
    add: "add-text-keyframe",
    delete: "delete-text-keyframe",
    move_keyframe: "move-text-keyframe",
    paste: "paste-text-keyframes",
    interpolation: "text-interpolation",
    text_interpolation: "text-change-interpolation",
};

pub fn cards(
    text: &TextItem,
    canvas_size: CanvasSize,
    rt: InspectorRuntime,
    default_font: Option<&FontFamily>,
) -> [VideoCard; 2] {
    let VideoItemContent::Text(mut default) =
        VideoItem::text_item(canvas_size, Time::ZERO, Time::ZERO).content
    else {
        unreachable!("text item constructor must create text content")
    };
    if let Some(font) = default_font {
        default.font_families = vec![font.clone()];
    }
    [
        content_card(text, &default, rt),
        appearance_card(text, &default, rt),
    ]
}

fn builder(rt: InspectorRuntime) -> SectionBuilder {
    SectionBuilder::new("/content", rt)
        .commits(
            SCALAR_EDIT_COMMIT,
            "edit-text-background-padding",
            "edit-text-color",
        )
        .scalar_width(9)
}

fn content_card(t: &TextItem, d: &TextItem, rt: InspectorRuntime) -> VideoCard {
    let mut b = builder(rt);
    b.add(layered_text(
        TEXT_PATH,
        "Text",
        &t.text,
        rt,
        "edit-text-item",
        "text-expression",
        TEXT_KEYFRAME_COMMITS,
    ))
    .add(
        InspectorControl::new(ControlKind::FontFamilies, FONT_FAMILIES_PATH, "Fonts")
            .value(
                serde_json::to_string(&t.font_families).expect("text font families must serialize"),
            )
            .immediate_commit("edit-text-font"),
    )
    .step(
        "h_align",
        "Align",
        &t.h_align,
        "edit-text-horizontal-align",
        false,
    )
    .step(
        "v_align",
        "Vertical",
        &t.v_align,
        "edit-text-vertical-align",
        false,
    )
    .step(
        "direction",
        "Direction",
        &t.direction,
        "edit-text-direction",
        false,
    );
    VideoCard::new("text", "Text", b.finish(None)).reset_fields(
        [
            (FONT_FAMILIES_PATH, json(&d.font_families)),
            (HORIZONTAL_ALIGN_PATH, json(&d.h_align)),
            (VERTICAL_ALIGN_PATH, json(&d.v_align)),
            (DIRECTION_PATH, json(&d.direction)),
        ],
        "reset-text-content",
    )
}

fn appearance_card(t: &TextItem, d: &TextItem, rt: InspectorRuntime) -> VideoCard {
    let mut b = builder(rt);
    let px0 = min_px(0.0);
    b.f32("font_size", "Font size", &t.font_size, min_px(1.0))
        .f32(
            "font_weight",
            "Font weight",
            &t.font_weight,
            num(1.0, 1000.0, 10.0, 0, ""),
        )
        .f32(
            "tracking",
            "Tracking",
            &t.tracking,
            num(-1_000_000.0, 1_000_000.0, 0.1, 1, "px"),
        )
        .add(
            layered_scalar(
                "/content/line_height",
                "Line height",
                &t.line_height,
                rt,
                num(1.0, 1_000_000.0, 1.0, 0, "%"),
                9,
                SCALAR_EDIT_COMMIT,
            )
            .scale_number_display(100.0),
        )
        .step(
            "font_style",
            "Style",
            &t.font_style,
            "edit-text-font-style",
            false,
        );
    add_font_variation_controls(
        &mut b,
        &t.font_families,
        &t.font_variations,
        "edit-text-font-variation",
        true,
    );
    b.color("color", "Color", &t.color)
        .color("background_color", "Background fill", &t.background_color)
        .f32(
            "background_roundness",
            "Background roundness",
            &t.background_roundness,
            px0,
        )
        .vec2(
            "background_padding",
            "Background padding",
            &t.background_padding,
            px0,
            false,
        )
        .color("outline_color", "Outline", &t.outline_color)
        .f32("outline_width", "Outline width", &t.outline_width, px0)
        .color("shadow_color", "Shadow color", &t.shadow_color)
        .f32(
            "shadow_distance",
            "Shadow distance",
            &t.shadow_distance,
            px0,
        )
        .f32(
            "shadow_direction_degrees",
            "Shadow direction",
            &t.shadow_direction_degrees,
            num(-1_000_000.0, 1_000_000.0, 1.0, 0, "deg"),
        )
        .f32("shadow_width", "Shadow width", &t.shadow_width, px0)
        .f32("shadow_blur", "Shadow blur", &t.shadow_blur, px0);
    VideoCard::new("text-appearance", "Appearance", b.finish(None))
        .reset_fields(
            [
                ("/content/font_size", json(&d.font_size)),
                ("/content/font_weight", json(&d.font_weight)),
                ("/content/tracking", json(&d.tracking)),
                ("/content/line_height", json(&d.line_height)),
                (FONT_STYLE_PATH, json(&d.font_style)),
                ("/content/font_variations", json(&d.font_variations)),
                ("/content/color", json(&d.color)),
                ("/content/background_color", json(&d.background_color)),
                (
                    "/content/background_roundness",
                    json(&d.background_roundness),
                ),
                ("/content/background_padding", json(&d.background_padding)),
                ("/content/outline_color", json(&d.outline_color)),
                ("/content/outline_width", json(&d.outline_width)),
                ("/content/shadow_color", json(&d.shadow_color)),
                ("/content/shadow_distance", json(&d.shadow_distance)),
                (
                    "/content/shadow_direction_degrees",
                    json(&d.shadow_direction_degrees),
                ),
                ("/content/shadow_width", json(&d.shadow_width)),
                ("/content/shadow_blur", json(&d.shadow_blur)),
            ],
            "reset-text-appearance",
        )
        .preview_facet(TEXT_APPEARANCE_PREVIEW_FACET)
}

pub(crate) fn font_axes_for(families: &[FontFamily]) -> Vec<crate::font_cache::FontAxis> {
    let Some(family) = families.first() else {
        return Vec::new();
    };
    crate::font_cache::capabilities(family)
        .axes
        .into_iter()
        .filter(|axis| !matches!(axis.tag.as_str(), "wght" | "ital"))
        .collect()
}

pub(crate) fn add_font_variation_controls(
    b: &mut SectionBuilder,
    families: &[FontFamily],
    variations: &[FontVariation],
    commit: &'static str,
    with_tooltip: bool,
) {
    for axis in font_axes_for(families) {
        let current = variations
            .iter()
            .find(|v| v.axis == axis.tag)
            .map_or(axis.default, |v| v.value);
        let mut control = InspectorControl::new(
            ControlKind::Number,
            b.path(&format!("font_variations/{}", axis.tag)),
            axis.tag.clone(),
        )
        .value(current.to_string())
        .number(NumberSpec {
            minimum: f64::from(axis.minimum),
            maximum: f64::from(axis.maximum),
            drag_step: f64::from(((axis.maximum - axis.minimum).abs() / 100.0).max(0.01)),
            digits: 2,
            unit: "",
        })
        .immediate_commit(commit);
        if with_tooltip {
            control = control.tooltip(format!("{} variation axis", axis.tag));
        }
        b.add(control);
    }
}

pub fn is_timeline_path(path: &str) -> bool {
    matches!(
        path,
        TEXT_PATH
            | HORIZONTAL_ALIGN_PATH
            | VERTICAL_ALIGN_PATH
            | DIRECTION_PATH
            | FONT_STYLE_PATH
            | "/content/font_size"
            | "/content/font_weight"
            | "/content/tracking"
            | "/content/line_height"
            | "/content/color"
            | "/content/background_color"
            | "/content/background_roundness"
            | "/content/background_padding"
            | "/content/outline_color"
            | "/content/outline_width"
            | "/content/shadow_color"
            | "/content/shadow_distance"
            | "/content/shadow_direction_degrees"
            | "/content/shadow_width"
            | "/content/shadow_blur"
    )
}

pub(crate) fn text_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<String>> {
    let VideoItemContent::Text(t) = &item.content else {
        return None;
    };
    (path == TEXT_PATH && t.text.id == id).then_some(&t.text)
}

pub(crate) fn color_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<Color<u8>>> {
    let VideoItemContent::Text(t) = &item.content else {
        return None;
    };
    let v = match path {
        "/content/color" => &t.color,
        "/content/background_color" => &t.background_color,
        "/content/outline_color" => &t.outline_color,
        "/content/shadow_color" => &t.shadow_color,
        _ => return None,
    };
    (v.id == id).then_some(v)
}

pub fn set_field(item: &mut VideoItem, path: &str, value: &str) -> Option<Result<bool, String>> {
    let VideoItemContent::Text(text) = &mut item.content else {
        return None;
    };
    if path == FONT_FAMILIES_PATH {
        return Some(set_font_families(&mut text.font_families, value));
    }
    let axis = path.strip_prefix("/content/font_variations/")?;
    Some(set_font_variation(
        &text.font_families,
        &mut text.font_variations,
        axis,
        value,
    ))
}

pub(crate) fn set_font_families(
    families: &mut Vec<FontFamily>,
    value: &str,
) -> Result<bool, String> {
    let mut next: Vec<FontFamily> =
        serde_json::from_str(value).map_err(|error| format!("invalid font families: {error}"))?;
    next.retain(|f| !f.name().trim().is_empty());
    for f in &mut next {
        match f {
            FontFamily::Local { name } | FontFamily::GoogleFonts { name } => {
                *name = name.trim().to_string()
            }
        }
    }
    let mut names = hashbrown::HashSet::new();
    next.retain(|f| names.insert(f.name().to_lowercase()));
    if *families == next {
        return Ok(false);
    }
    *families = next;
    Ok(true)
}

pub(crate) fn set_font_variation(
    families: &[FontFamily],
    variations: &mut Vec<FontVariation>,
    axis: &str,
    value: &str,
) -> Result<bool, String> {
    let next = value
        .parse::<f32>()
        .map_err(|_| format!("invalid font variation value: {value}"))?;
    let spec = font_axes_for(families)
        .into_iter()
        .find(|s| s.tag == axis)
        .ok_or_else(|| format!("font variation axis is no longer available: {axis}"))?;
    if !next.is_finite() || !(spec.minimum..=spec.maximum).contains(&next) {
        return Err(format!(
            "font variation {axis} must be between {} and {}",
            spec.minimum, spec.maximum
        ));
    }
    if let Some(v) = variations.iter_mut().find(|v| v.axis == axis) {
        if v.value.to_bits() == next.to_bits() {
            return Ok(false);
        }
        v.value = next;
    } else {
        variations.push(FontVariation {
            axis: axis.to_string(),
            value: next,
        });
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ControlKind, InspectorControl, InspectorController, InspectorTarget};
    use panko_core::Fraction;
    use shrimply_project_document::project::{
        CanvasSize, ItemAddress, ItemRef, Project, Time, VideoItem, VideoItemContent, VisualTrack,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    fn test_controller() -> (
        InspectorController,
        Rc<RefCell<Project>>,
        InspectorTarget,
        InspectorControl,
    ) {
        let canvas_size = CanvasSize {
            width: 1920,
            height: 1080,
        };
        let text_item = VideoItem::text_item(canvas_size, Time::ZERO, Time::from_seconds(5));
        let item_id = text_item.id;

        let track_id = uuid::Uuid::new_v4();
        let mut track = VisualTrack::default();
        track.id = track_id;
        track.items.push(text_item);

        let project = Project {
            name: "Test Project".to_string(),
            fps: Fraction::from(30),
            canvas_size,
            video_tracks: vec![track],
            ..Default::default()
        };

        let project_cell = Rc::new(RefCell::new(project));
        let player =
            shrimply_editor_state::player_state::new(Time::from_seconds(5), Fraction::from(30));
        let selection = shrimply_timeline_edit::selection_state::new();
        let controller = InspectorController::new(project_cell.clone(), player, selection);
        let target = InspectorTarget::Item(ItemAddress::Video {
            sequence_path: Vec::new(),
            track_id,
            item_id,
        });
        let control = InspectorControl::new(
            ControlKind::LayeredNumber,
            "/content/font_weight",
            "Font weight",
        )
        .live_commit(SCALAR_EDIT_COMMIT);
        (controller, project_cell, target, control)
    }

    fn current_font_weight(project_cell: &Rc<RefCell<Project>>, target: &InspectorTarget) -> f32 {
        let project = project_cell.borrow();
        let InspectorTarget::Item(address) = target else {
            panic!("expected item target");
        };
        let ItemRef::Video(video_item) = project.item(address).expect("video item") else {
            panic!("expected video item");
        };
        let VideoItemContent::Text(text) = &video_item.content else {
            panic!("expected text item");
        };
        text.font_weight.value_at(Time::ZERO)
    }

    #[test]
    fn case_1_fresh_default_weight_to_non_default() {
        let (controller, project, target, control) = test_controller();
        assert_eq!(current_font_weight(&project, &target), 400.0);

        controller
            .set_basic_control_value(&target, &control, "500")
            .expect("changing font weight 400 -> 500 must succeed");
        assert_eq!(current_font_weight(&project, &target), 500.0);
    }

    #[test]
    fn case_2_normal_non_default_editing() {
        let (controller, project, target, control) = test_controller();
        controller
            .set_basic_control_value(&target, &control, "500")
            .expect("initial edit 400 -> 500 must succeed");
        assert_eq!(current_font_weight(&project, &target), 500.0);

        controller
            .set_basic_control_value(&target, &control, "600")
            .expect("editing font weight 500 -> 600 must succeed");
        assert_eq!(current_font_weight(&project, &target), 600.0);
    }

    #[test]
    fn case_3_return_to_default_then_edit_again() {
        let (controller, project, target, control) = test_controller();
        controller
            .set_basic_control_value(&target, &control, "500")
            .expect("initial edit 400 -> 500 must succeed");
        assert_eq!(current_font_weight(&project, &target), 500.0);

        controller
            .set_basic_control_value(&target, &control, "400")
            .expect("returning font weight 500 -> 400 must succeed");
        assert_eq!(current_font_weight(&project, &target), 400.0);

        controller
            .set_basic_control_value(&target, &control, "700")
            .expect("editing font weight 400 -> 700 after returning to default must succeed");
        assert_eq!(current_font_weight(&project, &target), 700.0);
    }

    #[test]
    fn case_4_serialization_and_deserialization_at_default_weight() {
        let (controller, _project, target, _control) = test_controller();
        let (serialized, _) = controller
            .control_graph_source(&target)
            .expect("target must serialize");

        let font_weight_json = serialized
            .pointer("/content/font_weight")
            .expect("/content/font_weight must be present in serialized JSON");
        assert_eq!(
            font_weight_json.pointer("/base/const"),
            Some(&serde_json::json!(400.0))
        );

        let deserialized: VideoItem =
            serde_json::from_value(serialized).expect("serialized video item must deserialize");
        let VideoItemContent::Text(text) = deserialized.content else {
            panic!("expected text item");
        };
        assert_eq!(text.font_weight.value_at(Time::ZERO), 400.0);
    }

    #[test]
    fn case_5_backward_compatibility_when_font_weight_absent() {
        let (controller, _project, target, _control) = test_controller();
        let (mut serialized, _) = controller
            .control_graph_source(&target)
            .expect("target must serialize");

        let content = serialized
            .pointer_mut("/content")
            .and_then(|c| c.as_object_mut())
            .expect("content object must exist");
        content.remove("font_weight");
        assert!(serialized.pointer("/content/font_weight").is_none());

        let deserialized: VideoItem = serde_json::from_value(serialized)
            .expect("older video item without font_weight must deserialize");
        let VideoItemContent::Text(text) = deserialized.content else {
            panic!("expected text item");
        };
        assert_eq!(text.font_weight.value_at(Time::ZERO), 400.0);
    }

    #[test]
    fn case_6_reset_appearance_and_subsequent_edits() {
        let (controller, project, target, control) = test_controller();
        controller
            .set_basic_control_value(&target, &control, "700")
            .expect("initial edit 400 -> 700 must succeed");
        assert_eq!(current_font_weight(&project, &target), 700.0);

        let reset = {
            let p = project.borrow();
            let InspectorTarget::Item(address) = &target else {
                panic!("expected item target");
            };
            let ItemRef::Video(video_item) = p.item(address).expect("video item") else {
                panic!("expected video item");
            };
            let VideoItemContent::Text(text) = &video_item.content else {
                panic!("expected text item");
            };
            let runtime = crate::model::target_runtime(&p, &controller.player_state, &target);
            let text_cards = cards(text, p.canvas_size, runtime, None);
            text_cards[1]
                .reset
                .clone()
                .expect("appearance card must have reset")
        };

        controller
            .reset_video(&target, &reset)
            .expect("resetting appearance card must succeed");
        assert_eq!(current_font_weight(&project, &target), 400.0);

        controller
            .set_basic_control_value(&target, &control, "500")
            .expect("editing font weight 400 -> 500 after reset must succeed");
        assert_eq!(current_font_weight(&project, &target), 500.0);
    }
}
