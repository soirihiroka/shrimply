use crate::canvas::{Color, FontId, Rect, TimelinePainter, Vec2, vec2};

pub const ROW_HEIGHT: f32 = 26.0;

pub struct Row<'a> {
    pub label: &'a str,
    pub depth: usize,
    pub expanded: Option<bool>,
}

impl Row<'_> {
    pub fn draw(&self, painter: &TimelinePainter<'_>, bounds: Rect, color: Color, hovered: bool) {
        if hovered {
            painter.rect_filled(bounds, 6.0, color.alpha_multiply(0.08));
        }
        let x = (self.depth as f32 * 14.0 + 5.0).min((bounds.width() - 40.0).max(0.0));
        if let Some(expanded) = self.expanded {
            let symbol = if expanded {
                "pan-down-symbolic"
            } else {
                "pan-end-symbolic"
            };
            nori_ui::icon(
                painter,
                symbol,
                Rect::from_center_size(
                    vec2(bounds.left() + x + 6.0, bounds.center().y),
                    Vec2::splat(12.0),
                ),
                color,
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
