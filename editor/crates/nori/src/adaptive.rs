//! Adaptive panel and flex geometry in logical coordinates.
use crate::{Rect, Vec2};
use ika::layout::flow::{Align, Child, Direction, Flow, Justify};

#[derive(Clone, Copy)]
pub struct Sidebar {
    pub width: f32,
    pub compact_width: f32,
    pub min_content: f32,
}

#[derive(Clone, Copy)]
pub struct ResolvedSidebar {
    pub sidebar: Rect,
    pub content: Rect,
    pub compact: bool,
}

impl Sidebar {
    pub fn resolve(self, bounds: Rect) -> ResolvedSidebar {
        let compact = bounds.width() < self.width + self.min_content;
        let width = if compact {
            self.compact_width
        } else {
            self.width
        };
        let [sidebar, content] = row(
            bounds,
            0.0,
            [
                Item::fixed(Vec2::new(width, bounds.height())),
                Item::stretch(Vec2::new(0.0, bounds.height())),
            ],
        );
        ResolvedSidebar {
            sidebar,
            content,
            compact,
        }
    }
}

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
    resolve(bounds, gap, Direction::Row, Justify::Start, &items)
        .try_into()
        .expect("same number of Nori row items")
}

pub fn column<const N: usize>(bounds: Rect, gap: f32, items: [Item; N]) -> [Rect; N] {
    resolve(bounds, gap, Direction::Column, Justify::Start, &items)
        .try_into()
        .expect("same number of Nori column items")
}

pub fn aligned_row(bounds: Rect, gap: f32, justify: Justify, items: &[Item]) -> Vec<Rect> {
    resolve(bounds, gap, Direction::Row, justify, items)
}

pub fn stack(bounds: Rect, gap: f32, items: &[Item]) -> Vec<Rect> {
    resolve(bounds, gap, Direction::Column, Justify::Start, items)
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
    let main = if direction == Direction::Row {
        size.x
    } else {
        size.y
    };
    let gap = gap.min(main / items.len().saturating_sub(1).max(1) as f32);
    let mut children: Vec<_> = items
        .iter()
        .map(|item| Child {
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
        })
        .collect();
    let plan = Flow {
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
    .resolve(&mut children, None)
    .expect("valid Nori flex geometry");
    plan.items
        .iter()
        .map(|item| {
            Rect::from_min_size(
                bounds.min + Vec2::from_array(item.position.map(|value| value as f32)),
                Vec2::from_array(item.size.map(|value| value as f32)),
            )
        })
        .collect()
}
