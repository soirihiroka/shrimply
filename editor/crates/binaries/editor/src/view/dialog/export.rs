use super::{FontId, Nodes, Rect, Ui};
use nori_ui::{
    Readout, Theme,
    theme::{AlertStyle, ScaleStyle},
};
use shrimply_export::media::ProgressRow;

// Reserve the metric columns before the encoder reports its first sample.
pub(super) fn preferred_width() -> f32 {
    FontId::monospace().width("000000/000000  0000.0 fps  00h 00m 00s left")
}

pub(super) struct Layout {
    line: f32,
    gap: f32,
    bar: ScaleStyle,
    stacked: bool,
}

impl Layout {
    pub(super) fn new(ui: &Ui<'_>, width: f32, style: AlertStyle) -> Self {
        let mut bar = ui.theme.scale_style(0., 0.);
        // Material's interactive slider track is thicker than a progress bar.
        bar.thickness = bar.thickness.min(6.);
        // Keep progress visible when LiquidGlass dims unfocused sliders.
        bar.highlight = bar.highlight.with_alpha(1.);
        Self {
            line: FontId::monospace()
                .line_height()
                .max(FontId::body().line_height())
                .ceil(),
            gap: style.title_gap,
            bar,
            stacked: width < FontId::monospace().width("00000/00000  000.0 fps  00m 00s left"),
        }
    }

    fn row_height(&self) -> f32 {
        self.line * if self.stacked { 3. } else { 2. } + self.gap + self.bar.thickness
    }

    pub(super) fn height(&self, count: usize) -> f32 {
        (self.row_height() + self.gap) * count as f32 - self.gap
    }

    pub(super) fn draw(
        &self,
        ui: &mut Ui<'_>,
        area: Rect,
        rows: &[ProgressRow],
        mut nodes: Option<&mut Nodes>,
    ) {
        let color = ui.colors().on_dialog;
        let font = FontId::monospace();
        let percent = font.width("100%").ceil();
        let width = area.width();
        let radius = self.bar.thickness * 0.5;
        let mut y = area.top();
        for row in rows {
            let line = |x, y, w| Rect::from_xywh(area.left() + x, y, w, self.line);
            ui.painter.text_ellipsized(
                line(0., y, width - percent - self.gap),
                &row.label,
                FontId::body().semibold(),
                color,
            );
            ui.draw(
                Readout {
                    text: &row.percent(),
                    trailing: true,
                },
                line(width - percent, y, percent),
            );

            let track = Rect::from_xywh(
                area.left(),
                y + self.line + self.gap * 0.5,
                width,
                self.bar.thickness,
            );
            ui.painter.rect_filled(track, radius, self.bar.track);
            let fill = nori_ui::progress_bar(track, row.fraction.map(|f| f as f32));
            ui.controls.animating |= row.fraction.is_none();
            if fill.width() > 0. {
                ui.painter.rect_filled(fill, radius, self.bar.highlight);
            }
            if let Some(nodes) = nodes.as_deref_mut() {
                nodes.push((
                    "dialog.progress",
                    "progressbar",
                    ui.surface_bounds(ui.hit_bounds(track)),
                ));
            }

            let top = track.bottom() + self.gap * 0.5;
            if let Some(timing) = &row.timing {
                let count_width = if self.stacked { width } else { width / 3. };
                let count = line(0., top, count_width);
                let left = if self.stacked {
                    area.left()
                } else {
                    count.right()
                };
                let metrics_top = if self.stacked { count.bottom() } else { top };
                let split = left + (area.right() - left) * 0.5;
                let rate = Rect::from_xywh(left, metrics_top, split - left - self.gap, self.line);
                let eta = Rect::from_xywh(split, metrics_top, area.right() - split, self.line);
                for (value, bounds) in [
                    (&row.detail, count),
                    (&timing.speed, rate),
                    (&timing.remaining, eta),
                ] {
                    if font.width(value) <= bounds.width() {
                        ui.draw(
                            Readout {
                                text: value,
                                trailing: true,
                            },
                            bounds,
                        );
                    } else {
                        ui.painter
                            .text_ellipsized(bounds, value, FontId::supporting(), color);
                    }
                }
            } else {
                ui.painter.text_ellipsized(
                    line(0., top, width),
                    &row.detail,
                    FontId::supporting(),
                    color,
                );
            }
            y += self.row_height() + self.gap;
        }
    }
}
