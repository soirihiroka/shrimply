use super::*;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Icon(pub &'static str);

const ITEM_ICON_SIZE: f32 = 16.0;
const ITEM_ICON_PADDING: f32 = 6.0;
pub fn draw_track_toggle_icon(
    painter: &TimelinePainter,
    rect: Rect,
    kind: TrackKind,
    enabled: bool,
    color: Color,
) {
    let icon = match (kind, enabled) {
        (TrackKind::Audio, false) => Icon("audio-volume-muted-symbolic"),
        (_, false) => Icon("view-conceal-symbolic"),
        (TrackKind::Video, true) => Icon("view-reveal-symbolic"),
        (TrackKind::Comment, true) => Icon("rich-text-symbolic"),
        (TrackKind::Caption, true) => Icon("media-view-subtitles-symbolic"),
        (TrackKind::Audio, true) => Icon("audio-volume-high-symbolic"),
    };
    draw_icon(painter, rect, icon, color);
}

pub fn draw_icon(painter: &TimelinePainter, rect: Rect, icon: Icon, color: Color) {
    draw_icon_with_stylesheet(painter, rect, icon, color, None);
}

pub(super) fn draw_icon_with_stylesheet(
    painter: &TimelinePainter,
    rect: Rect,
    icon: Icon,
    color: Color,
    stylesheet: Option<&str>,
) {
    let size = rect.width().min(rect.height()).min(16.0);
    let icon_rect = Rect::from_center_size(rect.center(), vec2(size, size));
    ika::icons::draw_with_stylesheet(
        painter.canvas(),
        icon.0,
        shrimply_components_nori::canvas::ika_rect(icon_rect),
        color,
        stylesheet,
    )
    .expect("draw bundled timeline icon");
}

pub fn draw_item_icon(painter: &TimelinePainter, item_rect: Rect, icon: Icon, color: Color) {
    if item_rect.width() < ITEM_ICON_SIZE + ITEM_ICON_PADDING * 2.0 {
        return;
    }
    let icon_rect = Rect::from_min_size(
        vec2(
            item_rect.min.x + ITEM_ICON_PADDING,
            item_rect.center().y - ITEM_ICON_SIZE / 2.0,
        ),
        vec2(ITEM_ICON_SIZE, ITEM_ICON_SIZE),
    );
    draw_icon(painter, icon_rect, icon, color);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn draw_item_lock(painter: &TimelinePainter, bounds: Rect, color: Color) {
    const SIZE: f32 = 10.0;
    const GAP: f32 = 2.0;
    let x = bounds.min.x + ITEM_ICON_PADDING + ITEM_ICON_SIZE + GAP;
    if x + SIZE + ITEM_ICON_PADDING <= bounds.max.x {
        draw_icon(
            painter,
            Rect::from_min_size(vec2(x, bounds.center().y - SIZE / 2.0), vec2(SIZE, SIZE)),
            Icon("changes-prevent-symbolic"),
            color,
        );
    }
}
