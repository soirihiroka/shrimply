use shrimply_project_document::project::{
    CanvasSize, SHAPE_APPEARANCE_PREVIEW_FACET, SHAPE_CONTENT_PREVIEW_FACET, ShapeItem, ShapeKind,
    Time, VideoItem, VideoItemContent,
};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

use crate::present::{SectionBuilder, int_range, json, min_px, num};
use crate::{InspectorRuntime, VideoCard};

pub(super) const SHAPE_PATH: &str = "/content/shape";
pub(super) const STAR_POINTS_PATH: &str = "/content/star_points";
pub(super) const ROUNDING_PATH: &str = "/content/rounding_strategy";
const INT_COMMITS: (&str, &str, &str) = (
    "edit-shape-points",
    "edit-shape-points-keyframes",
    "edit-shape-points-expression",
);

pub fn cards(shape: &ShapeItem, canvas_size: CanvasSize, rt: InspectorRuntime) -> [VideoCard; 2] {
    let VideoItemContent::Shape(default) =
        VideoItem::shape_item(canvas_size, Time::ZERO, Time::ZERO).content
    else {
        unreachable!("shape item constructor must create shape content")
    };
    [
        content_card(shape, &default, rt),
        appearance_card(shape, &default, rt),
    ]
}

fn builder(rt: InspectorRuntime) -> SectionBuilder {
    SectionBuilder::new("/content", rt)
        .commits("edit-shape-scalar", "edit-shape-vector", "edit-shape-color")
        .scalar_width(9)
}

fn content_card(s: &ShapeItem, d: &ShapeItem, rt: InspectorRuntime) -> VideoCard {
    let mut b = builder(rt);
    b.step("shape", "Shape", &s.shape, "edit-shape-kind", false)
        .vec2_prefixes("size", "Size", &s.size, min_px(1.0), ["W", "H"], false);
    match s.shape.value_at(rt.local_time.unwrap_or(Time::ZERO)) {
        ShapeKind::Star => {
            b.u32("star_points", "Points", &s.star_points, 3, 32, INT_COMMITS)
                .f32(
                    "star_inner_radius_percent",
                    "Inner radius",
                    &s.star_inner_radius_percent,
                    int_range(5.0, 95.0, "%"),
                );
        }
        ShapeKind::Arrow => {
            b.f32(
                "arrow_shaft_width_percent",
                "Shaft width",
                &s.arrow_shaft_width_percent,
                int_range(5.0, 95.0, "%"),
            )
            .f32(
                "arrow_head_length_percent",
                "Head length",
                &s.arrow_head_length_percent,
                int_range(5.0, 95.0, "%"),
            );
        }
        ShapeKind::Cross => {
            b.f32(
                "cross_arm_thickness_percent",
                "Arm thickness",
                &s.cross_arm_thickness_percent,
                int_range(5.0, 95.0, "%"),
            );
        }
        ShapeKind::Ellipse => {
            b.f32(
                "ellipse_completion_degrees",
                "Completion",
                &s.ellipse_completion_degrees,
                int_range(0.0, 360.0, "deg"),
            )
            .f32(
                "ellipse_inner_radius_percent",
                "Inner radius",
                &s.ellipse_inner_radius_percent,
                int_range(0.0, 95.0, "%"),
            );
        }
        _ => {}
    }
    VideoCard::new("shape", "Shape", b.finish(None))
        .reset_fields(
            [
                (SHAPE_PATH, json(&d.shape)),
                ("/content/size", json(&d.size)),
                (STAR_POINTS_PATH, json(&d.star_points)),
                (
                    "/content/star_inner_radius_percent",
                    json(&d.star_inner_radius_percent),
                ),
                (
                    "/content/arrow_shaft_width_percent",
                    json(&d.arrow_shaft_width_percent),
                ),
                (
                    "/content/arrow_head_length_percent",
                    json(&d.arrow_head_length_percent),
                ),
                (
                    "/content/cross_arm_thickness_percent",
                    json(&d.cross_arm_thickness_percent),
                ),
                (
                    "/content/ellipse_inner_radius_percent",
                    json(&d.ellipse_inner_radius_percent),
                ),
                (
                    "/content/ellipse_completion_degrees",
                    json(&d.ellipse_completion_degrees),
                ),
            ],
            "reset-shape-content",
        )
        .preview_facet(SHAPE_CONTENT_PREVIEW_FACET)
}

