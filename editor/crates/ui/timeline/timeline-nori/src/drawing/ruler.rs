use crate::geometry::rect;
use crate::math::{fmt_stack, nice_tick_step};
use crate::metrics::RULER_HEIGHT;
use crate::renderer::{Align2, Color, FontId, Stroke, TimelinePainter, vec2};
use panko_core::{Fraction, Time};

#[derive(Clone, Copy)]
pub struct TimelineScale {
    pub scroll_seconds: Time,
    pub seconds_per_pixel: Fraction,
}

impl TimelineScale {
    pub fn new(scroll_seconds: Time, seconds_per_pixel: Fraction) -> Self {
        Self {
            scroll_seconds,
            seconds_per_pixel,
        }
    }

    pub fn time_to_x(self, time: Time, x: f64) -> f64 {
        x + panko_core::time_ratio_f64(
            time.signed_sub(self.scroll_seconds),
            Time {
                seconds: self.seconds_per_pixel,
            },
        )
    }

    pub fn frame_width(self, frame_step_seconds: Time) -> f64 {
        if self.seconds_per_pixel <= Fraction::from(0) {
            return 1.0;
        }
        panko_core::time_ratio_f64(
            frame_step_seconds,
            Time {
                seconds: self.seconds_per_pixel,
            },
        )
    }
}

pub struct RulerStyle {
    pub height: f64,
    pub frame_tick_min_width: f64,
    pub grid_color: Color,
    pub label_color: Color,
}

pub struct RulerDraw {
    pub scale: TimelineScale,
    pub timeline_x: f64,
    pub timeline_width: f64,
    pub content_height: f64,
    pub frame_step_seconds: Time,
    pub frame_rate: Fraction,
    pub hide_zero_label: bool,
    pub style: RulerStyle,
}

enum TickMode {
    Frames {
        start: u64,
        end: u64,
        label_every: u64,
    },
    Steps {
        first: Time,
        step: Time,
        end: Time,
    },
}

/// Zero-allocation streaming timeline ruler.
pub struct Ruler {
    draw: RulerDraw,
    mode: TickMode,
    scroll_secs: f64,
    inv_spp: f64,
}

impl Ruler {
    pub fn new(draw: RulerDraw) -> Self {
        let start = draw.scale.scroll_seconds.max(Time::ZERO);
        let end = draw
            .scale
            .scroll_seconds
            .saturating_add(
                Time {
                    seconds: draw.scale.seconds_per_pixel,
                }
                .scaled(Fraction::from(draw.timeline_width)),
            )
            .max(start);
        let frame_pixels = draw.scale.frame_width(draw.frame_step_seconds);
        let mode = if frame_pixels >= draw.style.frame_tick_min_width {
            TickMode::Frames {
                start: panko_core::nonnegative_frame_index(start, draw.frame_rate)
                    .expect("project frame rate must be positive"),
                end: panko_core::frame_count(end, draw.frame_rate)
                    .expect("project frame rate must be positive"),
                label_every: (48.0 / frame_pixels.max(1.0)).ceil().max(1.0) as u64,
            }
        } else {
            let step = nice_tick_step(draw.scale.seconds_per_pixel);
            let first =
                panko_core::fraction_floor_i64(start.seconds / step).expect("finite ruler start");
            TickMode::Steps {
                first: Time {
                    seconds: Fraction::from(first) * step,
                },
                step: Time { seconds: step },
                end,
            }
        };
        let scroll_secs = draw.scale.scroll_seconds.as_secs_f64();
        let spp = panko_core::fraction_as_f64(draw.scale.seconds_per_pixel);
        let inv_spp = if spp > 0.0 { 1.0 / spp } else { 0.0 };
        Self {
            draw,
            mode,
            scroll_secs,
            inv_spp,
        }
    }

    #[inline]
    fn tick_x(&self, time: Time) -> f64 {
        self.draw.timeline_x + (time.as_secs_f64() - self.scroll_secs) * self.inv_spp
    }

