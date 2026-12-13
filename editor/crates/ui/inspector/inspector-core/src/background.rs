use shrimply_project_document::project::{
    Background, BackgroundGenerator, BackgroundKind, VideoItem, VideoItemContent,
};
use shrimply_property_model::timeline_value::TimelineValue;

use crate::present::{SectionBuilder, json, num};
use crate::{InspectorItem, InspectorRuntime, NumberSpec};

const GENERATOR_PATH: &str = "/content/generator";
const INT_COMMITS: (&str, &str, &str) = (
    "edit-background-integer",
    "edit-background-integer-keyframes",
    "edit-background-integer-expression",
);

const BACKGROUND_KINDS: &[(BackgroundKind, &str, &str)] = &[
    (BackgroundKind::SolidColor, "solid_color", "Solid Color"),
    (
        BackgroundKind::ColorGradient,
        "color_gradient",
        "Color / Gradient",
    ),
    (BackgroundKind::Grid, "grid", "Grid"),
    (BackgroundKind::WhiteNoise, "white_noise", "White Noise"),
    (BackgroundKind::PerlinNoise, "perlin_noise", "Perlin Noise"),
    (
        BackgroundKind::CenteredLines,
        "centered_lines",
        "Centered Lines",
    ),
    (BackgroundKind::Rainbow, "rainbow", "Rainbow"),
    (BackgroundKind::Checkerboard, "checkerboard", "Checkerboard"),
    (BackgroundKind::Voronoi, "voronoi", "Voronoi"),
    (BackgroundKind::TestPattern, "test_pattern", "Test Pattern"),
];

const fn bg_spec(min: f64, max: f64, step: f64, unit: &'static str) -> NumberSpec {
    let digits = if matches!(unit.as_bytes(), b"s") {
        3
    } else if step < 1.0 {
        2
    } else {
        0
    };
    num(min, max, step, digits, unit)
}