fn appearance_card(s: &ShapeItem, d: &ShapeItem, rt: InspectorRuntime) -> VideoCard {
    let mut b = builder(rt);
    let px = min_px(0.0);
    b.color("fill", "Fill", &s.fill)
        .color("outline_color", "Outline", &s.outline_color)
        .f32("outline_width", "Outline width", &s.outline_width, px)
        .f32("corner_radius", "Rounded", &s.corner_radius, px)
        .step(
            "rounding_strategy",
            "Rounding",
            &s.rounding_strategy,
            "edit-shape-rounding-strategy",
            false,
        )
        .color("shadow_color", "Shadow color", &s.shadow_color)
        .f32("shadow_distance", "Shadow distance", &s.shadow_distance, px)
        .f32(
            "shadow_direction_degrees",
            "Shadow direction",
            &s.shadow_direction_degrees,
            num(-1_000_000.0, 1_000_000.0, 1.0, 0, "deg"),
        )
        .f32("shadow_width", "Shadow width", &s.shadow_width, px)
        .f32("shadow_blur", "Shadow blur", &s.shadow_blur, px);
    VideoCard::new("shape-appearance", "Appearance", b.finish(None))
        .reset_fields(
            [
                (ROUNDING_PATH, json(&d.rounding_strategy)),
                ("/content/fill", json(&d.fill)),
                ("/content/outline_color", json(&d.outline_color)),
                ("/content/outline_width", json(&d.outline_width)),
                ("/content/corner_radius", json(&d.corner_radius)),
                ("/content/shadow_color", json(&d.shadow_color)),
                ("/content/shadow_distance", json(&d.shadow_distance)),
                (
                    "/content/shadow_direction_degrees",
                    json(&d.shadow_direction_degrees),
                ),
                ("/content/shadow_width", json(&d.shadow_width)),
                ("/content/shadow_blur", json(&d.shadow_blur)),
            ],
            "reset-shape-appearance",
        )
        .preview_facet(SHAPE_APPEARANCE_PREVIEW_FACET)
}

pub(crate) fn integer_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<u32>> {
    if path != STAR_POINTS_PATH {
        return None;
    }
    let VideoItemContent::Shape(s) = &item.content else {
        return None;
    };
    (s.star_points.id == id).then_some(&s.star_points)
}

pub fn is_timeline_path(path: &str) -> bool {
    matches!(
        path,
        SHAPE_PATH
            | "/content/size"
            | STAR_POINTS_PATH
            | ROUNDING_PATH
            | "/content/star_inner_radius_percent"
            | "/content/arrow_shaft_width_percent"
            | "/content/arrow_head_length_percent"
            | "/content/cross_arm_thickness_percent"
            | "/content/ellipse_inner_radius_percent"
            | "/content/ellipse_completion_degrees"
            | "/content/fill"
            | "/content/outline_color"
            | "/content/outline_width"
            | "/content/corner_radius"
            | "/content/shadow_color"
            | "/content/shadow_distance"
            | "/content/shadow_direction_degrees"
            | "/content/shadow_width"
            | "/content/shadow_blur"
    )
}

pub(crate) fn color_value<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<Color<u8>>> {
    let VideoItemContent::Shape(s) = &item.content else {
        return None;
    };
    let v = match path {
        "/content/fill" => &s.fill,
        "/content/outline_color" => &s.outline_color,
        "/content/shadow_color" => &s.shadow_color,
        _ => return None,
    };
    (v.id == id).then_some(v)
}
