use shrimply_shape_3d::{MAX_SMOOTHNESS, MIN_SMOOTHNESS, Shape3dKind, Shape3dModifier};

use super::object_3d::add_transform_and_material;
use crate::{
    InspectorRuntime, InspectorSection, NumberSpec,
    present::{POS_3D, SectionBuilder, enum_text, int_range, num, range},
};

pub(super) fn presentation(
    value: &Shape3dModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let pct = range(0.0, 1.0, "%");
    let nonneg = NumberSpec {
        minimum: 0.0,
        drag_step: 0.01,
        digits: 2,
        ..NumberSpec::default()
    };
    b.choice(
        "shape",
        "Shape",
        enum_text(value.shape),
        &[
            ("box", "Box"),
            ("disk", "Disk / cylinder"),
            ("triangle", "Triangle"),
            ("star", "Star"),
            ("arrow", "Arrow"),
            ("diamond", "Diamond"),
            ("pentagon", "Pentagon"),
            ("hexagon", "Hexagon"),
            ("heart", "Heart"),
            ("octagon", "Octagon"),
            ("cross", "Cross"),
            ("sphere", "Sphere"),
            ("cone", "Cone"),
            ("torus", "Torus"),
            ("capsule", "Capsule"),
        ],
        "edit-3d-shape-kind",
    )
    .vec3_locked(
        "size",
        "Size",
        &value.size,
        NumberSpec {
            minimum: 0.0,
            ..POS_3D
        },
        true,
    );

    match value.shape {
        Shape3dKind::Star => {
            b.int(
                "star_points",
                "Points",
                &value.star_points,
                int_range(3.0, 64.0, ""),
            )
            .f32(
                "star_inner_radius_percent",
                "Inner radius",
                &value.star_inner_radius_percent,
                pct,
            );
        }
        Shape3dKind::Arrow => {
            b.f32(
                "arrow_shaft_width_percent",
                "Shaft width",
                &value.arrow_shaft_width_percent,
                pct,
            )
            .f32(
                "arrow_head_length_percent",
                "Head length",
                &value.arrow_head_length_percent,
                pct,
            );
        }
        Shape3dKind::Cross => {
            b.f32(
                "cross_arm_thickness_percent",
                "Arm thickness",
                &value.cross_arm_thickness_percent,
                pct,
            );
        }
        Shape3dKind::Disk => {
            b.f32(
                "disk_completion_degrees",
                "Completion",
                &value.disk_completion_degrees,
                num(0.0, 360.0, 0.01, 2, "deg"),
            )
            .f32(
                "disk_inner_radius_percent",
                "Inner radius",
                &value.disk_inner_radius_percent,
                pct,
            );
        }
        Shape3dKind::Torus => {
            b.f32(
                "torus_inner_radius_percent",
                "Inner radius",
                &value.torus_inner_radius_percent,
                pct,
            );
        }
        _ => {}
    }
    if value.shape.has_profile_corners() {
        b.f32(
            "corner_radius",
            "Corner radius",
            &value.corner_radius,
            nonneg,
        )
        .choice(
            "rounding_strategy",
            "Corner rounding",
            enum_text(value.rounding_strategy),
            &[
                ("continuous", "Continuous"),
                ("circular", "Circular"),
                ("chamfer", "Chamfer"),
            ],
            "edit-3d-shape-rounding",
        );
    }
    if value.shape.is_extruded() || value.shape == Shape3dKind::Cone {
        b.f32(
            "edge_roundness",
            "Depth edge roundness",
            &value.edge_roundness,
            nonneg,
        );
    }
    b.int(
        "smoothness",
        "Smoothness",
        &value.smoothness,
        int_range(f64::from(MIN_SMOOTHNESS), f64::from(MAX_SMOOTHNESS), ""),
    );
    add_transform_and_material(
        &mut b,
        &value.transform,
        &value.material,
        "edit-3d-shape-normals",
    );
    b.finish(Some(modifier_id))
}
