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

const POPUP_GAP: f32 = 4.;

pub fn popup_height(view: Rect, anchor: Rect) -> f32 {
    (anchor.top() - view.top())
        .max(view.bottom() - anchor.bottom())
        .min(view.height())
        - POPUP_GAP
}

pub fn code_popup(view: Rect, anchor: Rect, size: Vec2, prefer_above: bool) -> Rect {
    let gap = POPUP_GAP;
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

/// Geometry shared by Find drawing, hit testing and IME caret placement.
/// At phone widths the switches and navigation move below the query.
#[derive(Clone, Copy)]
pub(super) struct FindPanel {
    pub bounds: Rect,
    pub scale: f32,
    pub stacked: bool,
    replace: bool,
}

impl FindPanel {
    const PAD: f32 = 6.;
    const ROW: f32 = 26.;
    const GAP: f32 = 4.;
    const ICON: f32 = 24.;

    pub fn new(view: Vec2, replace: bool, bottom: bool) -> Self {
        let edge = 8_f32.min(view.min_element() * 0.05);
        let available = view - Vec2::splat(2. * edge);
        let width = available.x.min(452.);
        let stacked = width < 356.;
        let rows = 1. + u8::from(stacked) as f32 + u8::from(replace) as f32;
        let height = 2. * Self::PAD + rows * (Self::ROW + Self::GAP) - Self::GAP;
        let scale = (width / 240.).min(available.y / height).min(1.);
        let size = Vec2::new(width, height * scale);
        let x = view.x - edge - width;
        let y = if bottom { view.y - edge - size.y } else { edge };
        Self {
            bounds: Rect::from_min_size(Vec2::new(x, y), size),
            scale,
            stacked,
            replace,
        }
    }

    pub fn controls(self) -> impl Iterator<Item = (crate::FindControl, Rect)> {
        use crate::FindControl::*;
        let width = self.bounds.width() / self.scale - 2. * Self::PAD;
        let row = |x: f32, y: f32, w: f32| {
            Rect::from_min_size(
                self.bounds.min + (Vec2::splat(Self::PAD) + Vec2::new(x, y)) * self.scale,
                Vec2::new(w, Self::ROW) * self.scale,
            )
        };
        let step = Self::ROW + Self::GAP;
        let icon = Self::ICON;
        let indent = icon;
        let secondary = if self.stacked { step } else { 0. };
        let nav = width - if self.stacked { 2. * icon } else { 3. * icon };
        let toggles = if self.stacked {
            indent
        } else {
            nav - 78. - 3. * icon
        };
        let status = toggles + 3. * icon;
        let end = if self.stacked { width - icon } else { toggles };
        let second = secondary + step;
        let all = if self.stacked { 50. } else { 94. };
        let replace = width - all - 68.;
        [
            (ToggleReplace, row(0., 0., icon)),
            (Query, row(indent, 0., end - indent - Self::GAP)),
            (CaseSensitive, row(toggles, secondary, icon)),
            (WholeWord, row(toggles + icon, secondary, icon)),
            (Regex, row(toggles + 2. * icon, secondary, icon)),
            (Status, row(status, secondary, nav - status)),
            (Previous, row(nav, secondary, icon)),
            (Next, row(nav + icon, secondary, icon)),
            (Close, row(width - icon, 0., icon)),
        ]
        .into_iter()
        .chain(
            self.replace
                .then(|| {
                    [
                        (
                            Replacement,
                            row(indent, second, replace - indent - Self::GAP),
                        ),
                        (Replace, row(replace, second, 68.)),
                        (ReplaceAll, row(width - all, second, all)),
                    ]
                })
                .into_iter()
                .flatten(),
        )
    }

    pub fn hit(self, point: Vec2) -> Option<crate::FindControl> {
        self.controls()
            .find_map(|(control, rect)| rect.contains(point).then_some(control))
    }
}
