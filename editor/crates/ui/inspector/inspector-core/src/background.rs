use shrimply_project_document::project::{
    Background, BackgroundGenerator, BackgroundKind, VideoItem, VideoItemContent,
};

use crate::present::{SectionBuilder, fields, json, num};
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
    match &background.generator {
        BackgroundGenerator::SolidColor(v) => {
            b.color("color", "Color", &v.color);
        }
        BackgroundGenerator::ColorGradient(v) => fields!(b, v;
            step mode => "Fill", "";
            color color_a => "Color A";
            color color_b => "Color B";
            vec2 center => "Center", center;
            f32 angle_degrees => "Angle", ang;
            f32 scale => "Scale", bg_spec(0.01, 100.0, 0.01, "");
            step curve => "Blend curve", "";
            vec2 position => "Position", pos;
            f32 cycle_position => "Color position", bg_spec(-10.0, 10.0, 0.01, "");
        ),
        BackgroundGenerator::Grid(v) => fields!(b, v;
            color background_color => "Background";
            color horizontal_color => "Horizontal";
            color vertical_color => "Vertical";
            vec2_lock spacing => "Spacing", cell;
            vec2_lock line_width => "Line width", lw;
            vec2 position => "Position", pos;
            f32 rotation_degrees => "Rotation", ang;
            step line_style => "Line style", "";
            f32 dash_length => "Dash length", bg_spec(0.1, 4096.0, 1.0, "");
            f32 dash_gap => "Dash gap", bg_spec(0.1, 4096.0, 1.0, "");
            f32 dash_position => "Dash position", pos;
            f32 wobble_amount => "Wobble", bg_spec(0.0, 512.0, 0.5, "");
            f32 wobble_scale => "Wobble scale", bg_spec(0.1, 4096.0, 1.0, "");
            f32 wobble_position => "Wobble position", evo;
            vec2_lock middle_padding => "Middle padding", unit;
            vec2_lock padding_randomness => "Padding randomness", unit;
            u32 seed => "Seed", 0, u32::MAX, INT_COMMITS;
        ),
        BackgroundGenerator::WhiteNoise(v) => fields!(b, v;
            step distribution => "Distribution", "";
            step color_mode => "Coloring", "";
            color color_a => "Color A";
            color color_b => "Color B";
            u32 pixel_size => "Pixel size", 1, 512, INT_COMMITS;
            f32 brightness => "Brightness", bg_spec(-1.0, 1.0, 0.01, "");
            f32 contrast => "Contrast", bg_spec(0.0, 8.0, 0.01, "");
            bool_tl animated => "Animated";
            f32 refresh_interval => "Refresh interval", bg_spec(0.001, 3600.0, 0.01, "s");
            u32 seed => "Seed", 0, u32::MAX, INT_COMMITS;
        ),
        BackgroundGenerator::PerlinNoise(v) => {
            let pscale = bg_spec(1.0, 8192.0, 1.0, "");
            fields!(b, v;
                step mode => "Mode", "";
                color color_a => "Color A";
                color color_b => "Color B";
                f32 scale => "Scale", pscale;
                u32 octaves => "Octaves", 1, 8, INT_COMMITS;
                f32 lacunarity => "Lacunarity", bg_spec(1.0, 8.0, 0.01, "");
                f32 persistence => "Persistence", unit;
                f32 contrast => "Contrast", bg_spec(0.0, 8.0, 0.01, "");
                vec2 position => "Position", pos;
                f32 evolution => "Evolution", evo;
                f32 warp_amount => "Warp amount", bg_spec(0.0, 8.0, 0.01, "");
                f32 warp_scale => "Warp scale", pscale;
                u32 seed => "Seed", 0, u32::MAX, INT_COMMITS;
            );
        }
        BackgroundGenerator::CenteredLines(v) => {
            let def = NumberSpec::default();
            fields!(b, v;
                color background_color => "Background";
                color line_color => "Lines";
                vec2 center => "Center", center;
                f32 rotation_degrees => "Rotation", bg_spec(def.minimum, def.maximum, 1.0, "°");
                u32 line_count => "Line count", 1, 4096, INT_COMMITS;
                f32 line_width => "Line width", lw;
                f32 line_width_randomness => "Width randomness", unit;
                f32 line_length => "Line length", px_pos;
                f32 line_length_randomness => "Length randomness", unit;
                f32 line_offset => "Line offset", px_pos;
                f32 line_offset_randomness => "Offset randomness", unit;
                f32 angular_randomness => "Angular randomness", unit;
                f32 fade_length => "Fade length", px_pos;
                u32 seed => "Seed", 0, u32::MAX, INT_COMMITS;
            );
        }
        BackgroundGenerator::Rainbow(v) => fields!(b, v;
            step fill => "Fill", "";
            step bands => "Bands", "";
            u32 band_count => "Band count", 2, 256, INT_COMMITS;
            vec2 center => "Center", center;
            f32 angle_degrees => "Angle", ang;
            f32 scale => "Scale", bg_spec(0.01, 100.0, 0.01, "");
            f32 saturation => "Saturation", unit;
            f32 brightness => "Brightness", bg_spec(0.0, 4.0, 0.01, "");
            f32 alpha => "Alpha", unit;
            vec2 position => "Position", pos;
            f32 hue_position => "Hue position", bg_spec(-10.0, 10.0, 0.01, "");
        ),
        BackgroundGenerator::Checkerboard(v) => fields!(b, v;
            color color_a => "Color A";
            color color_b => "Color B";
            vec2_lock cell_size => "Cell size", cell;
            f32 edge_softness => "Edge softness", lw;
            vec2 position => "Position", pos;
            f32 rotation_degrees => "Rotation", ang;
        ),
        BackgroundGenerator::Voronoi(v) => {
            let mot = bg_spec(0.0, 2.0, 0.01, "");
            fields!(b, v;
                step fill => "Fill", "";
                step metric => "Metric", "";
                color color_a => "Color A";
                color color_b => "Color B";
                color edge_color => "Edge color";
                f32 cell_size => "Cell size", cell;
                f32 jitter => "Jitter", mot;
                f32 edge_width => "Edge width", lw;
                vec2 position => "Position", pos;
                f32 motion_amount => "Motion amount", mot;
                f32 motion_position => "Motion position", evo;
                u32 seed => "Seed", 0, u32::MAX, INT_COMMITS;
            );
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
    match &item.content {
        VideoItemContent::Background(bg) => Some(&bg.generator),
        _ => None,
    }
}

pub(crate) fn set_kind(
    item: &mut VideoItem,
    path: &str,
    key: &str,
) -> Option<Result<bool, String>> {
    if path != "/content/generator/kind" {
        return None;
    }
    let VideoItemContent::Background(bg) = &mut item.content else {
        return Some(Err("background generator is no longer available".into()));
    };
    Some(
        BACKGROUND_KINDS
            .iter()
            .find_map(|&(kind, candidate, _)| (candidate == key).then_some(kind))
            .ok_or_else(|| format!("unknown background kind: {key}"))
            .map(|kind| {
                let changed = bg.generator.kind() != kind;
                if changed {
                    bg.generator = kind.generator();
                }
                changed
            }),
    )
}
