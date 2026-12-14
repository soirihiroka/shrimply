use shrimply_background::{Background, BackgroundGenerator as Gen};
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
    macro_rules! set {
        ($dst:expr, $src:expr; $($entry:tt)*) => { set!(@step $dst, $src; $($entry)*); };
        (@step $dst:expr, $src:expr;) => {};
        (@step $dst:expr, $src:expr; color $df:ident = $sf:ident, $($rest:tt)*) => {
            $dst.$df = $src.$sf.value_at(time).to_srgba();
            set!(@step $dst, $src; $($rest)*);
        };
        (@step $dst:expr, $src:expr; vec2 $df:ident = $sf:ident, $($rest:tt)*) => {
            $dst.$df = $src.$sf.value_at(time).to_array();
            set!(@step $dst, $src; $($rest)*);
        };
        (@step $dst:expr, $src:expr; u32 $df:ident = $sf:ident, $($rest:tt)*) => {
            $dst.$df = $src.$sf.value_at(time) as u32;
            set!(@step $dst, $src; $($rest)*);
        };
        (@step $dst:expr, $src:expr; $df:ident = $sf:ident, $($rest:tt)*) => {
            $dst.$df = $src.$sf.value_at(time);
            set!(@step $dst, $src; $($rest)*);
        };
        (@step $dst:expr, $src:expr; color $f:ident, $($rest:tt)*) => {
            set!(@step $dst, $src; color $f = $f, $($rest)*);
        };
        (@step $dst:expr, $src:expr; vec2 $f:ident, $($rest:tt)*) => {
            set!(@step $dst, $src; vec2 $f = $f, $($rest)*);
        };
        (@step $dst:expr, $src:expr; u32 $f:ident, $($rest:tt)*) => {
            set!(@step $dst, $src; u32 $f = $f, $($rest)*);
        };
        (@step $dst:expr, $src:expr; $f:ident, $($rest:tt)*) => {
            set!(@step $dst, $src; $f = $f, $($rest)*);
        };
    }
    match &background.generator {
        Gen::SolidColor(c) => return solid(width, height, c.color.value_at(time)),
        Gen::ColorGradient(c) => {
            u.common.kind = shader::BackgroundKind::ColorGradient;
            set!(u.gradient, c;
                u32 mode, u32 curve, angle = angle_degrees, scale,
                color color_a, color color_b, vec2 center, vec2 position, cycle_position,
            );
        }
        Gen::Grid(c) => {
            u.common.kind = shader::BackgroundKind::Grid;
            set!(u.grid, c;
                color background = background_color, color horizontal = horizontal_color,
                color vertical = vertical_color, vec2 spacing, vec2 line_width, vec2 position,
                rotation = rotation_degrees, u32 line_style, dash_length, dash_gap, dash_position,
                wobble_amount, wobble_scale, wobble_position, vec2 middle_padding,
                vec2 padding_randomness, seed,
            );
        }
        Gen::WhiteNoise(c) => {
            u.common.kind = shader::BackgroundKind::WhiteNoise;
            set!(u.noise, c;
                u32 distribution, u32 color_mode, color color_a, color color_b,
                brightness, contrast, seed,
            );
            u.noise.pixel_size = c.pixel_size.value_at(time).max(1);
            u.noise.epoch = if c.animated.value_at(time).get() {
                panko_media::background_noise_epoch(time, c.refresh_interval.value_at(time))
            } else {
                0
            };
        }
        Gen::PerlinNoise(c) => {
            u.common.kind = shader::BackgroundKind::PerlinNoise;
            set!(u.perlin, c;
                u32 mode, seed, scale, color color_a, color color_b, lacunarity, persistence,
                contrast, evolution, vec2 position, warp_amount, warp_scale,
            );
            u.perlin.octaves = c.octaves.value_at(time).clamp(1, 8);
        }
        Gen::CenteredLines(c) => {
            u.common.kind = shader::BackgroundKind::CenteredLines;
            set!(u.centered_lines, c;
                color background = background_color, color line = line_color, vec2 center,
                rotation_degrees, line_count, line_width, line_width_randomness, line_length,
                line_length_randomness, line_offset, line_offset_randomness, angular_randomness,
                fade_length, seed,
            );
        }
        Gen::Rainbow(c) => {
            u.common.kind = shader::BackgroundKind::Rainbow;
            set!(u.rainbow, c;
                u32 fill, u32 bands, band_count, angle = angle_degrees, vec2 center, scale,
                saturation, brightness, alpha, vec2 position, hue_position,
            );
        }
        Gen::Checkerboard(c) => {
            u.common.kind = shader::BackgroundKind::Checkerboard;
            set!(u.checker, c;
                color color_a, color color_b, vec2 cell_size, edge_softness, vec2 position,
                rotation = rotation_degrees,
            );
        }
        Gen::Voronoi(c) => {
            u.common.kind = shader::BackgroundKind::Voronoi;
            set!(u.voronoi, c;
                u32 fill, u32 metric, seed, cell_size, color color_a, color color_b,
                color edge_color, jitter, edge_width, vec2 position, motion_amount, motion_position,
            );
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
