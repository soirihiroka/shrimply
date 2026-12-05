//! Bounded flex reflow cache and layout in logical coordinates.

use super::*;
use std::{cell::RefCell, collections::BTreeMap, sync::Arc};

const MAX_CACHED_LAYOUTS: usize = 64;
const MAX_CACHED_ITEMS: usize = 32_768;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Align {
    Start,
    Center,
    End,
}

pub use ika_animation::temporal::Justify;

#[derive(Clone, Copy)]
pub struct Flow {
    pub width: f64,
    pub fit: bool,
    pub height: Option<f64>,
    pub gap: f64,
    pub padding: f64,
    pub direction: Direction,
    pub justify: Justify,
    pub align: Align,
    pub wrap: bool,
}

pub struct Child {
    pub size: [f64; 2],
    pub grow: f64,
    pub shrink: f64,
    pub basis: Option<Basis>,
    pub absolute: bool,
}

#[derive(Clone, Copy)]
pub enum Basis {
    Length(f64),
    Percent(f64),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct ChildKey {
    size: [u64; 2],
    grow: u64,
    shrink: u64,
    basis: Option<(u64, bool)>,
    absolute: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    width: u64,
    fit: bool,
    height: Option<u64>,
    gap: u64,
    padding: u64,
    direction: Direction,
    justify: Justify,
    align: Align,
    wrap: bool,
    children: Vec<ChildKey>,
}

#[derive(Clone, Copy)]
pub struct Item {
    pub position: [f64; 2],
    pub size: [f64; 2],
    pub input_size: [f64; 2],
}

pub struct Plan {
    pub items: Arc<[Item]>,
    pub size: [f64; 2],
}

thread_local! {
    static CACHE: RefCell<BTreeMap<Key, Arc<Plan>>> = const { RefCell::new(BTreeMap::new()) };
}

impl Flow {
    /// Lay out already measured children. When remeasuring the cross axis,
    /// pass the previous plan to preserve each child's original main-axis size.
    pub fn resolve(
        self,
        children: &mut [Child],
        previous: Option<&Plan>,
    ) -> Result<Arc<Plan>, String> {
        let main_axis = usize::from(self.direction == Direction::Column);
        if let Some(previous) = previous {
            if previous.items.len() != children.len() {
                return Err("layout reflow requires the same set of children".into());
            }
            for (child, item) in children.iter_mut().zip(previous.items.iter()) {
                if !child.absolute {
                    child.size[main_axis] = item.input_size[main_axis];
                }
            }
        }
        let key = Key {
            width: self.width.to_bits(),
            fit: self.fit,
            height: self.height.map(f64::to_bits),
            gap: self.gap.to_bits(),
            padding: self.padding.to_bits(),
            direction: self.direction,
            justify: self.justify,
            align: self.align,
            wrap: self.wrap,
            children: children
                .iter()
                .map(|child| ChildKey {
                    size: child.size.map(f64::to_bits),
                    grow: child.grow.to_bits(),
                    shrink: child.shrink.to_bits(),
                    basis: child.basis.map(|basis| match basis {
                        Basis::Length(value) => (value.to_bits(), false),
                        Basis::Percent(value) => (value.to_bits(), true),
                    }),
                    absolute: child.absolute,
                })
                .collect(),
        };
        if let Some(plan) = CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
            return Ok(plan);
        }

        let coordinate = |value: f64| -> Result<f32, String> {
            let converted = value as f32;
            if !converted.is_finite() || value != 0. && converted == 0. {
                Err("layout dimension exceeds Taffy numeric range".into())
            } else {
                Ok(converted)
            }
        };
        let leaf_styles = children.iter().map(|child| {
            Ok(Style {
                position: if child.absolute {
                    Position::Absolute
                } else {
                    Position::Relative
                },
                size: Size {
                    width: length(coordinate(child.size[0])?),
                    height: length(coordinate(child.size[1])?),
                },
                flex_grow: coordinate(child.grow)?,
                flex_shrink: coordinate(child.shrink)?,
                flex_basis: match child.basis {
                    Some(Basis::Length(value)) => length(coordinate(value)?),
                    Some(Basis::Percent(value)) => percent(coordinate(value)?),
                    None => Dimension::AUTO,
                },
                ..Style::default()
            })
        });
        let width_limit = coordinate(self.width)?;
        let padding = length(coordinate(self.padding)?);
        let gap = length(coordinate(self.gap)?);
        let solved = flex(
            Style {
                display: Display::Flex,
                size: Size {
                    width: if self.fit {
                        Dimension::AUTO
                    } else {
                        length(width_limit)
                    },
                    height: self
                        .height
                        .map(|height| coordinate(height).map(length))
                        .transpose()?
                        .unwrap_or(Dimension::AUTO),
                },
                max_size: Size {
                    width: if self.fit {
                        length(width_limit)
                    } else {
                        auto()
                    },
                    height: auto(),
                },
                flex_direction: match self.direction {
                    Direction::Row => FlexDirection::Row,
                    Direction::Column => FlexDirection::Column,
                },
                flex_wrap: if self.wrap {
                    FlexWrap::Wrap
                } else {
                    FlexWrap::NoWrap
                },
                gap: Size {
                    width: gap,
                    height: gap,
                },
                padding: Rect {
                    left: padding,
                    right: padding,
                    top: padding,
                    bottom: padding,
                },
                justify_content: match self.justify {
                    Justify::Start => JustifyContent::START,
                    Justify::Center => JustifyContent::CENTER,
                    Justify::End => JustifyContent::END,
                    Justify::SpaceBetween => JustifyContent::SPACE_BETWEEN,
                    Justify::SpaceAround => JustifyContent::SPACE_AROUND,
                    Justify::SpaceEvenly => JustifyContent::SPACE_EVENLY,
                },
                align_items: match self.align {
                    Align::Start => AlignItems::START,
                    Align::Center => AlignItems::CENTER,
                    Align::End => AlignItems::END,
                },
                align_content: AlignContent::START,
                ..Style::default()
            },
            leaf_styles,
            Size {
                width: if self.fit {
                    AvailableSpace::Definite(width_limit)
                } else {
                    AvailableSpace::MaxContent
                },
                height: AvailableSpace::MaxContent,
            },
        )?;
        let plan = Arc::new(Plan {
            size: solved.size,
            items: solved
                .items
                .into_iter()
                .zip(children.iter())
                .map(|(item, child)| Item {
                    position: item.position,
                    size: item.size,
                    input_size: child.size,
                })
                .collect(),
        });
        if children.len() <= MAX_CACHED_ITEMS {
            CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                if cache.len() >= MAX_CACHED_LAYOUTS
                    || cache.values().map(|plan| plan.items.len()).sum::<usize>() + children.len()
                        > MAX_CACHED_ITEMS
                {
                    cache.clear();
                }
                cache.insert(key, plan.clone());
            });
        }
        Ok(plan)
    }
}
