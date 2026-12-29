use crate::{
    Frame, ResolvedTheme, Style, Theme,
    canvas::{Rect, vec2},
    math,
};
use ika::draw::{LineCap, StrokeOptions};
use nori::animation::Transition;
use std::hash::Hash;

/// Motion belongs to the displayed stage, independent of encoder updates.
#[derive(Default)]
pub struct LinearProgress {
    amplitude: Transition,
}

impl LinearProgress {
    pub fn height(style: Style) -> f32 {
        match style {
            // libadwaita widgets/_progress-bar.scss uses the scale colors but a taller trough.
            Style::Adwaita => 8.,
            Style::LiquidGlass => 6.,
            Style::MaterialExpressive => 10.,
        }
    }

    pub fn draw<A: Copy + Eq + Hash>(
        &mut self,
        frame: &mut Frame<'_, A, ResolvedTheme>,
        bounds: Rect,
        fraction: Option<f32>,
    ) {
        if !frame.is_visible(bounds) {
            return;
        }
        let fraction = fraction.map(|f| f.clamp(0., 1.));
        let style = frame.theme.scale_style(0., 0.);
        // Keep progress visible when LiquidGlass dims unfocused sliders.
        let color = style.highlight.with_alpha(1.);
        frame.controls.animating |= fraction.is_none();
        if frame.theme.style != Style::MaterialExpressive {
            let radius = bounds.height() * 0.5;
            frame.painter.rect_filled(bounds, radius, style.track);
            let fill = match (frame.theme.style, fraction) {
                // GtkProgressBar divides its trough into five activity blocks.
                (Style::Adwaita, None) => math::progress_pulse(bounds, 0.2),
                _ => math::progress_bar(bounds, fraction),
            };
            if fill.width() > 0. {
                frame.painter.rect_filled(fill, radius, color);
            }
            return;
        }

        // AndroidX LinearWavyProgressIndicator uses a 4dp line and gap.
        const STROKE: f32 = 4.;
        const GAP: f32 = 4.;
        let elapsed = math::activity_elapsed();
        let amplitude = math::wave_amplitude(&mut self.amplitude, fraction);
        frame.controls.animating |= amplitude > 0. || self.amplitude.pending();
        let stroke = StrokeOptions::default()
            .with_line_width(STROKE)
            .with_line_cap(LineCap::Round);
        let y = bounds.center().y;
        let line = |left: f32, right: f32, tint| {
            if right > left {
                frame.painter.rect_filled(
                    Rect::from_xywh(left, y - STROKE / 2., right - left, STROKE),
                    STROKE / 2.,
                    tint,
                );
            }
        };
        let mut cursor = bounds.left();
        let wavelength = if fraction.is_some() { 40. } else { 20. };
        for [start, end] in math::progress_lines(fraction, elapsed) {
            if end <= start {
                continue;
            }
            let left = bounds.left() + start * bounds.width();
            let right = bounds.left() + end * bounds.width();
            line(cursor, left - GAP, style.track);
            cursor = right + GAP;
            if right - left <= STROKE || amplitude == 0. {
                line(left, right, color);
            } else {
                let active = Rect::from_xywh(left, bounds.top(), right - left, bounds.height());
                let path = math::progress_wave(
                    active.expand(-STROKE / 2.),
                    wavelength,
                    amplitude,
                    elapsed,
                );
                frame.painter.canvas().stroke(&path, color, stroke);
            }
        }
        line(cursor, bounds.right(), style.track);
        if let Some(f) = fraction {
            let diameter = STROKE.min((1. - f) * bounds.width());
            if diameter > 0. {
                let radius = diameter * 0.5;
                frame
                    .painter
                    .circle_filled(vec2(bounds.right() - radius, y), radius, color);
            }
        }
    }
}
