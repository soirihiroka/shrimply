use shrimply_text_3d::{MAX_SMOOTHNESS, MIN_SMOOTHNESS};
use shrimply_visual_modifiers::{
    ModifierEffect,
    scene_3d::{Scene3dModifierEffect, Text3dModifier},
};

use super::object_3d::add_transform_and_material;
use crate::{
    ControlKind, InspectorControl, InspectorRuntime, InspectorSection,
    present::{DEF_MAX, SectionBuilder, fields, int_range, range},
};

pub(super) fn presentation(
    value: &Text3dModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let (pos, nonneg) = (range(0.001, DEF_MAX, ""), range(0.0, DEF_MAX, ""));
    let (text_path, font_path) = (b.path("text"), b.path("font_families"));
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
    );
    fields!(b, value;
        choice font_style => "Style", &[("normal", "Normal"), ("italic", "Italic"), ("oblique", "Oblique")], "edit-3d-text-style";
    );
    crate::generated::text::add_font_variation_controls(
        &mut b,
        &value.font_families,
        &value.font_variations,
        "edit-3d-text-variation",
        false,
    );
    fields!(b, value;
        f32 font_weight => "Font weight", range(1.0, 1000.0, "");
        f32 font_size => "Font size", pos;
        choice h_align => "Horizontal alignment", &[("left", "Left"), ("center", "Center"), ("right", "Right"), ("fill", "Fill")], "edit-3d-text-align";
        choice v_align => "Vertical alignment", &[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")], "edit-3d-text-align";
        choice direction => "Direction", &[("horizontal", "Horizontal"), ("vertical", "Vertical")], "edit-3d-text-direction";
        f32 depth => "Depth", pos;
        f32 roundness => "Roundness", nonneg;
        int smoothness => "Smoothness", int_range(f64::from(MIN_SMOOTHNESS), f64::from(MAX_SMOOTHNESS), "");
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
    let (index, rest) = super::split_modifier_path(path, "effect/effect/config/")?;
    if rest != "font_families" && !rest.starts_with("font_variations/") {
        return None;
    }
    let Some(modifier) = item.modifiers.get_mut(index) else {
        return Some(Err("3D text modifier is no longer available".into()));
    };
    let ModifierEffect::Scene3d(effect) = &mut modifier.effect else {
        return None;
    };
    let Scene3dModifierEffect::Text(value) = &mut **effect else {
        return None;
    };
    Some(if rest == "font_families" {
        crate::generated::text::set_font_families(&mut value.font_families, text)
    } else {
        crate::generated::text::set_font_variation(
            &value.font_families,
            &mut value.font_variations,
            rest.strip_prefix("font_variations/")
                .expect("font variation axis"),
            text,
        )
    })
}
