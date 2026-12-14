//! Bounded flex reflow cache and layout in logical coordinates.

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    sync::Arc,
};
use taffy::{NodeId, Rect, prelude::*};

const MAX_CACHED_LAYOUTS: usize = 1024;
const MAX_CACHED_ITEMS: usize = 65_536;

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
        f64::from(self as u8) * 0.5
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

struct CacheEntry {
    stamp: u64,
    key: Arc<[u64]>,
    plan: Arc<Plan>,
}

struct FlowCache {
    entries: HashMap<Arc<[u64]>, CacheEntry>,
    lru: VecDeque<(u64, Arc<[u64]>)>,
    clock: u64,
    cached_items: usize,
    scratch: Vec<u64>,
    tree: TaffyTree<()>,
    nodes: Vec<NodeId>,
}

thread_local! {
    static CACHE: RefCell<FlowCache> = RefCell::new({
        let mut tree = TaffyTree::new();
        tree.disable_rounding();
        FlowCache {
            entries: HashMap::new(),
            lru: VecDeque::new(),
            clock: 0,
            cached_items: 0,
            scratch: Vec::new(),
            tree,
            nodes: Vec::new(),
        }
    });
}

fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 { 0 } else { value.to_bits() }
}

fn coord(value: f64) -> Result<f32, String> {
    let v = value as f32;
    if !v.is_finite() || value != 0. && v == 0. {
        Err("layout dimension exceeds Taffy numeric range".into())
    } else {
        Ok(v)
    }
}

fn taffy_err<T>(res: Result<T, impl ToString>) -> Result<T, String> {
    res.map_err(|e| e.to_string())
}

impl Flow {
    /// Lay out already measured children. When remeasuring the cross axis,
    /// pass the previous plan to preserve each child's original main-axis size.
    pub fn resolve(
        self,
        children: &mut [Child],
        previous: Option<&Plan>,
    ) -> Result<Arc<Plan>, String> {
        if children.is_empty() {
            if let Some(prev) = previous
                && !prev.items.is_empty()
            {
                return Err("layout reflow requires the same set of children".into());
            }
            let lim = coord(self.width)?;
            let pad = coord(self.padding)?;
            let _ = coord(self.gap)?;
            let pad2 = pad + pad;
            let w = if self.fit {
                pad2.min(lim)
            } else {
                lim.max(pad2)
            };
            let h = match self.height {
                Some(h) => coord(h)?.max(pad2),
                None => pad2,
            };
            return Ok(Arc::new(Plan {
                items: Arc::from([]),
                size: [f64::from(w), f64::from(h)],
            }));
        }
        let main = usize::from(self.direction == Direction::Column);
        if let Some(prev) = previous {
            if prev.items.len() != children.len() {
                return Err("layout reflow requires the same set of children".into());
            }
            for (c, item) in children.iter_mut().zip(prev.items.iter()) {
                if !c.absolute {
                    c.size[main] = item.input_size[main];
                }
            }
        }
        CACHE.with_borrow_mut(|cache| self.resolve_cached(cache, children))
    }

