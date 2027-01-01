use shrimply_project_document::project::{
    CanvasSize, SHAPE_APPEARANCE_PREVIEW_FACET, SHAPE_CONTENT_PREVIEW_FACET, ShapeItem, ShapeKind,
    Time, VideoItem, VideoItemContent,
};

use crate::present::{SectionBuilder, eval_time, fields, int_range, json_fields, min_px, num};
use crate::{InspectorItem, InspectorRuntime};

const INT_COMMITS: (&str, &str, &str) = (
    "edit-shape-points",
    "edit-shape-points-keyframes",
    "edit-shape-points-expression",
);

pub fn cards(
    shape: &ShapeItem,
    canvas_size: CanvasSize,
    rt: InspectorRuntime,
) -> [InspectorItem; 2] {
    let VideoItemContent::Shape(d) =
        VideoItem::shape_item(canvas_size, Time::ZERO, Time::ZERO).content
    else {
        unreachable!("shape item constructor must create shape content")
    };
    let builder = || {
        SectionBuilder::new("/content", rt)
            .commits("edit-shape-scalar", "edit-shape-vector", "edit-shape-color")
            .scalar_width(9)
    };
    let mut cb = builder();
    cb.step("shape", "Shape", &shape.shape, "edit-shape-kind", false)
        .vec2_prefixes("size", "Size", &shape.size, min_px(1.0), ["W", "H"], false);
    let pct5 = int_range(5.0, 95.0, "%");
    match shape.shape.value_at(eval_time(rt)) {
        ShapeKind::Star => fields!(cb, shape;
            u32 star_points => "Points", 3, 32, INT_COMMITS;
            f32 star_inner_radius_percent => "Inner radius", pct5;
        ),
        ShapeKind::Arrow => fields!(cb, shape;
            f32 arrow_shaft_width_percent => "Shaft width", pct5;
            f32 arrow_head_length_percent => "Head length", pct5;
        ),
        ShapeKind::Cross => {
            cb.f32(
                "cross_arm_thickness_percent",
                "Arm thickness",
                &shape.cross_arm_thickness_percent,
                pct5,
            );
        }
        ShapeKind::Ellipse => fields!(cb, shape;
            f32 ellipse_completion_degrees => "Completion", int_range(0.0, 360.0, "deg");
            f32 ellipse_inner_radius_percent => "Inner radius", int_range(0.0, 95.0, "%");
        ),
        _ => {}
    }
    let mut ab = builder();
    let px = min_px(0.0);
    fields!(ab, shape;
        color fill => "Fill";
        color outline_color => "Outline";
        f32 outline_width => "Outline width", px;
        f32 corner_radius => "Rounded", px;
        step rounding_strategy => "Rounding", "edit-shape-rounding-strategy";
        color shadow_color => "Shadow color";
        f32 shadow_distance => "Shadow distance", px;
        f32 shadow_direction_degrees => "Shadow direction", num(-1_000_000.0, 1_000_000.0, 1.0, 0, "deg");
        f32 shadow_width => "Shadow width", px;
        f32 shadow_blur => "Shadow blur", px;
    );
    [
        InspectorItem::new("shape", "Shape", cb.finish(None))
            .reset_video_fields(
                json_fields!("/content", d;
                    shape, size, star_points, star_inner_radius_percent,
                    arrow_shaft_width_percent, arrow_head_length_percent,
                    cross_arm_thickness_percent, ellipse_inner_radius_percent,
                    ellipse_completion_degrees
                ),
                "reset-shape-content",
            )
            .preview_facet(SHAPE_CONTENT_PREVIEW_FACET),
        InspectorItem::new("shape-appearance", "Appearance", ab.finish(None))
            .reset_video_fields(
                json_fields!("/content", d;
                    rounding_strategy, fill, outline_color, outline_width, corner_radius,
                    shadow_color, shadow_distance, shadow_direction_degrees, shadow_width, shadow_blur
                ),
                "reset-shape-appearance",
            )
            .preview_facet(SHAPE_APPEARANCE_PREVIEW_FACET),
    ]
}
