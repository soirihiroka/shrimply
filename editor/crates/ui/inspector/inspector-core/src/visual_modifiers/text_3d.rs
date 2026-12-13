use shrimply_text_3d::{MAX_SMOOTHNESS, MIN_SMOOTHNESS};
use shrimply_visual_modifiers::{
    ModifierEffect,
    scene_3d::{Scene3dModifierEffect, Text3dModifier},
};

use super::object_3d::{add_transform_and_material, enum_value, set_field_value};
use crate::{
    ControlKind, InspectorControl, InspectorRuntime, InspectorSection, NumberSpec,
    present::{SectionBuilder, enum_text, int_range, range},
};

pub(super) fn presentation(
    value: &Text3dModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let pos = NumberSpec {
        minimum: 0.001,
        drag_step: 0.01,
        digits: 2,
        ..NumberSpec::default()
    };
    let nonneg = NumberSpec {
        minimum: 0.0,
        drag_step: 0.01,
        digits: 2,
        ..NumberSpec::default()
    };
    let text_path = b.path("text");
    let font_path = b.path("font_families");
    b.add(super::modifier_text_control(
        text_path,
        "Text",
        &value.text,
        runtime,
    ))
    .add(
        InspectorControl::new(ControlKind::FontFamilies, font_path, "Fonts")
            .value(
                serde_json::to_string(&value.font_families).expect("font families must serialize"),
            )
            .immediate_commit("edit-3d-text-font"),
    )
    .choice(
        "font_style",
        "Style",
        enum_text(value.font_style),
        &[
            ("normal", "Normal"),
            ("italic", "Italic"),
            ("oblique", "Oblique"),
        ],
        "edit-3d-text-style",
    );
    crate::generated::text::add_font_variation_controls(
        &mut b,
        &value.font_families,
        &value.font_variations,
        "edit-3d-text-variation",
        false,
    );
    b.f32(
        "font_weight",
        "Font weight",
        &value.font_weight,
        range(1.0, 1000.0, ""),
    )
    .f32("font_size", "Font size", &value.font_size, pos)
    .choice(
        "h_align",
        "Horizontal alignment",
        enum_text(value.h_align),
        &[
            ("left", "Left"),
            ("center", "Center"),
            ("right", "Right"),
            ("fill", "Fill"),
        ],
        "edit-3d-text-align",
    )
    .choice(
        "v_align",
        "Vertical alignment",
        enum_text(value.v_align),
        &[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")],
        "edit-3d-text-align",
    )
    .choice(
        "direction",
        "Direction",
        enum_text(value.direction),
        &[("horizontal", "Horizontal"), ("vertical", "Vertical")],
        "edit-3d-text-direction",
    )
    .f32("depth", "Depth", &value.depth, pos)
    .f32("roundness", "Roundness", &value.roundness, nonneg)
    .int(
        "smoothness",
        "Smoothness",
        &value.smoothness,
        int_range(f64::from(MIN_SMOOTHNESS), f64::from(MAX_SMOOTHNESS), ""),
    );
    add_transform_and_material(
        &mut b,
        &value.transform,
        &value.material,
        "edit-3d-text-normals",
    );
    b.finish(Some(modifier_id))
}

pub(super) fn set_field(
    item: &mut shrimply_project_document::project::VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    let (index, field) = path.strip_prefix("/modifiers/")?.split_once('/')?;
    if !matches!(
        field,
        "effect/effect/config/font_families"
            | "effect/effect/config/font_style"
            | "effect/effect/config/h_align"
            | "effect/effect/config/v_align"
            | "effect/effect/config/direction"
            | "effect/effect/config/material/normal_mode"
    ) && !field.starts_with("effect/effect/config/font_variations/")
    {
        return None;
    }
    let Some(modifier) = index
        .parse::<usize>()
        .ok()
        .and_then(|i| item.modifiers.get_mut(i))
    else {
        return Some(Err("3D text modifier is no longer available".to_string()));
    };
    let ModifierEffect::Scene3d(effect) = &mut modifier.effect else {
        return None;
    };
    let Scene3dModifierEffect::Text(value) = &mut **effect else {
        return None;
    };
    Some(match field {
        "effect/effect/config/font_families" => {
            crate::generated::text::set_font_families(&mut value.font_families, text)
        }
        "effect/effect/config/font_style" => {
            set_field_value(&mut value.font_style, enum_value(text))
        }
        "effect/effect/config/h_align" => set_field_value(&mut value.h_align, enum_value(text)),
        "effect/effect/config/v_align" => set_field_value(&mut value.v_align, enum_value(text)),
        "effect/effect/config/direction" => set_field_value(&mut value.direction, enum_value(text)),
        "effect/effect/config/material/normal_mode" => {
            set_field_value(&mut value.material.normal_mode, enum_value(text))
        }
        field => crate::generated::text::set_font_variation(
            &value.font_families,
            &mut value.font_variations,
            field
                .strip_prefix("effect/effect/config/font_variations/")
                .expect("validated font variation path must have an axis"),
            text,
        ),
    })
}
