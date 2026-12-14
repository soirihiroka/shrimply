use panko::Color;
use panko_core::{Time, fraction_floor_i64, fraction_from_integer};
use shrimply_components_nori::canvas::{FontId, Rect, Stroke, StrokeKind, TimelinePainter, vec2};

pub const CONTENT_HEIGHT: i32 = 52;
pub const MAX_FRAME_WIDTH: f64 = 48.0;
pub const GRAPH_PAD: f64 = 12.0;
const FRAME_CELL_MIN_WIDTH: f64 = 6.0;
const FRAME_LABEL_MIN_WIDTH: f64 = 64.0;
const FRAME_LABEL_ALPHA: f32 = 0.7;
const FRAME_SHADE_ALPHA: f32 = 0.22;

pub struct Draw<'a> {
    pub painter: &'a TimelinePainter<'a>,
    pub width: f64,
    pub content_height: f64,
    pub ruler_height: f64,
    pub domain: (Time, Time),
    pub frame_step: Time,
    pub border_color: Color,
    pub foreground_color: Color,
    pub shade_color: Color,
}

pub fn draw(draw: Draw<'_>) {
    if draw.frame_step <= Time::ZERO {
        return;
    }
    let fw = frame_width(draw.width, draw.domain, draw.frame_step);
    let stride = ((FRAME_CELL_MIN_WIDTH / fw).ceil().max(1.0) as u64).next_power_of_two() as i64;
    let frame_of = |t: Time| {
        fraction_floor_i64(t.seconds / draw.frame_step.seconds)
            .expect("visible keyframe domain exceeds the exact frame range")
    };
    let first_frame = frame_of(draw.domain.0).div_euclid(stride) * stride;
    let last_frame = frame_of(draw.domain.1) + 1;
    let label_stride =
        (((FRAME_LABEL_MIN_WIDTH / fw).ceil().max(5.0) as i64) + 4).div_euclid(5) * 5;
    let (top, height) = (
        draw.ruler_height,
        (draw.content_height - draw.ruler_height).max(0.0),
    );
    let border = Stroke::new(1.0, draw.border_color);
    let shade = draw.shade_color.alpha_multiply(FRAME_SHADE_ALPHA);
    let label_color = draw.foreground_color.alpha_multiply(FRAME_LABEL_ALPHA);
    let at = |f| Time {
        seconds: draw.frame_step.seconds * fraction_from_integer(f),
    };
    let mut frame = first_frame;
    while frame <= last_frame {
        let left = time_x(at(frame), draw.width, draw.domain).max(GRAPH_PAD);
        let right = time_x(at(frame + stride), draw.width, draw.domain).min(draw.width - GRAPH_PAD);
        if right > left {
            let bounds = Rect::from_min_size(
                vec2(left as f32, top as f32),
                vec2((right - left) as f32, height as f32),
            );
            let major = frame.rem_euclid(label_stride) == 0;
            if major {
                draw.painter.rect_filled(bounds, 0, shade);
            }
            draw.painter
                .rect_stroke(bounds, 0, border, StrokeKind::Inside);
            if frame == 0 || major {
                let label = if frame == 0 {
                    "1".to_string()
                } else {
                    frame.to_string()
                };
                draw.painter.system_text(
                    vec2((left + 2.0) as f32, (top - 5.0) as f32),
                    label,
                    FontId::proportional(9.0),
                    label_color,
                );
            }
        }
        frame += stride;
    }
}

pub fn key_y(content_height: f64, ruler_height: f64) -> f64 {
    ruler_height + (content_height - ruler_height) / 2.0
}

pub fn key_x(time: Time, width: f64, domain: (Time, Time), frame_step: Time) -> f64 {
    time_x(time, width, domain) + frame_width(width, domain, frame_step) / 2.0
}

pub fn frame_width(width: f64, domain: (Time, Time), frame_step: Time) -> f64 {
    frame_step.as_secs_f64() / seconds_per_pixel(width, domain)
}

pub fn plot_width(width: f64) -> f64 {
    (width - GRAPH_PAD * 2.0).max(1.0)
}

pub fn time_x(time: Time, width: f64, domain: (Time, Time)) -> f64 {
    let duration = domain
        .1
        .saturating_sub(domain.0)
        .as_secs_f64()
        .max(f64::EPSILON);
    GRAPH_PAD + (time.as_secs_f64() - domain.0.as_secs_f64()) / duration * (width - GRAPH_PAD * 2.0)
}

pub fn seconds_per_pixel(width: f64, domain: (Time, Time)) -> f64 {
    domain
        .1
        .saturating_sub(domain.0)
        .as_secs_f64()
        .max(f64::EPSILON)
        / plot_width(width)
}