pub fn card(background: &Background, runtime: InspectorRuntime) -> InspectorItem {
    let mut b = SectionBuilder::new(GENERATOR_PATH, runtime)
        .commits(
            "edit-background-scalar",
            "edit-background-vector",
            "edit-background-color",
        )
        .step_commit("edit-background-enum");
    let kind_choices: Vec<_> = BACKGROUND_KINDS.iter().map(|&(_, k, l)| (k, l)).collect();
    b.choice(
        "kind",
        "Type",
        kind_key(background.generator.kind()),
        &kind_choices,
        "change-background-kind",
    );

    let pos = bg_spec(-4096.0, 4096.0, 1.0, "");
    let center = bg_spec(-2.0, 2.0, 0.01, "");
    let unit = bg_spec(0.0, 1.0, 0.01, "");
    let ang = bg_spec(-360.0, 360.0, 1.0, "");
    let px_pos = bg_spec(0.0, 4096.0, 1.0, "");
    let cell = bg_spec(1.0, 4096.0, 1.0, "");
    let lw = bg_spec(0.0, 256.0, 0.5, "");
    let evo = bg_spec(-20.0, 20.0, 0.01, "");
    let add_f32s = |b: &mut SectionBuilder,
                    items: &[(&str, &str, &TimelineValue<f32>, NumberSpec)]| {
        for &(field, label, tl, spec) in items {
            b.f32(field, label, tl, spec);
        }
    };
    match &background.generator {
        BackgroundGenerator::SolidColor(v) => {
            b.color("color", "Color", &v.color);
        }
        BackgroundGenerator::ColorGradient(v) => {
            b.step("mode", "Fill", &v.mode, "", false)
                .color("color_a", "Color A", &v.color_a)
                .color("color_b", "Color B", &v.color_b)
                .vec2("center", "Center", &v.center, center, false);
            add_f32s(
                &mut b,
                &[
                    ("angle_degrees", "Angle", &v.angle_degrees, ang),
                    ("scale", "Scale", &v.scale, bg_spec(0.01, 100.0, 0.01, "")),
                ],
            );
            b.step("curve", "Blend curve", &v.curve, "", false)
                .vec2("position", "Position", &v.position, pos, false)
                .f32(
                    "cycle_position",
                    "Color position",
                    &v.cycle_position,
                    bg_spec(-10.0, 10.0, 0.01, ""),
                );
        }
        BackgroundGenerator::Grid(v) => {
            b.color("background_color", "Background", &v.background_color)
                .color("horizontal_color", "Horizontal", &v.horizontal_color)
                .color("vertical_color", "Vertical", &v.vertical_color)
                .vec2("spacing", "Spacing", &v.spacing, cell, true)
                .vec2("line_width", "Line width", &v.line_width, lw, true)
                .vec2("position", "Position", &v.position, pos, false)
                .f32("rotation_degrees", "Rotation", &v.rotation_degrees, ang)
                .step("line_style", "Line style", &v.line_style, "", false);
            add_f32s(
                &mut b,
                &[
                    (
                        "dash_length",
                        "Dash length",
                        &v.dash_length,
                        bg_spec(0.1, 4096.0, 1.0, ""),
                    ),
                    (
                        "dash_gap",
                        "Dash gap",
                        &v.dash_gap,
                        bg_spec(0.1, 4096.0, 1.0, ""),
                    ),
                    ("dash_position", "Dash position", &v.dash_position, pos),
                    (
                        "wobble_amount",
                        "Wobble",
                        &v.wobble_amount,
                        bg_spec(0.0, 512.0, 0.5, ""),
                    ),
                    (
                        "wobble_scale",
                        "Wobble scale",
                        &v.wobble_scale,
                        bg_spec(0.1, 4096.0, 1.0, ""),
                    ),
                    (
                        "wobble_position",
                        "Wobble position",
                        &v.wobble_position,
                        evo,
                    ),
                ],
            );
            b.vec2(
                "middle_padding",
                "Middle padding",
                &v.middle_padding,
                unit,
                true,
            )
            .vec2(
                "padding_randomness",
                "Padding randomness",
                &v.padding_randomness,
                unit,
                true,
            )
            .u32("seed", "Seed", &v.seed, 0, u32::MAX, INT_COMMITS);
        }
        BackgroundGenerator::WhiteNoise(v) => {
            b.step("distribution", "Distribution", &v.distribution, "", false)
                .step("color_mode", "Coloring", &v.color_mode, "", false)
                .color("color_a", "Color A", &v.color_a)
                .color("color_b", "Color B", &v.color_b)
                .u32(
                    "pixel_size",
                    "Pixel size",
                    &v.pixel_size,
                    1,
                    512,
                    INT_COMMITS,
                );
            add_f32s(
                &mut b,
                &[
                    (
                        "brightness",
                        "Brightness",
                        &v.brightness,
                        bg_spec(-1.0, 1.0, 0.01, ""),
                    ),
                    (
                        "contrast",
                        "Contrast",
                        &v.contrast,
                        bg_spec(0.0, 8.0, 0.01, ""),
                    ),
                ],
            );
            b.bool_tl("animated", "Animated", &v.animated)
                .f32(
                    "refresh_interval",
                    "Refresh interval",
                    &v.refresh_interval,
                    bg_spec(0.001, 3600.0, 0.01, "s"),
                )
                .u32("seed", "Seed", &v.seed, 0, u32::MAX, INT_COMMITS);
        }
        BackgroundGenerator::PerlinNoise(v) => {
            let pscale = bg_spec(1.0, 8192.0, 1.0, "");
            b.step("mode", "Mode", &v.mode, "", false)
                .color("color_a", "Color A", &v.color_a)
                .color("color_b", "Color B", &v.color_b)
                .f32("scale", "Scale", &v.scale, pscale)
                .u32("octaves", "Octaves", &v.octaves, 1, 8, INT_COMMITS);
            add_f32s(
                &mut b,
                &[
                    (
                        "lacunarity",
                        "Lacunarity",
                        &v.lacunarity,
                        bg_spec(1.0, 8.0, 0.01, ""),
                    ),
                    ("persistence", "Persistence", &v.persistence, unit),
                    (
                        "contrast",
                        "Contrast",
                        &v.contrast,
                        bg_spec(0.0, 8.0, 0.01, ""),
                    ),
                ],
            );
            b.vec2("position", "Position", &v.position, pos, false);
            add_f32s(
                &mut b,
                &[
                    ("evolution", "Evolution", &v.evolution, evo),
                    (
                        "warp_amount",
                        "Warp amount",
                        &v.warp_amount,
                        bg_spec(0.0, 8.0, 0.01, ""),
                    ),
                    ("warp_scale", "Warp scale", &v.warp_scale, pscale),
                ],
            );
            b.u32("seed", "Seed", &v.seed, 0, u32::MAX, INT_COMMITS);
        }
        BackgroundGenerator::CenteredLines(v) => {
            let def = NumberSpec::default();
            b.color("background_color", "Background", &v.background_color)
                .color("line_color", "Lines", &v.line_color)
                .vec2("center", "Center", &v.center, center, false)
                .f32(
                    "rotation_degrees",
                    "Rotation",
                    &v.rotation_degrees,
                    bg_spec(def.minimum, def.maximum, 1.0, "°"),
                )
                .u32(
                    "line_count",
                    "Line count",
                    &v.line_count,
                    1,
                    4096,
                    INT_COMMITS,
                );
            add_f32s(
                &mut b,
                &[
                    ("line_width", "Line width", &v.line_width, lw),
                    (
                        "line_width_randomness",
                        "Width randomness",
                        &v.line_width_randomness,
                        unit,
                    ),
                    ("line_length", "Line length", &v.line_length, px_pos),
                    (
                        "line_length_randomness",
                        "Length randomness",
                        &v.line_length_randomness,
                        unit,
                    ),
                    ("line_offset", "Line offset", &v.line_offset, px_pos),
                    (
                        "line_offset_randomness",
                        "Offset randomness",
                        &v.line_offset_randomness,
                        unit,
                    ),
                    (
                        "angular_randomness",
                        "Angular randomness",
                        &v.angular_randomness,
                        unit,
                    ),
                    ("fade_length", "Fade length", &v.fade_length, px_pos),
                ],
            );
            b.u32("seed", "Seed", &v.seed, 0, u32::MAX, INT_COMMITS);
        }
        BackgroundGenerator::Rainbow(v) => {
            b.step("fill", "Fill", &v.fill, "", false)
                .step("bands", "Bands", &v.bands, "", false)
                .u32(
                    "band_count",
                    "Band count",
                    &v.band_count,
                    2,
                    256,
                    INT_COMMITS,
                )
                .vec2("center", "Center", &v.center, center, false);
            add_f32s(
                &mut b,
                &[
                    ("angle_degrees", "Angle", &v.angle_degrees, ang),
                    ("scale", "Scale", &v.scale, bg_spec(0.01, 100.0, 0.01, "")),
                    ("saturation", "Saturation", &v.saturation, unit),
                    (
                        "brightness",
                        "Brightness",
                        &v.brightness,
                        bg_spec(0.0, 4.0, 0.01, ""),
                    ),
                    ("alpha", "Alpha", &v.alpha, unit),
                ],
            );
            b.vec2("position", "Position", &v.position, pos, false).f32(
                "hue_position",
                "Hue position",
                &v.hue_position,
                bg_spec(-10.0, 10.0, 0.01, ""),
            );
        }
        BackgroundGenerator::Checkerboard(v) => {
            b.color("color_a", "Color A", &v.color_a)
                .color("color_b", "Color B", &v.color_b)
                .vec2("cell_size", "Cell size", &v.cell_size, cell, true)
                .f32("edge_softness", "Edge softness", &v.edge_softness, lw)
                .vec2("position", "Position", &v.position, pos, false)
                .f32("rotation_degrees", "Rotation", &v.rotation_degrees, ang);
        }
        BackgroundGenerator::Voronoi(v) => {
            let mot = bg_spec(0.0, 2.0, 0.01, "");
            b.step("fill", "Fill", &v.fill, "", false)
                .step("metric", "Metric", &v.metric, "", false)
                .color("color_a", "Color A", &v.color_a)
                .color("color_b", "Color B", &v.color_b)
                .color("edge_color", "Edge color", &v.edge_color);
            add_f32s(
                &mut b,
                &[
                    ("cell_size", "Cell size", &v.cell_size, cell),
                    ("jitter", "Jitter", &v.jitter, mot),
                    ("edge_width", "Edge width", &v.edge_width, lw),
                ],
            );
            b.vec2("position", "Position", &v.position, pos, false);
            add_f32s(
                &mut b,
                &[
                    ("motion_amount", "Motion amount", &v.motion_amount, mot),
                    (
                        "motion_position",
                        "Motion position",
                        &v.motion_position,
                        evo,
                    ),
                ],
            );
            b.u32("seed", "Seed", &v.seed, 0, u32::MAX, INT_COMMITS);
        }
        BackgroundGenerator::TestPattern => {}
    }
    InspectorItem::new("background", "Background", b.finish(None)).reset_video_field(
        GENERATOR_PATH,
        json(&BackgroundGenerator::default()),
        "reset-background",
    )
}

pub fn kind_key(kind: BackgroundKind) -> &'static str {
    BACKGROUND_KINDS
        .iter()
        .find_map(|&(c, key, _)| (c == kind).then_some(key))
        .expect("background kind must be presented")
}

pub(crate) fn generator(item: &VideoItem) -> Option<&BackgroundGenerator> {
    let VideoItemContent::Background(background) = &item.content else {
        return None;
    };
    Some(&background.generator)
}

pub(crate) fn set_kind(
    item: &mut VideoItem,
    path: &str,
    key: &str,
) -> Option<Result<bool, String>> {
    if path != "/content/generator/kind" {
        return None;
    }
    let VideoItemContent::Background(background) = &mut item.content else {
        return Some(Err(
            "background generator is no longer available".to_string()
        ));
    };
    Some(
        BACKGROUND_KINDS
            .iter()
            .find_map(|&(kind, candidate, _)| (candidate == key).then_some(kind))
            .ok_or_else(|| format!("unknown background kind: {key}"))
            .map(|kind| {
                if background.generator.kind() == kind {
                    false
                } else {
                    background.generator = kind.generator();
                    true
                }
            }),
    )
}
