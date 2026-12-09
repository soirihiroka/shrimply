//! Measurement and placement for host-authored animation plans.

use crate::cycle::Cycle;
use crate::{math, temporal};
use fraction::Fraction;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use temporal::Justify;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError<L> {
    MissingParent,
    CyclicParent,
    Invalid(String),
    InvalidAt { location: L, message: String },
}
impl<L> std::fmt::Display for LayoutError<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self{
        Self::MissingParent=>f.write_str("root Animation match_parent requires an external time viewport; provide the clip duration or an explicit Animation duration"),
        Self::CyclicParent=>f.write_str("Animation match_parent cannot size itself from an unconstrained auto parent; give the enclosing Animation an explicit duration or match_parent size"),
        Self::Invalid(message) | Self::InvalidAt{message,..}=>f.write_str(message),
    }
    }
}
impl<L: std::fmt::Debug> std::error::Error for LayoutError<L> {}
impl<L> From<String> for LayoutError<L> {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}
impl<L> From<&str> for LayoutError<L> {
    fn from(message: &str) -> Self {
        Self::Invalid(message.into())
    }
}
impl<L> From<LayoutError<L>> for String {
    fn from(error: LayoutError<L>) -> Self {
        error.to_string()
    }
}

/// Concrete temporal size of an immutable animation value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Extent {
    Finite(Fraction),
    Infinite,
}
impl std::fmt::Display for Extent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Finite(duration) => write!(f, "{duration}s"),
            Self::Infinite => f.write_str("forever"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeDimension {
    #[default]
    Auto,
    Fixed(Fraction),
    MatchParent,
    Infinite,
}
impl std::fmt::Display for TimeDimension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto => f.write_str("auto"),
            Self::Fixed(duration) => write!(f, "{duration}s"),
            Self::MatchParent => f.write_str("match_parent"),
            Self::Infinite => f.write_str("forever"),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Flow {
    #[default]
    Parallel,
    Sequence,
}
#[derive(Clone, Copy)]
pub struct Style {
    pub duration: TimeDimension,
    pub flow: Flow,
    pub justify: Justify,
    pub gap: Fraction,
    pub padding_start: Fraction,
    pub padding_end: Fraction,
    pub margin_start: Fraction,
    pub margin_end: Fraction,
    pub offset: Fraction,
    pub absolute: bool,
    pub clips: bool,
}

/// Host payloads are kept by reference. The scheduler owns their timing and traversal.
pub trait PlanNode: Clone + std::fmt::Debug {
    type Element: Clone + PartialEq + std::fmt::Debug;
    type Location;
    type Origin: Clone + std::fmt::Debug;

    fn style(&self) -> Style;
    fn origin(&self) -> Option<Self::Origin>;
    fn kind(&self) -> Kind<'_, Self>;
    fn element_id(element: &Self::Element) -> &str;
}

pub enum Kind<'a, N: PlanNode> {
    Hold(Option<Fraction>),
    Element(&'a Arc<N::Element>),
    Container(&'a imbl::Vector<Arc<N>>),
    Effect {
        duration: Fraction,
        children: &'a imbl::Vector<Arc<N>>,
    },
    Scope {
        elements: &'a imbl::Vector<Arc<N::Element>>,
        children: &'a imbl::Vector<Arc<N>>,
    },
    Cell {
        duration: Fraction,
    },
    Repeat {
        animation: &'a Arc<N>,
        count: Option<usize>,
    },
    Page,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receipt<O> {
    pub origin: Option<O>,
    pub intrinsic: Extent,
    pub requested: TimeDimension,
    pub resolved: Extent,
    pub start: Fraction,
    pub parent: Option<Fraction>,
    pub clip: Option<(Fraction, Fraction)>,
    pub clock: Option<Arc<crate::cycle::Cycle>>,
}

impl<O> Receipt<O> {
    pub fn natural_extent(&self) -> Extent {
        match self.requested {
            TimeDimension::Fixed(value) => Extent::Finite(value),
            TimeDimension::Infinite => Extent::Infinite,
            TimeDimension::Auto | TimeDimension::MatchParent => self.intrinsic,
        }
    }
    /// Actual visible temporal bounds; editor source maps share the runtime's window math.
    pub fn active_interval(
        &self,
        horizon: Fraction,
    ) -> Result<Option<(Fraction, Fraction)>, String> {
        let duration = match self.resolved {
            Extent::Finite(duration) => duration,
            Extent::Infinite => crate::math::arithmetic("-", horizon.max(self.start), self.start)?,
        };
        Ok(temporal::Window {
            cycle: None,
            clip: self.clip,
        }
        .interval(self.start, duration)?
        .map(|interval| (interval.start, interval.end)))
    }
}

pub const MAX_PLAN_DEPTH: usize = 128;
pub const MAX_PLAN_NODES: usize = 100_000;

/// A single resolved occurrence; repeated references retain the original COW plan.
#[derive(Clone, Debug)]
pub struct Placement<N: PlanNode> {
    pub animation: Arc<N>,
    /// Deduplicated visual references, structurally shared through single-child wrappers.
    pub targets: Arc<[Arc<N::Element>]>,
    pub start: Fraction,
    pub duration: Option<Fraction>,
    pub clip: Option<(Fraction, Fraction)>,
    /// One compiled period for a bounded or infinite repeat.
    pub cycle: Option<Cycle>,
    /// Inherited periodic context shared by compiled actions and source event indices.
    pub clock: Option<Arc<Cycle>>,
    /// Preorder subtree end, allowing one linear lowering traversal.
    pub end: usize,
}
#[derive(Clone, Debug)]
pub struct Layout<N: PlanNode> {
    pub placements: Vec<Placement<N>>,
    pub receipts: Arc<[Receipt<N::Origin>]>,
    /// None is an explicitly infinite root, never an unknown finite duration.
    pub duration: Option<Fraction>,
    /// End of the bounded prepared prefix, shared by inspection and lowering.
    pub finite_prefix: Fraction,
}
#[derive(Clone, Copy)]
struct Size {
    main: Option<Fraction>,
    horizon: Option<Fraction>,
}
impl Size {
    fn finite(value: Fraction) -> Self {
        Self {
            main: Some(value),
            horizon: Some(value),
        }
    }
}
struct Measured<N: PlanNode> {
    animation: Arc<N>,
    style: Style,
    is_page: bool,
    children: Vec<Measured<N>>,
    intrinsic: Size,
    size: Size,
    extent: Option<Fraction>,
    targets: Arc<[Arc<N::Element>]>,
}
fn add(a: Option<Fraction>, b: Option<Fraction>) -> Result<Option<Fraction>, String> {
    a.zip(b).map(|(a, b)| math::timeline_end(a, b)).transpose()
}
fn maximum(a: Option<Fraction>, b: Option<Fraction>) -> Option<Fraction> {
    a.zip(b).map(|(a, b)| a.max(b))
}
pub fn measure_extent<N: PlanNode>(animation: &N) -> Result<Extent, LayoutError<N::Location>> {
    let mut budget = MAX_PLAN_NODES;
    Ok(measure(Arc::new(animation.clone()), 0, &mut budget)?
        .extent
        .map_or(Extent::Infinite, Extent::Finite))
}
pub fn layout<N: PlanNode>(
    animation: &N,
    available: Option<Fraction>,
    max_nodes: usize,
) -> Result<Layout<N>, LayoutError<N::Location>> {
    if let Some(available) = available {
        temporal::viewport(available)?;
    }
    let mut budget = max_nodes.min(MAX_PLAN_NODES);
    let measured = measure(Arc::new(animation.clone()), 0, &mut budget)?;
    let duration = available.or(measured.extent);
    let clip = if extendable_source(&measured) {
        None
    } else {
        duration.map(|end| (Fraction::from(0), end))
    };
    let mut output = Output {
        placements: Vec::new(),
        receipts: Vec::new(),
        budget: max_nodes.min(MAX_PLAN_NODES),
        clock: None,
    };
    place(
        &measured,
        0.into(),
        available,
        true,
        available.is_some(),
        clip,
        &mut output,
    )?;
    let finite_prefix = if let Some(duration) = duration {
        duration
    } else {
        output
            .placements
            .iter()
            .try_fold(Fraction::from(0), |end, node| {
                if node.clip.is_some_and(|(a, b)| b <= a || node.start >= b) {
                    return Ok(end);
                }
                let time = node.duration.map_or(Ok(node.start), |duration| {
                    temporal::end(node.start, duration)
                })?;
                let time = node
                    .cycle
                    .map_or(time, |clock| time.max(clock.until().unwrap_or(clock.end())));
                let time = node.clip.map_or(time, |(_, clip_end)| time.min(clip_end));
                Ok::<_, String>(end.max(time))
            })?
    };
    Ok(Layout {
        placements: output.placements,
        receipts: output.receipts.into(),
        duration,
        finite_prefix,
    })
}

fn measure<N: PlanNode>(
    animation: Arc<N>,
    depth: usize,
    budget: &mut usize,
) -> Result<Measured<N>, LayoutError<N::Location>> {
    if depth > MAX_PLAN_DEPTH {
        return Err("Animation nesting exceeds the temporal layout depth budget".into());
    }
    *budget = budget
        .checked_sub(1)
        .ok_or("Animation exceeds its temporal layout node budget")?;
    let style = animation.style();
    for (name, value) in [
        ("gap", style.gap),
        ("padding_start", style.padding_start),
        ("padding_end", style.padding_end),
        ("margin_start", style.margin_start),
        ("margin_end", style.margin_end),
    ] {
        temporal::nonnegative(name, value)?;
    }
    if !math::finite(&style.offset) {
        return Err("Animation offset must be finite".into());
    }
    let zero = Fraction::from(0);
    let mut children = Vec::new();
    let raw = match animation.kind() {
        Kind::Hold(value) => {
            if let Some(value) = value {
                temporal::nonnegative("wait", value)?;
            }
            Size {
                main: value,
                horizon: value,
            }
        }
        Kind::Element(_) | Kind::Page => Size::finite(zero),
        Kind::Cell { duration, .. } => Size::finite(temporal::nonnegative("duration", duration)?),
        Kind::Container(items)
        | Kind::Effect {
            children: items, ..
        }
        | Kind::Scope {
            children: items, ..
        } => {
            let mut cursor = Some(zero);
            let mut horizon = Some(zero);
            let mut has_item = false;
            for child in items {
                let child = measure(child.clone(), depth + 1, budget)?;
                let margin = math::timeline_end(child.style.margin_start, child.style.margin_end)?;
                let occupancy = add(child.size.main, Some(margin))?;
                let absolute = child.style.absolute;
                if !absolute && !child.is_page && style.flow == Flow::Sequence && has_item {
                    cursor = add(cursor, Some(style.gap))?;
                }
                let origin = if !absolute && style.flow == Flow::Sequence {
                    cursor
                } else {
                    Some(zero)
                };
                let shifted = add(origin, Some(child.style.margin_start))?;
                // Relative offset affects the completion horizon, not normal flow occupancy.
                let shifted = shifted
                    .map(|v| math::arithmetic("+", v, child.style.offset))
                    .transpose()?
                    .map(|v| v.max(zero));
                horizon = maximum(horizon, add(shifted, child.size.horizon)?);
                if !absolute {
                    if style.flow == Flow::Sequence {
                        cursor = add(cursor, occupancy)?;
                    } else {
                        cursor = maximum(cursor, occupancy);
                    }
                    has_item |= !child.is_page;
                }
                children.push(child);
            }
            if let Kind::Effect { duration, .. } = animation.kind() {
                let own = Some(temporal::nonnegative("duration", duration)?);
                cursor = maximum(cursor, own);
                horizon = maximum(horizon, own);
            }
            let padding = Some(math::timeline_end(style.padding_start, style.padding_end)?);
            Size {
                main: add(cursor, padding)?,
                horizon: add(maximum(horizon, cursor), padding)?,
            }
        }
        Kind::Repeat {
            animation: child,
            count,
        } => {
            let child = measure(child.clone(), depth + 1, budget)?;
            let margins = math::timeline_end(child.style.margin_start, child.style.margin_end)?;
            let occupied = add(child.size.main, Some(margins))?;
            let repeat_span = add(occupied, Some(style.gap))?;
            let padding = Some(math::timeline_end(style.padding_start, style.padding_end)?);
            let size = match count {
                Some(0) => Size {
                    main: padding,
                    horizon: padding,
                },
                Some(count) => {
                    if count > 1 && occupied.is_none() {
                        return Err("finite repeat requires a finite cycle; an infinite child never reaches the next repetition".into());
                    }
                    let n = Fraction::from(count as u64);
                    let between =
                        math::arithmetic("*", style.gap, Fraction::from((count - 1) as u64))?;
                    let extent = add(
                        add(
                            occupied.map(|v| math::arithmetic("*", v, n)).transpose()?,
                            Some(between),
                        )?,
                        padding,
                    )?;
                    Size {
                        main: extent,
                        horizon: extent,
                    }
                }
                None => {
                    if repeat_span.is_none_or(|v| v <= zero)
                        || child.size.main != child.size.horizon
                        || child.style.absolute
                    {
                        return Err("repeat(forever) requires a positive finite relative cycle; put absolute on an enclosing Animation".into());
                    }
                    Size {
                        main: None,
                        horizon: None,
                    }
                }
            };
            children.push(child);
            size
        }
    };
    let mut size = match style.duration {
        TimeDimension::Fixed(v) => Size::finite(temporal::nonnegative("duration", v)?),
        TimeDimension::Infinite => Size {
            main: None,
            horizon: None,
        },
        _ => raw,
    };
    for value in [size.main, size.horizon].into_iter().flatten() {
        math::timeline_end(zero, value)?;
    }
    let extent = size.main;
    if style.clips {
        size.horizon = extent;
    }
    if style.absolute {
        size.main = Some(zero);
    }
    let targets: Arc<[Arc<N::Element>]> = match animation.kind() {
        Kind::Element(element) => Arc::from([element.clone()]),
        Kind::Scope { elements, .. } => {
            *budget = budget
                .checked_sub(elements.len())
                .ok_or("Animation scope targets exceed the temporal layout work budget")?;
            let mut unique = std::collections::BTreeMap::new();
            for element in elements {
                if let Some(old) = unique.insert(N::element_id(element).to_owned(), element.clone())
                    && !Arc::ptr_eq(&old, element)
                    && old != *element
                {
                    return Err(format!(
                        "Animation target identity '{}' refers to different elements",
                        N::element_id(element)
                    )
                    .into());
                }
            }
            unique.into_values().collect::<Vec<_>>().into()
        }
        _ if children.len() == 1 => children[0].targets.clone(),
        _ => {
            let mut unique = std::collections::BTreeMap::new();
            for child in &children {
                for element in child.targets.iter() {
                    unique.insert(N::element_id(element).to_owned(), element.clone());
                }
            }
            unique.into_values().collect::<Vec<_>>().into()
        }
    };
    Ok(Measured {
        is_page: matches!(animation.kind(), Kind::Page),
        animation,
        style,
        children,
        intrinsic: raw,
        size,
        extent,
        targets,
    })
}
struct Output<N: PlanNode> {
    placements: Vec<Placement<N>>,
    receipts: Vec<Receipt<N::Origin>>,
    budget: usize,
    clock: Option<Arc<Cycle>>,
}
struct Resolution {
    extent: Option<Fraction>,
    constrains_children: bool,
}
fn extendable_source<N: PlanNode>(node: &Measured<N>) -> bool {
    node.extent.is_none() || node.style.duration == TimeDimension::MatchParent
}

fn resolve_extent<N: PlanNode>(
    node: &Measured<N>,
    parent: Option<Fraction>,
    root: bool,
    constrained: bool,
) -> Result<Resolution, LayoutError<N::Location>> {
    let style = &node.style;
    let (extent, constrains_children) = match style.duration {
        TimeDimension::Fixed(value) => (Some(value), true),
        TimeDimension::Infinite => (None, false),
        TimeDimension::MatchParent => {
            if root && parent.is_none() {
                return Err(LayoutError::MissingParent);
            }
            let parent = parent
                .filter(|_| constrained)
                .ok_or(LayoutError::CyclicParent)?;
            (
                Some(
                    math::arithmetic(
                        "-",
                        parent,
                        math::timeline_end(style.margin_start, style.margin_end)?,
                    )?
                    .max(0.into()),
                ),
                true,
            )
        }
        TimeDimension::Auto
            if root
                && parent.is_some()
                && matches!(
                    node.animation.kind(),
                    Kind::Container(_) | Kind::Scope { .. }
                ) =>
        {
            (parent, true)
        }
        TimeDimension::Auto => (node.extent, false),
    };
    Ok(Resolution {
        extent,
        constrains_children,
    })
}

fn place<N: PlanNode>(
    node: &Measured<N>,
    origin: Fraction,
    parent: Option<Fraction>,
    root: bool,
    constrained: bool,
    inherited_clip: Option<(Fraction, Fraction)>,
    output: &mut Output<N>,
) -> Result<(), LayoutError<N::Location>> {
    output.budget = output
        .budget
        .checked_sub(1)
        .ok_or("Animation exceeds its resolved temporal layout node budget")?;
    let style = &node.style;
    let zero = Fraction::from(0);
    let resolution = resolve_extent(node, parent, root, constrained)?;
    let duration = resolution.extent;
    let children_constrained = resolution.constrains_children;
    let start = math::arithmetic("+", origin, style.offset)?;
    if start < zero {
        return Err("Animation offset places work before the beginning of the timeline".into());
    }
    // External presentation crops do not truncate an extendable source's native state.
    // Explicit descendant boxes keep their own clipping windows.
    let extendable_root = root && extendable_source(node);
    let own_clip = if style.clips && !extendable_root {
        duration
            .map(|v| temporal::end(start, v).map(|end| (start, end)))
            .transpose()?
    } else {
        None
    };
    let clip = match (inherited_clip, own_clip) {
        (Some((a, b)), Some((c, d))) => Some((a.max(c), b.min(d).max(a.max(c)))),
        (a, b) => a.or(b),
    };
    let previous_clock = output.clock.clone();
    let index = output.placements.len();
    output.placements.push(Placement {
        animation: node.animation.clone(),
        targets: node.targets.clone(),
        start,
        duration,
        clip,
        cycle: None,
        clock: output.clock.clone(),
        end: 0,
    });
    output.receipts.push(Receipt {
        origin: node.animation.origin(),
        intrinsic: node.intrinsic.main.map_or(Extent::Infinite, Extent::Finite),
        requested: style.duration,
        resolved: duration.map_or(Extent::Infinite, Extent::Finite),
        start,
        parent,
        clip,
        clock: output.clock.clone(),
    });
    if node.children.is_empty()
        || matches!(node.animation.kind(), Kind::Repeat { count: Some(0), .. })
    {
        output.placements[index].end = index + 1;
        output.clock = previous_clock;
        return Ok(());
    }
    let padding = temporal::end(style.padding_start, style.padding_end)?;
    let content = duration
        .map(|v| math::arithmetic("-", v, padding).map(|v| v.max(zero)))
        .transpose()?;
    let repeat = if let Kind::Repeat {
        count: Some(count), ..
    } = node.animation.kind()
    {
        count
    } else {
        1
    };
    let repeating = matches!(node.animation.kind(), Kind::Repeat { .. });
    let mut occupied = zero;
    let mut infinite_occupancy = false;
    let flow_children = node.children.iter().filter(|child| !child.style.absolute);
    let mut flow_count = 0;
    for child in flow_children {
        let child_size = resolve_extent(child, content, false, children_constrained)?.extent;
        if let Some(v) = child_size {
            let v = temporal::end(
                v,
                temporal::end(child.style.margin_start, child.style.margin_end)?,
            )?;
            occupied = if style.flow == Flow::Sequence {
                if !child.is_page && flow_count > 0 {
                    occupied = temporal::end(occupied, style.gap)?;
                }
                temporal::end(occupied, v)?
            } else {
                occupied.max(v)
            };
        } else {
            infinite_occupancy = true;
        }
        flow_count += usize::from(!child.is_page);
    }
    let single_occupied = occupied;
    if repeating && repeat > 1 {
        occupied = temporal::end(
            math::arithmetic("*", occupied, Fraction::from(repeat as u64))?,
            math::arithmetic("*", style.gap, Fraction::from((repeat - 1) as u64))?,
        )?;
    }
    let (lead, extra) = if let Some(content) = content.filter(|_| !infinite_occupancy) {
        temporal::alignment(
            style.justify,
            content,
            occupied,
            if repeating { repeat } else { flow_count },
        )?
    } else {
        (zero, zero)
    };
    let mut cursor = temporal::end(start, temporal::end(style.padding_start, lead)?)?;
    let cycle = if repeating {
        let spacing = temporal::end(style.gap, extra)?;
        let period = temporal::end(single_occupied, spacing)?;
        if period <= zero {
            return Err("repeat requires a positive finite cycle; add wait(...) or use the original instantaneous animation once".into());
        }
        if previous_clock.is_some() {
            return Err("nested repeat clocks require flattening; combine repeat counts or move the inner repeat outside the repeated animation".into());
        }
        let clock = Cycle::new(cursor, temporal::end(cursor, period)?)?;
        let until = if let Kind::Repeat {
            count: Some(count), ..
        } = node.animation.kind()
        {
            Some(temporal::end(
                cursor,
                math::arithmetic(
                    "-",
                    math::arithmetic("*", period, Fraction::from(count as u64))?,
                    spacing,
                )?,
            )?)
        } else {
            None
        };
        let until = match (until, clip) {
            (Some(until), Some((_, end))) => Some(until.min(end)),
            (until, None) => until,
            (None, Some((_, end))) => Some(end),
        };
        if clip.is_some_and(|(begin, end)| begin > clock.start() && end > begin) {
            return Err("repeat begins before its parent time window; move the repeat inside the window or remove its negative offset".into());
        }
        let active = until.is_none_or(|end| end >= clock.start());
        let bounded = until
            .filter(|_| active)
            .map(|end| clock.limited(end))
            .transpose()?
            .unwrap_or(clock);
        output.clock = active.then(|| Arc::new(bounded));
        output.placements[index].cycle = Some(bounded);
        output.placements[index].clock = output.clock.clone();
        output.receipts[index].clock = output.clock.clone();
        Some(clock)
    } else {
        None
    };
    {
        let mut flow_index = 0;
        let sequential = style.flow == Flow::Sequence || repeating;
        let mut past_infinite = false;
        for (child_index, child) in node.children.iter().enumerate() {
            let absolute = child.style.absolute;
            if !absolute && past_infinite {
                continue;
            }
            let flow_item = !absolute && !child.is_page;
            // A page reserves time in the presenter while leaving the surrounding gaps alone.
            if flow_item && sequential && flow_index > 0 {
                cursor = temporal::end(cursor, temporal::end(style.gap, extra)?)?;
            }
            let at = if absolute {
                temporal::end(
                    start,
                    temporal::end(style.padding_start, child.style.margin_start)?,
                )?
            } else if !sequential {
                let occupied = resolve_extent(child, content, false, children_constrained)?
                    .extent
                    .map(|v| {
                        temporal::end(
                            v,
                            temporal::end(child.style.margin_start, child.style.margin_end)?,
                        )
                    })
                    .transpose()?;
                let shift = match (style.justify, content, occupied) {
                    (Justify::End | Justify::Center, Some(content), Some(occupied)) => {
                        temporal::alignment(style.justify, content, occupied, 1)?.0
                    }
                    _ => math::arithmetic(
                        "+",
                        lead,
                        math::arithmetic("*", extra, Fraction::from(flow_index as u64))?,
                    )?,
                };
                temporal::end(
                    start,
                    temporal::end(
                        style.padding_start,
                        temporal::end(shift, child.style.margin_start)?,
                    )?,
                )?
            } else {
                temporal::end(cursor, child.style.margin_start)?
            };
            place(
                child,
                at,
                content,
                false,
                children_constrained,
                if let Some(clock) = cycle.filter(|_| style.clips) {
                    let (a, b) = clip.unwrap_or((clock.start(), clock.end()));
                    Some((
                        a.max(clock.start()),
                        b.min(clock.end()).max(a.max(clock.start())),
                    ))
                } else {
                    clip
                },
                output,
            )?;
            if !absolute && sequential {
                let Some(length) =
                    resolve_extent(child, content, false, children_constrained)?.extent
                else {
                    if node.children.iter().skip(child_index + 1).any(|next| {
                        !next.style.absolute && (!next.is_page || next.size.main != Some(zero))
                    }) {
                        return Err("an infinite animation must be the last blocking item; use absolute positioning to place it outside temporal flow".into());
                    }
                    past_infinite = true;
                    continue;
                };
                cursor = temporal::end(
                    cursor,
                    temporal::end(
                        length,
                        temporal::end(child.style.margin_start, child.style.margin_end)?,
                    )?,
                )?;
            }
            if flow_item {
                flow_index += 1;
            }
        }
    }
    output.placements[index].end = output.placements.len();
    output.clock = previous_clock;
    Ok(())
}
