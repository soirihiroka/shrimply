use crate::canvas::{Color, FontId, Rect, Stroke, TimelinePainter, vec2};

pub const ROW_HEIGHT: f32 = 26.0;

pub struct Row<'a> {
    pub label: &'a str,
    pub depth: usize,
    pub expanded: Option<bool>,
}

impl Row<'_> {
    pub fn draw(&self, painter: &TimelinePainter<'_>, bounds: Rect, color: Color, hovered: bool) {
        let button = nori::button::Button::default().draw(
            nori::button::Config::new(bounds, color)
                .style(nori::button::Style::Flat)
                .interaction(hovered, false),
        );
        painter.canvas().rounded_rect(button.background);
        let x = (self.depth as f32 * 14.0 + 5.0).min((bounds.width() - 40.0).max(0.0));
        if let Some(expanded) = self.expanded {
            let center = vec2(bounds.left() + x + 6.0, bounds.center().y);
            let direction = if expanded {
                [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 3.0)]
            } else {
                [vec2(-2.0, -4.0), vec2(-2.0, 4.0), vec2(3.0, 0.0)]
            };
            painter.convex_polygon(
                &direction.map(|point| center + point),
                color,
                Stroke::none(),
            );
        }
        painter.system_text_ellipsized(
            Rect::from_xywh(
                bounds.left() + x + 16.0,
                bounds.top(),
                (bounds.width() - x - 20.0).max(0.0),
                bounds.height(),
            ),
            self.label,
            FontId::proportional(12.0),
            color,
        );
    }
}
