use crate::geometry::rect;
use crate::math::{fmt_stack, nice_tick_step};
use crate::metrics::{FRAME_TICK_MIN_WIDTH, RULER_HEIGHT, RULER_LABEL_ALPHA};
use crate::project::Project;
use crate::renderer::{Align2, Color, FontId, Stroke, TimelinePainter, vec2};
use crate::theme::Theme;
use crate::view::TimelineViewState;
use panko_core::{Fraction, Time};

#[derive(Clone, Copy)]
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
pub(crate) struct Ruler {
    timeline_x: f64,
    content_height: f64,
    frame_rate: Fraction,
    hide_zero_label: bool,
    grid_color: Color,
    label_color: Color,
    mode: TickMode,
    scroll_secs: f64,
    inv_spp: f64,
}

impl Ruler {
    pub fn new(
        view: TimelineViewState,
        project: &Project,
        timeline_x: f64,
        timeline_width: f64,
        content_height: f64,
        hide_zero_label: bool,
        theme: &Theme,
    ) -> Self {
        let scroll = Time::from_seconds_f64(view.scroll_seconds);
        let spp = Fraction::from(view.seconds_per_pixel);
        let start = scroll.max(Time::ZERO);
        let end = scroll
            .saturating_add(Time { seconds: spp }.scaled(Fraction::from(timeline_width)))
            .max(start);
        let frame_pixels = if spp <= Fraction::from(0) {
            1.0
        } else {
            panko_core::time_ratio_f64(project.frame_step(), Time { seconds: spp })
        };
        let mode = if frame_pixels >= FRAME_TICK_MIN_WIDTH {
            TickMode::Frames {
                start: panko_core::nonnegative_frame_index(start, project.fps)
                    .expect("project frame rate must be positive"),
                end: panko_core::frame_count(end, project.fps)
                    .expect("project frame rate must be positive"),
                label_every: (48.0 / frame_pixels.max(1.0)).ceil().max(1.0) as u64,
            }
        } else {
            let step = nice_tick_step(spp);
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
        let scroll_secs = scroll.as_secs_f64();
        let inv_spp = if view.seconds_per_pixel > 0.0 {
            1.0 / view.seconds_per_pixel
        } else {
            0.0
        };
        Self {
            timeline_x,
            content_height,
            frame_rate: project.fps,
            hide_zero_label,
            grid_color: theme.sidebar_shade,
            label_color: theme.view_fg.alpha_multiply(RULER_LABEL_ALPHA),
            mode,
            scroll_secs,
            inv_spp,
        }
    }

    #[inline]
    fn tick_x(&self, time: Time) -> f64 {
        self.timeline_x + (time.as_secs_f64() - self.scroll_secs) * self.inv_spp
    }

    fn ticks(&self) -> impl Iterator<Item = (Time, Option<u64>)> + '_ {
        let mut mode = self.mode;
        std::iter::from_fn(move || match &mut mode {
            TickMode::Frames { start, end, .. } => {
                if *start > *end {
                    return None;
                }
                let frame = *start;
                *start += 1;
                let time = panko_core::time_from_frame(frame, self.frame_rate)
                    .expect("visible project frame must have an exact time");
                Some((time, Some(frame)))
            }
            TickMode::Steps { first, step, end } => {
                while *first <= *end {
                    let cur = *first;
                    *first = first.saturating_add(*step);
                    if cur >= Time::ZERO {
                        return Some((cur, None));
                    }
                }
                None
            }
        })
    }

    pub fn draw_grid(&self, painter: &TimelinePainter) {
        let top = (RULER_HEIGHT - 5.0) as f32;
        let bottom = (self.content_height - 5.0).max(RULER_HEIGHT - 5.0) as f32;
        painter.stroke_segments(
            self.ticks().map(|(time, _)| {
                let x = (self.tick_x(time) + 0.5) as f32;
                [vec2(x, top), vec2(x, bottom)]
            }),
            Stroke::new(1.0, self.grid_color),
        );
    }

    pub fn draw_labels(&self, painter: &TimelinePainter) {
        let mut buf = [0u8; 32];
        let label_every = match self.mode {
            TickMode::Frames { label_every, .. } => label_every,
            TickMode::Steps { .. } => 1,
        };
        for (time, frame) in self.ticks() {
            let label = match frame {
                Some(f) if (!self.hide_zero_label || f > 0) && f % label_every == 0 => {
                    fmt_stack(&mut buf, format_args!("{f}"))
                }
                Some(_) => continue,
                None if !self.hide_zero_label || time > Time::ZERO => {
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
                None => continue,
            };
            painter.text(
                vec2((self.tick_x(time) + 3.0) as f32, 7.0),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(12.0),
                self.label_color,
            );
        }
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
