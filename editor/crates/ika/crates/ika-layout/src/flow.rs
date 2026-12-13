//! Bounded flex reflow cache and layout in logical coordinates.

use std::{cell::RefCell, collections::HashMap, sync::Arc};
use taffy::{NodeId, Rect, prelude::*};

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

impl Align {
    pub(crate) fn factor(self) -> f64 {
        match self {
            Self::Start => 0.,
            Self::Center => 0.5,
            Self::End => 1.,
        }
    }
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

struct FlowCache {
    entries: HashMap<Box<[u64]>, Arc<Plan>>,
    cached_items: usize,
    scratch: Vec<u64>,
    tree: TaffyTree<()>,
    nodes: Vec<NodeId>,
}

impl FlowCache {
    fn new() -> Self {
        let mut tree = TaffyTree::new();
        tree.disable_rounding();
        Self {
            entries: HashMap::new(),
            cached_items: 0,
            scratch: Vec::new(),
            tree,
            nodes: Vec::new(),
        }
    }
}

thread_local! {
    static CACHE: RefCell<FlowCache> = RefCell::new(FlowCache::new());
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
        CACHE.with_borrow_mut(|cache| {
            let flags = u64::from(self.fit)
                | (u64::from(self.wrap) << 1)
                | (u64::from(self.height.is_some()) << 2)
                | ((self.direction as u64) << 3)
                | ((self.align as u64) << 4)
                | (u64::from(self.justify as u8) << 6);
            cache.scratch.clear();
            cache.scratch.reserve(5 + children.len() * 6);
            cache.scratch.extend_from_slice(&[
                self.width.to_bits(),
                self.height.map_or(0, f64::to_bits),
                self.gap.to_bits(),
                self.padding.to_bits(),
                flags,
            ]);
            for c in children.iter() {
                let (basis, tag) = match c.basis {
                    None => (0, 0),
                    Some(Basis::Length(v)) => (v.to_bits(), 2),
                    Some(Basis::Percent(v)) => (v.to_bits(), 4),
                };
                cache.scratch.extend_from_slice(&[
                    c.size[0].to_bits(),
                    c.size[1].to_bits(),
                    c.grow.to_bits(),
                    c.shrink.to_bits(),
                    basis,
                    tag | u64::from(c.absolute),
                ]);
            }
            if let Some(plan) = cache.entries.get(cache.scratch.as_slice()) {
                return Ok(plan.clone());
            }

            cache.tree.clear();
            cache.tree.disable_rounding();
            cache.nodes.clear();
            for c in children.iter() {
                let style = Style {
                    position: if c.absolute {
                        Position::Absolute
                    } else {
                        Position::Relative
                    },
                    size: Size {
                        width: length(coordinate(c.size[0])?),
                        height: length(coordinate(c.size[1])?),
                    },
                    flex_grow: coordinate(c.grow)?,
                    flex_shrink: coordinate(c.shrink)?,
                    flex_basis: match c.basis {
                        Some(Basis::Length(v)) => length(coordinate(v)?),
                        Some(Basis::Percent(v)) => percent(coordinate(v)?),
                        None => Dimension::AUTO,
                    },
                    ..Style::default()
                };
                cache
                    .nodes
                    .push(cache.tree.new_leaf(style).map_err(|e| e.to_string())?);
            }

            let width_limit = coordinate(self.width)?;
            let pad = length(coordinate(self.padding)?);
            let gap = length(coordinate(self.gap)?);
            let root_style = Style {
                display: Display::Flex,
                size: Size {
                    width: if self.fit { Dimension::AUTO } else { length(width_limit) },
                    height: self
                        .height
                        .map(|h| coordinate(h).map(length))
                        .transpose()?
                        .unwrap_or(Dimension::AUTO),
                },
                max_size: Size {
                    width: if self.fit { length(width_limit) } else { auto() },
                    height: auto(),
                },
                flex_direction: match self.direction {
                    Direction::Row => FlexDirection::Row,
                    Direction::Column => FlexDirection::Column,
                },
                flex_wrap: if self.wrap { FlexWrap::Wrap } else { FlexWrap::NoWrap },
                gap: Size { width: gap, height: gap },
                padding: Rect { left: pad, right: pad, top: pad, bottom: pad },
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
            let root = cache
                .tree
                .new_with_children(root_style, &cache.nodes)
                .map_err(|e| e.to_string())?;
            cache
                .tree
                .compute_layout(root, available)
                .map_err(|e| e.to_string())?;
            let root_layout = cache.tree.layout(root).map_err(|e| e.to_string())?;
            let root_size = [
                f64::from(root_layout.size.width),
                f64::from(root_layout.size.height),
            ];
            let items: Arc<[Item]> = cache
                .nodes
                .iter()
                .zip(children.iter())
                .map(|(&node, child)| {
                    let l = cache.tree.layout(node).map_err(|e| e.to_string())?;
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
                .collect::<Result<_, String>>()?;
            let plan = Arc::new(Plan {
                size: root_size,
                items,
            });
            if children.len() <= MAX_CACHED_ITEMS {
                if cache.entries.len() >= MAX_CACHED_LAYOUTS
                    || cache.cached_items + children.len() > MAX_CACHED_ITEMS
                {
                    cache.entries.clear();
                    cache.cached_items = 0;
                }
                cache.cached_items += children.len();
                cache
                    .entries
                    .insert(cache.scratch.as_slice().into(), plan.clone());
            }
            Ok(plan)
        })
    }
}
