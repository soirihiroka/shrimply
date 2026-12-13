//! Bounded flex reflow cache and layout in logical coordinates.

use std::{cell::RefCell, collections::HashMap, sync::Arc};
use taffy::{Rect, prelude::*};

const MAX_CACHED_LAYOUTS: usize = 64;
const MAX_CACHED_ITEMS: usize = 32_768;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

#[derive(PartialEq, Eq, Hash)]
struct ChildKey {
    size: [u64; 2],
    grow: u64,
    shrink: u64,
    basis: Option<(u64, bool)>,
    absolute: bool,
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    width: u64,
    fit: bool,
    height: Option<u64>,
    gap: u64,
    padding: u64,
    direction: Direction,
    justify: u8,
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

#[derive(Default)]
struct FlowCache {
    entries: HashMap<Key, Arc<Plan>>,
    cached_items: usize,
    scratch: Vec<ChildKey>,
}

thread_local! {
    static CACHE: RefCell<FlowCache> = RefCell::new(FlowCache::default());
}

fn coordinate(value: f64) -> Result<f32, String> {
    let converted = value as f32;
    if !converted.is_finite() || value != 0. && converted == 0. {
        Err("layout dimension exceeds Taffy numeric range".into())
    } else {
        Ok(converted)
    }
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
        let key_children = CACHE.with_borrow_mut(|cache| {
            let mut buf = std::mem::take(&mut cache.scratch);
            buf.clear();
            buf.extend(children.iter().map(|child| ChildKey {
                size: child.size.map(f64::to_bits),
                grow: child.grow.to_bits(),
                shrink: child.shrink.to_bits(),
                basis: child.basis.map(|basis| match basis {
                    Basis::Length(v) => (v.to_bits(), false),
                    Basis::Percent(v) => (v.to_bits(), true),
                }),
                absolute: child.absolute,
            }));
            buf
        });
        let mut key = Key {
            width: self.width.to_bits(),
            fit: self.fit,
            height: self.height.map(f64::to_bits),
            gap: self.gap.to_bits(),
            padding: self.padding.to_bits(),
            direction: self.direction,
            justify: self.justify as u8,
            align: self.align,
            wrap: self.wrap,
            children: key_children,
        };
        if let Some(plan) = CACHE.with_borrow_mut(|cache| {
            let hit = cache.entries.get(&key).cloned();
            if hit.is_some() {
                cache.scratch = std::mem::take(&mut key.children);
            }
            hit
        }) {
            return Ok(plan);
        }

        let mut tree: TaffyTree<()> = TaffyTree::with_capacity(children.len() + 1);
        tree.disable_rounding();
        let nodes = children
            .iter()
            .map(|child| {
                let style = Style {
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
                        Some(Basis::Length(v)) => length(coordinate(v)?),
                        Some(Basis::Percent(v)) => percent(coordinate(v)?),
                        None => Dimension::AUTO,
                    },
                    ..Style::default()
                };
                tree.new_leaf(style).map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, String>>()?;

        let width_limit = coordinate(self.width)?;
        let padding = length(coordinate(self.padding)?);
        let gap = length(coordinate(self.gap)?);
        let root_style = Style {
            display: Display::Flex,
            size: Size {
                width: if self.fit {
                    Dimension::AUTO
                } else {
                    length(width_limit)
                },
                height: self
                    .height
                    .map(|h| coordinate(h).map(length))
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
        };
        let available = Size {
            width: if self.fit {
                AvailableSpace::Definite(width_limit)
            } else {
                AvailableSpace::MaxContent
            },
            height: AvailableSpace::MaxContent,
        };
        let root = tree
            .new_with_children(root_style, &nodes)
            .map_err(|e| e.to_string())?;
        tree.compute_layout(root, available)
            .map_err(|e| e.to_string())?;
        let root_layout = tree.layout(root).map_err(|e| e.to_string())?;
        let items = nodes
            .into_iter()
            .zip(children.iter())
            .map(|(node, child)| {
                let l = tree.layout(node).map_err(|e| e.to_string())?;
                let position = [f64::from(l.location.x), f64::from(l.location.y)];
                let size = [f64::from(l.size.width), f64::from(l.size.height)];
                if position.iter().chain(size.iter()).any(|v| !v.is_finite()) {
                    return Err("Taffy layout overflow".into());
                }
                Ok(Item {
                    position,
                    size,
                    input_size: child.size,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let plan = Arc::new(Plan {
            size: [
                f64::from(root_layout.size.width),
                f64::from(root_layout.size.height),
            ],
            items: items.into(),
        });
        if children.len() <= MAX_CACHED_ITEMS {
            CACHE.with_borrow_mut(|cache| {
                if cache.entries.len() >= MAX_CACHED_LAYOUTS
                    || cache.cached_items + children.len() > MAX_CACHED_ITEMS
                {
                    cache.entries.clear();
                    cache.cached_items = 0;
                }
                cache.cached_items += children.len();
                cache.entries.insert(key, plan.clone());
            });
        } else {
            CACHE.with_borrow_mut(|cache| cache.scratch = key.children);
        }
        Ok(plan)
    }
}
