use super::*;

pub(super) fn draw_labeled_item_box(
    painter: &TimelinePainter,
    item_rect: Rect,
    fill: Color,
    highlight: Option<Color>,
    label: &str,
) {
    if item_rect.width() <= 0.0 || item_rect.height() <= 0.0 {
        return;
    }

    painter.rect_filled(item_rect, 0, fill);
    draw_item_border(painter, item_rect, highlight);
    // Above this relative luminance, black has higher contrast than white.
    let text_color = if fill.to_linear().rec709_luma() >= 0.179 {
        Color::BLACK
    } else {
        Color::WHITE
    };
    draw_label(painter, item_rect, label, text_color);
}

pub fn draw_collaborator_selection(
    painter: &TimelinePainter,
    bounds: Rect,
    color: Color,
    fill_alpha: f32,
    locally_selected: bool,
) {
    // Keep the local selection outline visible when a collaborator selects the same item.
    let bounds = if locally_selected {
        let inset = ITEM_BORDER_STROKE_WIDTH;
        let horizontal = inset.min((bounds.width() - MIN_ITEM_PIXEL_WIDTH as f32).max(0.0) * 0.5);
        bounds.outset(-vec2(horizontal, inset))
    } else {
        bounds
    };
    painter.rect_filled(bounds, 0, color.alpha_multiply(fill_alpha));
    draw_item_border(painter, bounds, Some(color));
}

pub(super) fn draw_item_border(
    painter: &TimelinePainter,
    item_rect: Rect,
    highlight: Option<Color>,
) {
    let border_color = highlight.unwrap_or_else(|| theme::current().sidebar_border);
    let border = f64::from(ITEM_BORDER_STROKE_WIDTH)
        .min(f64::from(item_rect.width()) * 0.5)
        .min(f64::from(item_rect.height()) * 0.5);
    painter.rect_filled(
        rect(
            f64::from(item_rect.min.x),
            f64::from(item_rect.min.y),
            border,
            f64::from(item_rect.height()),
        ),
        0,
        border_color,
    );
    painter.rect_filled(
        rect(
            f64::from(item_rect.max.x) - border,
            f64::from(item_rect.min.y),
            border,
            f64::from(item_rect.height()),
        ),
        0,
        border_color,
    );
    painter.rect_filled(
        rect(
            f64::from(item_rect.min.x) + border,
            f64::from(item_rect.min.y),
            (f64::from(item_rect.width()) - border * 2.0).max(0.0),
            border,
        ),
        0,
        border_color,
    );
    painter.rect_filled(
        rect(
            f64::from(item_rect.min.x) + border,
            f64::from(item_rect.max.y) - border,
            (f64::from(item_rect.width()) - border * 2.0).max(0.0),
            border,
        ),
        0,
        border_color,
    );
}
