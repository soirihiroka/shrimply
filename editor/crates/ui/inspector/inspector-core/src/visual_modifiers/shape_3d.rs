use shrimply_project_document::project::VideoItem;
use shrimply_shape_3d::{MAX_SMOOTHNESS, MIN_SMOOTHNESS, Shape3dKind, Shape3dModifier};
use shrimply_visual_modifiers::{ModifierEffect, scene_3d::Scene3dModifierEffect};

use super::object_3d::{add_transform_and_material, enum_value, set_field_value};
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

pub(super) fn set_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    let (index, field) = path.strip_prefix("/modifiers/")?.split_once('/')?;
    if !matches!(
        field,
        "effect/effect/config/shape"
            | "effect/effect/config/rounding_strategy"
            | "effect/effect/config/material/normal_mode"
    ) {
        return None;
    }
    let Some(modifier) = index
        .parse::<usize>()
        .ok()
        .and_then(|i| item.modifiers.get_mut(i))
    else {
        return Some(Err("3D shape modifier is no longer available".to_string()));
    };
    let ModifierEffect::Scene3d(effect) = &mut modifier.effect else {
        return Some(Err("modifier is no longer a 3D shape".to_string()));
    };
    let Scene3dModifierEffect::Shape(value) = &mut **effect else {
        return Some(Err("modifier is no longer a 3D shape".to_string()));
    };
    Some(match field {
        "effect/effect/config/shape" => set_field_value(&mut value.shape, enum_value(text)),
        "effect/effect/config/rounding_strategy" => {
            set_field_value(&mut value.rounding_strategy, enum_value(text))
        }
        "effect/effect/config/material/normal_mode" => {
            set_field_value(&mut value.material.normal_mode, enum_value(text))
        }
        _ => unreachable!("validated 3D shape field must be handled"),
    })
}