    fn for_each_tick(&self, mut visit: impl FnMut(Time, Option<u64>)) {
        match self.mode {
            TickMode::Frames {
                start,
                end,
                label_every,
            } => {
                for frame in start..=end {
                    let time = panko_core::time_from_frame(frame, self.draw.frame_rate)
                        .expect("visible project frame must have an exact time");
                    let show =
                        (!self.draw.hide_zero_label || frame > 0) && frame % label_every == 0;
                    visit(time, show.then_some(frame));
                }
            }
            TickMode::Steps { first, step, end } => {
                let mut tick = first;
                while tick <= end {
                    if tick >= Time::ZERO {
                        let show = !self.draw.hide_zero_label || tick > Time::ZERO;
                        visit(tick, show.then_some(u64::MAX));
                    }
                    tick = tick.saturating_add(step);
                }
            }
        }
    }

    pub fn draw_grid(&self, painter: &TimelinePainter) {
        let d = &self.draw;
        let top = (d.style.height - 5.0) as f32;
        let bottom = (d.content_height - 5.0).max(d.style.height - 5.0) as f32;
        let mut segments = Vec::new();
        self.for_each_tick(|time, _| {
            let x = (self.tick_x(time) + 0.5) as f32;
            segments.push([vec2(x, top), vec2(x, bottom)]);
        });
        painter.stroke_segments(segments, Stroke::new(1.0, d.style.grid_color));
    }

    pub fn draw_labels(&self, painter: &TimelinePainter) {
        let d = &self.draw;
        let mut buf = [0u8; 32];
        self.for_each_tick(|time, label_kind| {
            let Some(kind) = label_kind else {
                return;
            };
            let label = match self.mode {
                TickMode::Frames { .. } => fmt_stack(&mut buf, format_args!("{kind}")),
                TickMode::Steps { .. } => {
                    let seconds = time.as_secs_f64();
                    if seconds < 60.0 {
                        fmt_stack(&mut buf, format_args!("{seconds:.1}s"))
                    } else {
                        let total = panko_core::fraction_round_nonnegative_u64(time.seconds);
                        let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
                        if h > 0 {
                            fmt_stack(&mut buf, format_args!("{h}:{m:02}:{s:02}"))
                        } else {
                            fmt_stack(&mut buf, format_args!("{m}:{s:02}"))
                        }
                    }
                }
            };
            painter.text(
                vec2((self.tick_x(time) + 3.0) as f32, 7.0),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(12.0),
                d.style.label_color,
            );
        });
    }
}

// Match libadwaita's top undershoot gradient and inset edge.
pub(crate) fn draw_scroll_shadow(painter: &TimelinePainter, width: f64, shade: Color) {
    use ika::{
        draw::{Corners, FillRule, box_path},
        gpu::scene::{Brush, Spread},
    };

    const SHADOW_DEPTH: f32 = 4.0;
    const SHADE_OPACITY: f32 = 0.75;
    let top = RULER_HEIGHT as f32;
    let shade = shade.alpha_multiply(SHADE_OPACITY);
    let [r, g, b, a] = shade.to_array();
    let path = box_path(
        ika::draw::rect([0.0, top, width as f32, top + SHADOW_DEPTH]),
        Corners::Round(0.0),
    );
    let gradient = Brush::linear(
        vec![[r, g, b, a, 0.0], [r, g, b, 0.0, 1.0]],
        Brush::linear_axis(
            vec2(0.0, top),
            vec2(0.0, top + SHADOW_DEPTH),
            panko::Affine2::IDENTITY,
        ),
        Spread::Pad,
    );
    painter
        .canvas()
        .fill_brush(&path, gradient, FillRule::NonZero, None);
    painter.rect_filled(rect(0.0, f64::from(top), width, 1.0), 0, shade);
}
