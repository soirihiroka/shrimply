use crate::canvas::{Color, FontId, Painter, Rect, Vec2, vec2};

pub const ROW_HEIGHT: f32 = 26.0;

pub struct Row<'a> {
    pub label: &'a str,
    pub depth: usize,
    pub expanded: Option<bool>,
}

impl Row<'_> {
    pub fn label_left(&self, bounds: Rect) -> f32 {
        bounds.left() + (self.depth as f32 * 14.0 + 5.0).min((bounds.width() - 40.0).max(0.0)) + 16.
    }

    pub fn draw(&self, painter: &Painter<'_>, bounds: Rect, color: Color, hovered: bool) {
        let label = self.draw_disclosure(painter, bounds, color, hovered);
        painter.text_ellipsized(label, self.label, FontId::proportional(12.0), color);
    }

    /// Paint the row chrome and return the space for a custom label.
    pub fn draw_disclosure(
        &self,
        painter: &Painter<'_>,
        bounds: Rect,
        color: Color,
        hovered: bool,
    ) -> Rect {
        if hovered {
            painter.rect_filled(bounds, 6.0, color.alpha_multiply(0.08));
        }
        let x = self.label_left(bounds);
        if let Some(expanded) = self.expanded {
            let symbol = if expanded {
                "pan-down-symbolic"
            } else {
                "pan-end-symbolic"
            };
            nori_ui::icon(
                painter,
                symbol,
                Rect::from_center_size(vec2(x - 10., bounds.center().y), Vec2::splat(12.0)),
                color,
            );
        }
        Rect::from_xywh(
            x,
            bounds.top(),
            (bounds.right() - x - 4.).max(0.0),
            bounds.height(),
        )
    }
}
