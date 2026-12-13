//! Adaptive panel and flex geometry in logical coordinates.
use crate::{Rect, Vec2};
use ika::layout::flow::Justify;

#[derive(Clone, Copy)]
pub struct Item {
    size: Vec2,
    stretch: bool,
}

impl Item {
    pub fn square(side: f32) -> Self {
        Self::fixed(Vec2::splat(side))
    }

    pub fn fixed(size: Vec2) -> Self {
        Self {
            size,
            stretch: false,
        }
    }

    pub fn stretch(size: Vec2) -> Self {
        Self {
            size,
            stretch: true,
        }
    }
}

pub fn row<const N: usize>(bounds: Rect, gap: f32, items: [Item; N]) -> [Rect; N] {
    fixed(bounds, gap, 0, items)
}

pub fn column<const N: usize>(bounds: Rect, gap: f32, items: [Item; N]) -> [Rect; N] {
    fixed(bounds, gap, 1, items)
}

pub fn aligned_row(bounds: Rect, gap: f32, justify: Justify, items: &[Item]) -> Vec<Rect> {
    let mut out = Vec::with_capacity(items.len());
    layout_flex(bounds, gap, 0, justify, items, |rect| out.push(rect));
    out
}

pub fn stack(bounds: Rect, gap: f32, items: &[Item]) -> Vec<Rect> {
    let mut out = Vec::with_capacity(items.len());
    layout_flex(bounds, gap, 1, Justify::Start, items, |rect| out.push(rect));
    out
}

fn fixed<const N: usize>(bounds: Rect, gap: f32, main: usize, items: [Item; N]) -> [Rect; N] {
    let mut out = [Rect::from_min_size(Vec2::ZERO, Vec2::ZERO); N];
    let mut i = 0;
    layout_flex(bounds, gap, main, Justify::Start, &items, |rect| {
        out[i] = rect;
        i += 1;
    });
    out
}

/// Direct single-line flex layout matching CSS Flexbox (`nowrap`, `align-items: center`,
/// `flex-shrink: 1`, `flex-grow: 0|1`) with zero heap allocation for fixed arrays.
fn layout_flex(
    bounds: Rect,
    gap: f32,
    main: usize,
    justify: Justify,
    items: &[Item],
    mut emit: impl FnMut(Rect),
) {
    let n = items.len();
    if n == 0 {
        return;
    }
    let cross = 1 - main;
    let size = bounds.size().max(Vec2::ZERO);
    let gap = gap
        .min(size[main] / n.saturating_sub(1).max(1) as f32)
        .max(0.0);
    let available = (size[main] - gap * n.saturating_sub(1) as f32).max(0.0);

    let mut sum_main = 0.0_f32;
    let mut grow_count = 0_usize;
    for item in items {
        sum_main += item.size[main].min(size[main]).max(0.0);
        grow_count += usize::from(item.stretch);
    }

    let free = available - sum_main;
    let (grow_delta, shrink_scale, remaining) = if free > 0.0 && grow_count > 0 {
        (free / grow_count as f32, 1.0, 0.0)
    } else if free < 0.0 && sum_main > 0.0 {
        (0.0, available / sum_main, 0.0)
    } else {
        (0.0, 1.0, free.max(0.0))
    };

    let (lead, extra) = match justify {
        Justify::Start => (0.0, 0.0),
        Justify::End => (remaining, 0.0),
        Justify::Center => (remaining * 0.5, 0.0),
        Justify::SpaceBetween if n > 1 => (0.0, remaining / (n - 1) as f32),
        Justify::SpaceBetween => (0.0, 0.0),
        Justify::SpaceAround => {
            let slot = remaining / n as f32;
            (slot * 0.5, slot)
        }
        Justify::SpaceEvenly => {
            let slot = remaining / (n + 1) as f32;
            (slot, slot)
        }
    };

    let mut cursor = bounds.min[main] + lead;
    let step_gap = gap + extra;
    for item in items {
        let clamped = item.size.min(size).max(Vec2::ZERO);
        let item_main = clamped[main] * shrink_scale + if item.stretch { grow_delta } else { 0.0 };
        let item_cross = clamped[cross];
        let mut pos = bounds.min;
        pos[main] = cursor;
        pos[cross] = bounds.min[cross] + (size[cross] - item_cross) * 0.5;
        let mut item_size = Vec2::ZERO;
        item_size[main] = item_main;
        item_size[cross] = item_cross;
        emit(Rect::from_min_size(pos, item_size));
        cursor += item_main + step_gap;
    }
}

pub use crate::math::clamp_size;
