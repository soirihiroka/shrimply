use super::{FontId, Nodes, Rect, Ui};
use nori_ui::{LinearProgress, Readout, theme::AlertStyle};
use shrimply_export::media::ProgressRow;

// Reserve the metric columns before the encoder reports its first sample.
pub(super) fn preferred_width() -> f32 {
    FontId::monospace().width("000000/000000  0000.0 fps  00h 00m 00s left")
}

pub(super) struct Layout {
    line: f32,
    gap: f32,
    bar_height: f32,
    stacked: bool,
}

impl Layout {
    pub(super) fn new(ui: &Ui<'_>, width: f32, style: AlertStyle) -> Self {
        Self {
            line: FontId::monospace()
                .line_height()
                .max(FontId::body().line_height())
                .ceil(),
            gap: style.title_gap,
            bar_height: LinearProgress::height(ui.theme.style),
            stacked: width < FontId::monospace().width("00000/00000  000.0 fps  00m 00s left"),
        }
    }

    fn row_height(&self) -> f32 {
        self.line * if self.stacked { 3. } else { 2. } + self.gap + self.bar_height
    }

    pub(super) fn height(&self, count: usize) -> f32 {
        (self.row_height() + self.gap) * count as f32 - self.gap
    }

    pub(super) fn draw(
        &self,
        ui: &mut Ui<'_>,
        area: Rect,
        rows: &[ProgressRow],
        bars: &mut Vec<LinearProgress>,
        mut nodes: Option<&mut Nodes>,
    ) {
        let color = ui.colors().on_dialog;
        let font = FontId::monospace();
        let percent = font.width("100%").ceil();
        let width = area.width();
        bars.resize_with(rows.len(), LinearProgress::default);
        let mut y = area.top();
        for (row, bar) in rows.iter().zip(bars) {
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
                self.bar_height,
            );
            bar.draw(ui, track, row.fraction.map(|f| f as f32));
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
