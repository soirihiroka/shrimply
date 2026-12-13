use shrimply_background::{
    Background, BackgroundGenerator as Gen, Curve, GradientMode, GridLineStyle, NoiseColorMode,
    NoiseDistribution, PerlinMode, RainbowBands, RainbowFill, VoronoiFill, VoronoiMetric,
};
use shrimply_project_document::project::Time;
use shrimply_render_core::background_shader as shader;

pub fn uniforms(
    width: u32,
    height: u32,
    time: Time,
    background: &Background,
) -> shader::BackgroundUniforms {
    let mut u = shader::BackgroundUniforms::default();
    u.common.width = width;
    u.common.height = height;
    match &background.generator {
        Gen::SolidColor(c) => return solid(width, height, c.color.value_at(time)),
        Gen::ColorGradient(c) => {
            u.common.kind = shader::BackgroundKind::ColorGradient;
            let g = &mut u.gradient;
            g.mode = match c.mode.value_at(time) {
                GradientMode::Solid => 0,
                GradientMode::Linear => 1,
                GradientMode::Radial => 2,
                GradientMode::Conic => 3,
            };
            g.curve = match c.curve.value_at(time) {
                Curve::Step => 0,
                Curve::Linear => 1,
                Curve::Smooth => 2,
                Curve::Smoother => 3,
            };
            g.angle = c.angle_degrees.value_at(time);
            g.scale = c.scale.value_at(time);
            g.color_a = c.color_a.value_at(time).to_srgba();
            g.color_b = c.color_b.value_at(time).to_srgba();
            g.center = c.center.value_at(time).to_array();
            g.position = c.position.value_at(time).to_array();
            g.cycle_position = c.cycle_position.value_at(time);
        }
        Gen::Grid(c) => {
            u.common.kind = shader::BackgroundKind::Grid;
            let g = &mut u.grid;
            g.background = c.background_color.value_at(time).to_srgba();
            g.horizontal = c.horizontal_color.value_at(time).to_srgba();
            g.vertical = c.vertical_color.value_at(time).to_srgba();
            g.spacing = c.spacing.value_at(time).to_array();
            g.line_width = c.line_width.value_at(time).to_array();
            g.position = c.position.value_at(time).to_array();
            g.rotation = c.rotation_degrees.value_at(time);
            g.line_style = match c.line_style.value_at(time) {
                GridLineStyle::Solid => 0,
                GridLineStyle::Dashed => 1,
                GridLineStyle::Dotted => 2,
            };
            g.dash_length = c.dash_length.value_at(time);
            g.dash_gap = c.dash_gap.value_at(time);
            g.dash_position = c.dash_position.value_at(time);
            g.wobble_amount = c.wobble_amount.value_at(time);
            g.wobble_scale = c.wobble_scale.value_at(time);
            g.wobble_position = c.wobble_position.value_at(time);
            g.middle_padding = c.middle_padding.value_at(time).to_array();
            g.padding_randomness = c.padding_randomness.value_at(time).to_array();
            g.seed = c.seed.value_at(time);
        }
        Gen::WhiteNoise(c) => {
            u.common.kind = shader::BackgroundKind::WhiteNoise;
            let n = &mut u.noise;
            n.distribution = match c.distribution.value_at(time) {
                NoiseDistribution::Uniform => 0,
                NoiseDistribution::Gaussian => 1,
                NoiseDistribution::Binary => 2,
            };
            n.color_mode = match c.color_mode.value_at(time) {
                NoiseColorMode::Monochrome => 0,
                NoiseColorMode::Rgb => 1,
                NoiseColorMode::Duotone => 2,
            };
            n.pixel_size = c.pixel_size.value_at(time).max(1);
            n.epoch = if c.animated.value_at(time).get() {
                panko_media::background_noise_epoch(time, c.refresh_interval.value_at(time))
            } else {
                0
            };
            n.color_a = c.color_a.value_at(time).to_srgba();
            n.color_b = c.color_b.value_at(time).to_srgba();
            n.brightness = c.brightness.value_at(time);
            n.contrast = c.contrast.value_at(time);
            n.seed = c.seed.value_at(time);
        }
        Gen::PerlinNoise(c) => {
            u.common.kind = shader::BackgroundKind::PerlinNoise;
            let p = &mut u.perlin;
            p.mode = match c.mode.value_at(time) {
                PerlinMode::Fbm => 0,
                PerlinMode::Turbulence => 1,
                PerlinMode::Ridged => 2,
            };
            p.octaves = c.octaves.value_at(time).clamp(1, 8);
            p.seed = c.seed.value_at(time);
            p.scale = c.scale.value_at(time);
            p.color_a = c.color_a.value_at(time).to_srgba();
            p.color_b = c.color_b.value_at(time).to_srgba();
            p.lacunarity = c.lacunarity.value_at(time);
            p.persistence = c.persistence.value_at(time);
            p.contrast = c.contrast.value_at(time);
            p.evolution = c.evolution.value_at(time);
            p.position = c.position.value_at(time).to_array();
            p.warp_amount = c.warp_amount.value_at(time);
            p.warp_scale = c.warp_scale.value_at(time);
        }
        Gen::CenteredLines(c) => {
            u.common.kind = shader::BackgroundKind::CenteredLines;
            let l = &mut u.centered_lines;
            l.background = c.background_color.value_at(time).to_srgba();
            l.line = c.line_color.value_at(time).to_srgba();
            l.center = c.center.value_at(time).to_array();
            l.rotation_degrees = c.rotation_degrees.value_at(time);
            l.line_count = c.line_count.value_at(time);
            l.line_width = c.line_width.value_at(time);
            l.line_width_randomness = c.line_width_randomness.value_at(time);
            l.line_length = c.line_length.value_at(time);
            l.line_length_randomness = c.line_length_randomness.value_at(time);
            l.line_offset = c.line_offset.value_at(time);
            l.line_offset_randomness = c.line_offset_randomness.value_at(time);
            l.angular_randomness = c.angular_randomness.value_at(time);
            l.fade_length = c.fade_length.value_at(time);
            l.seed = c.seed.value_at(time);
        }
        Gen::Rainbow(c) => {
            u.common.kind = shader::BackgroundKind::Rainbow;
            let r = &mut u.rainbow;
            r.fill = match c.fill.value_at(time) {
                RainbowFill::Linear => 0,
                RainbowFill::Radial => 1,
                RainbowFill::Conic => 2,
            };
            r.bands = match c.bands.value_at(time) {
                RainbowBands::Smooth => 0,
                RainbowBands::Stepped => 1,
            };
            r.band_count = c.band_count.value_at(time);
            r.angle = c.angle_degrees.value_at(time);
            r.center = c.center.value_at(time).to_array();
            r.scale = c.scale.value_at(time);
            r.saturation = c.saturation.value_at(time);
            r.brightness = c.brightness.value_at(time);
            r.alpha = c.alpha.value_at(time);
            r.position = c.position.value_at(time).to_array();
            r.hue_position = c.hue_position.value_at(time);
        }
        Gen::Checkerboard(c) => {
            u.common.kind = shader::BackgroundKind::Checkerboard;
            let k = &mut u.checker;
            k.color_a = c.color_a.value_at(time).to_srgba();
            k.color_b = c.color_b.value_at(time).to_srgba();
            k.cell_size = c.cell_size.value_at(time).to_array();
            k.edge_softness = c.edge_softness.value_at(time);
            k.position = c.position.value_at(time).to_array();
            k.rotation = c.rotation_degrees.value_at(time);
        }
        Gen::Voronoi(c) => {
            u.common.kind = shader::BackgroundKind::Voronoi;
            let v = &mut u.voronoi;
            v.fill = match c.fill.value_at(time) {
                VoronoiFill::Distance => 0,
                VoronoiFill::Cells => 1,
                VoronoiFill::Edges => 2,
            };
            v.metric = match c.metric.value_at(time) {
                VoronoiMetric::Euclidean => 0,
                VoronoiMetric::Manhattan => 1,
                VoronoiMetric::Chebyshev => 2,
            };
            v.seed = c.seed.value_at(time);
            v.cell_size = c.cell_size.value_at(time);
            v.color_a = c.color_a.value_at(time).to_srgba();
            v.color_b = c.color_b.value_at(time).to_srgba();
            v.edge_color = c.edge_color.value_at(time).to_srgba();
            v.jitter = c.jitter.value_at(time);
            v.edge_width = c.edge_width.value_at(time);
            v.position = c.position.value_at(time).to_array();
            v.motion_amount = c.motion_amount.value_at(time);
            v.motion_position = c.motion_position.value_at(time);
        }
        Gen::TestPattern => u.common.kind = shader::BackgroundKind::TestPattern,
    }
    u
}

pub fn solid(
    width: u32,
    height: u32,
    color: shrimply_render_core::Color<u8>,
) -> shader::BackgroundUniforms {
    let mut u = shader::BackgroundUniforms::default();
    u.common.width = width;
    u.common.height = height;
    u.common.kind = shader::BackgroundKind::ColorGradient;
    u.gradient.color_a = color.to_srgba();
    u
}