    fn resolve_cached(
        self,
        cache: &mut FlowCache,
        children: &[Child],
    ) -> Result<Arc<Plan>, String> {
        let flags = u64::from(self.fit)
            | (u64::from(self.wrap) << 1)
            | (u64::from(self.height.is_some()) << 2)
            | ((self.direction as u64) << 3)
            | ((self.align as u64) << 4)
            | (u64::from(self.justify as u8) << 6);
        cache.scratch.clear();
        cache.scratch.reserve(5 + children.len() * 6);
        cache.scratch.extend_from_slice(&[
            canonical_bits(self.width),
            self.height.map_or(0, canonical_bits),
            canonical_bits(self.gap),
            canonical_bits(self.padding),
            flags,
        ]);
        for c in children {
            let (basis, tag) = match c.basis {
                None => (0, 0),
                Some(Basis::Length(v)) => (canonical_bits(v), 2),
                Some(Basis::Percent(v)) => (canonical_bits(v), 4),
            };
            cache.scratch.extend_from_slice(&[
                canonical_bits(c.size[0]),
                canonical_bits(c.size[1]),
                canonical_bits(c.grow),
                canonical_bits(c.shrink),
                basis,
                tag | u64::from(c.absolute),
            ]);
        }
        if let Some(entry) = cache.entries.get_mut(cache.scratch.as_slice()) {
            cache.clock = cache.clock.wrapping_add(1);
            entry.stamp = cache.clock;
            let key = entry.key.clone();
            let plan = entry.plan.clone();
            cache.lru.push_back((cache.clock, key));
            if cache.lru.len() > MAX_CACHED_LAYOUTS * 2 {
                let entries = &cache.entries;
                cache
                    .lru
                    .retain(|(s, k)| entries.get(k).is_some_and(|e| e.stamp == *s));
            }
            return Ok(plan);
        }

        cache.tree.clear();
        cache.nodes.clear();
        cache.nodes.reserve(children.len());
        for c in children {
            let style = Style {
                position: [Position::Relative, Position::Absolute][usize::from(c.absolute)],
                size: Size {
                    width: length(coord(c.size[0])?),
                    height: length(coord(c.size[1])?),
                },
                flex_grow: coord(c.grow)?,
                flex_shrink: coord(c.shrink)?,
                flex_basis: match c.basis {
                    Some(Basis::Length(v)) => length(coord(v)?),
                    Some(Basis::Percent(v)) => percent(coord(v)?),
                    None => Dimension::AUTO,
                },
                ..Style::default()
            };
            cache.nodes.push(taffy_err(cache.tree.new_leaf(style))?);
        }

        let lim = coord(self.width)?;
        let (w, max_w, avail_w) = if self.fit {
            (Dimension::AUTO, length(lim), AvailableSpace::Definite(lim))
        } else {
            (length(lim), auto(), AvailableSpace::MaxContent)
        };
        let p = length(coord(self.padding)?);
        let g = length(coord(self.gap)?);
        let root_style = Style {
            display: Display::Flex,
            size: Size {
                width: w,
                height: self
                    .height
                    .map(|h| coord(h).map(length))
                    .transpose()?
                    .unwrap_or(auto()),
            },
            max_size: Size {
                width: max_w,
                height: auto(),
            },
            flex_direction: [FlexDirection::Row, FlexDirection::Column][self.direction as usize],
            flex_wrap: [FlexWrap::NoWrap, FlexWrap::Wrap][usize::from(self.wrap)],
            gap: Size {
                width: g,
                height: g,
            },
            padding: Rect {
                left: p,
                right: p,
                top: p,
                bottom: p,
            },
            justify_content: [
                JustifyContent::START,
                JustifyContent::CENTER,
                JustifyContent::END,
                JustifyContent::SPACE_BETWEEN,
                JustifyContent::SPACE_AROUND,
                JustifyContent::SPACE_EVENLY,
            ][self.justify as usize],
            align_items: [AlignItems::START, AlignItems::CENTER, AlignItems::END]
                [self.align as usize],
            align_content: AlignContent::START,
            ..Style::default()
        };
        let root = taffy_err(cache.tree.new_with_children(root_style, &cache.nodes))?;
        taffy_err(cache.tree.compute_layout(
            root,
            Size {
                width: avail_w,
                height: AvailableSpace::MaxContent,
            },
        ))?;
        let rl = taffy_err(cache.tree.layout(root))?;
        let root_size = [f64::from(rl.size.width), f64::from(rl.size.height)];
        let items: Arc<[Item]> = cache
            .nodes
            .iter()
            .zip(children)
            .map(|(&node, child)| {
                let l = taffy_err(cache.tree.layout(node))?;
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
            while cache.entries.len() >= MAX_CACHED_LAYOUTS
                || cache.cached_items + children.len() > MAX_CACHED_ITEMS
            {
                let Some((stamp, oldest)) = cache.lru.pop_front() else {
                    cache.entries.clear();
                    cache.cached_items = 0;
                    break;
                };
                if cache
                    .entries
                    .get(&oldest)
                    .is_some_and(|e| e.stamp == stamp)
                    && let Some(evicted) = cache.entries.remove(&oldest)
                {
                    cache.cached_items =
                        cache.cached_items.saturating_sub(evicted.plan.items.len());
                }
            }
            cache.clock = cache.clock.wrapping_add(1);
            let key: Arc<[u64]> = Arc::from(cache.scratch.as_slice());
            cache.cached_items += children.len();
            cache.lru.push_back((cache.clock, key.clone()));
            cache.entries.insert(
                key.clone(),
                CacheEntry {
                    stamp: cache.clock,
                    key,
                    plan: plan.clone(),
                },
            );
        }
        Ok(plan)
    }
}
