//! Adaptive panel and flex geometry in logical coordinates.
use crate::{Rect, Vec2};
use ika::layout::flow::{Align, Child, Direction, Flow, Justify};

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
    fixed(bounds, gap, Direction::Row, items)
}

pub fn column<const N: usize>(bounds: Rect, gap: f32, items: [Item; N]) -> [Rect; N] {
    fixed(bounds, gap, Direction::Column, items)
}

pub fn aligned_row(bounds: Rect, gap: f32, justify: Justify, items: &[Item]) -> Vec<Rect> {
    resolve(bounds, gap, Direction::Row, justify, items)
}

pub fn stack(bounds: Rect, gap: f32, items: &[Item]) -> Vec<Rect> {
    resolve(bounds, gap, Direction::Column, Justify::Start, items)
}

fn child(item: Item, size: Vec2) -> Child {
    Child {
        size: item
            .size
            .min(size)
            .max(Vec2::ZERO)
            .to_array()
            .map(f64::from),
        grow: if item.stretch { 1.0 } else { 0.0 },
        shrink: 1.0,
        basis: None,
        absolute: false,
    }
}

fn rect_from_item(origin: Vec2, item: &ika::layout::flow::Item) -> Rect {
    Rect::from_min_size(
        origin + Vec2::from_array(item.position.map(|value| value as f32)),
        Vec2::from_array(item.size.map(|value| value as f32)),
    )
}

fn resolve_plan(
    bounds: Rect,
    gap: f32,
    direction: Direction,
    justify: Justify,
    children: &mut [Child],
) -> std::sync::Arc<ika::layout::flow::Plan> {
    let size = bounds.size();
    let main = if direction == Direction::Row {
        size.x
    } else {
        size.y
    };
    let gap = gap.min(main / children.len().saturating_sub(1).max(1) as f32);
    Flow {
        width: f64::from(size.x),
        height: Some(f64::from(size.y)),
        fit: false,
        direction,
        gap: f64::from(gap),
        padding: 0.0,
        justify,
        align: Align::Center,
        wrap: false,
    }
    .resolve(children, None)
    .expect("valid Nori flex geometry")
}

fn fixed<const N: usize>(
    bounds: Rect,
    gap: f32,
    direction: Direction,
    items: [Item; N],
) -> [Rect; N] {
    let size = bounds.size();
    let mut children = items.map(|item| child(item, size));
    let plan = resolve_plan(bounds, gap, direction, Justify::Start, &mut children);
    std::array::from_fn(|i| rect_from_item(bounds.min, &plan.items[i]))
}

/// Layout results are reused for paint, clipping, and input.
fn resolve(
    bounds: Rect,
    gap: f32,
    direction: Direction,
    justify: Justify,
    items: &[Item],
) -> Vec<Rect> {
    let size = bounds.size();
    let mut children: Vec<_> = items.iter().map(|&item| child(item, size)).collect();
    let plan = resolve_plan(bounds, gap, direction, justify, &mut children);
    plan.items
        .iter()
        .map(|item| rect_from_item(bounds.min, item))
        .collect()
}
pub use crate::math::clamp_size;
