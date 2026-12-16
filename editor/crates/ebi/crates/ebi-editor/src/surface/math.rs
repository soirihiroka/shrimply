use ika::draw::{Path, Point};
use panko::Vec2;
use panko_geometry::Rect;

/// Monaco's diagnostic pattern is a 45° zigzag in a 6 × 3 logical pixel tile.
/// Clip the tips and partial tiles, keeping the phase anchored to the text on scroll.
pub(super) fn squiggle(line: Rect, viewport: Rect) -> Option<(Rect, Path)> {
    const HEIGHT: f32 = 3.;
    const PERIOD: f32 = HEIGHT * 2.;
    const FIRST_TROUGH: f32 = 1.75;

    let top = line.bottom() - HEIGHT;
    let left = line.left().max(viewport.left());
    let right = line.right().min(viewport.right());
    if left >= right || top >= viewport.bottom() || line.bottom() <= viewport.top() {
        return None;
    }

    let start = line.left() + FIRST_TROUGH;
    let first = left - (left - start).rem_euclid(PERIOD);
    let count = ((right - first) / PERIOD).ceil() as usize;
    let mut path = Path::builder();
    path.begin(Point::new(first, line.bottom()));
    for i in 0..count {
        let x = first + i as f32 * PERIOD;
        path.line_to(Point::new(x + HEIGHT, top));
        path.line_to(Point::new(x + PERIOD, line.bottom()));
    }
    path.end(false);
    Some((
        Rect::from_xywh(left, top, right - left, HEIGHT),
        path.build(),
    ))
}

pub fn code_popup(view: Rect, anchor: Rect, size: Vec2, prefer_above: bool) -> Rect {
    let gap = 4.;
    let size = size.min(view.size());
    let top = anchor.top() - gap - size.y;
    let bottom = anchor.bottom() + gap;
    let above = if prefer_above {
        top >= view.top() || bottom + size.y > view.bottom()
    } else {
        bottom + size.y > view.bottom() && top >= view.top()
    };
    let pos = Vec2::new(anchor.left(), if above { top } else { bottom });
    Rect::from_min_size(pos.min(view.max - size).max(view.min), size)
}

pub fn first_choice(
    previous: Option<super::CompletionPopup>,
    selected: usize,
    count: usize,
    len: usize,
) -> usize {
    previous.map_or(0, |menu| menu.first).clamp(
        selected.saturating_sub(count - 1),
        selected.min(len - count),
    )
}
