//! Measurement and placement for host-authored animation plans.

use crate::cycle::Cycle;
use crate::{math, temporal};
use fraction::Fraction;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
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
        match self {
            Self::MissingParent => f.write_str("root Animation match_parent requires an external time viewport; provide the clip duration or an explicit Animation duration"),
            Self::CyclicParent => f.write_str("Animation match_parent cannot size itself from an unconstrained auto parent; give the enclosing Animation an explicit duration or match_parent size"),
            Self::Invalid(message) | Self::InvalidAt { message, .. } => f.write_str(message),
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
impl Extent {
    fn from_option(value: Option<Fraction>) -> Self {
        value.map_or(Self::Infinite, Self::Finite)
    }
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

impl Style {
    fn margins_bounded(self) -> Result<Fraction, String> {
        math::timeline_end(self.margin_start, self.margin_end)
    }

    fn padding_bounded(self) -> Result<Fraction, String> {
        math::timeline_end(self.padding_start, self.padding_end)
    }

    fn margins_end(self) -> Result<Fraction, String> {
        temporal::end(self.margin_start, self.margin_end)
    }

    fn padding_end(self) -> Result<Fraction, String> {
        temporal::end(self.padding_start, self.padding_end)
    }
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
    WaitUntil(Fraction),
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
            Extent::Infinite => math::sub(horizon.max(self.start), self.start)?,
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
    fn both(value: Option<Fraction>) -> Self {
        Self {
            main: value,
            horizon: value,
        }
    }

    fn finite(value: Fraction) -> Self {
        Self::both(Some(value))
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

fn opt_add(a: Option<Fraction>, b: Option<Fraction>) -> Result<Option<Fraction>, String> {
    a.zip(b).map(|(a, b)| math::timeline_end(a, b)).transpose()
}
fn opt_max(a: Option<Fraction>, b: Option<Fraction>) -> Option<Fraction> {
    a.zip(b).map(|(a, b)| a.max(b))
}
fn intersect_clip(
    a: Option<(Fraction, Fraction)>,
    b: Option<(Fraction, Fraction)>,
) -> Option<(Fraction, Fraction)> {
    match (a, b) {
        (Some((a0, a1)), Some((b0, b1))) => {
            let start = a0.max(b0);
            Some((start, a1.min(b1).max(start)))
        }
        (a, b) => a.or(b),
    }
}

fn repeat_span(
    occupied: Option<Fraction>,
    gap: Fraction,
    count: usize,
    bounded: bool,
) -> Result<Option<Fraction>, String> {
    let between = math::mul(gap, Fraction::from((count - 1) as u64))?;
    let scaled = occupied
        .map(|v| math::mul(v, Fraction::from(count as u64)))
        .transpose()?;
    scaled
        .map(|s| {
            if bounded {
                math::timeline_end(s, between)
            } else {
                temporal::end(s, between)
            }
        })
        .transpose()
}

pub fn measure_extent<N: PlanNode>(animation: &N) -> Result<Extent, LayoutError<N::Location>> {
    let mut budget = MAX_PLAN_NODES;
    Ok(Extent::from_option(
        measure(Arc::new(animation.clone()), 0, &mut budget, false)?.extent,
    ))
}

pub fn layout<N: PlanNode>(
    animation: &N,
    available: Option<Fraction>,
    max_nodes: usize,
) -> Result<Layout<N>, LayoutError<N::Location>> {
    if let Some(available) = available {
        temporal::viewport(available)?;
    }
    let limit = max_nodes.min(MAX_PLAN_NODES);
    let mut budget = limit;
    let measured = measure(Arc::new(animation.clone()), 0, &mut budget, true)?;
    let duration = available.or(measured.extent);
    let clip = (!extendable_source(&measured))
        .then(|| duration.map(|end| (Fraction::from(0), end)))
        .flatten();
    let count = limit - budget;
    let mut output = Output {
        placements: Vec::with_capacity(count),
        receipts: Vec::with_capacity(count),
        budget: limit,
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
    need_targets: bool,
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
        Kind::WaitUntil(at) => Size::finite(temporal::nonnegative("wait_until", at)?),
        Kind::Hold(value) => {
            if let Some(value) = value {
                temporal::nonnegative("wait", value)?;
            }
            Size::both(value)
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
            let (mut cursor, mut horizon, mut has_item) = (Some(zero), Some(zero), false);
            for child in items {
                let mut child = measure(child.clone(), depth + 1, budget, need_targets)?;
                if let Kind::WaitUntil(at) = child.animation.kind() {
                    if depth != 0 || style.flow != Flow::Sequence {
                        return Err("wait_until must be in the outer sequence".into());
                    }
                    let start = cursor.ok_or("wait_until cannot follow an indefinite animation")?;
                    let delay = math::sub(at, start)?;
                    if delay < zero {
                        return Err(
                            "wait_until time precedes the end of the preceding animation".into(),
                        );
                    }
                    child.intrinsic = Size::finite(delay);
                    child.size = child.intrinsic;
                    child.extent = Some(delay);
                }
                let occupancy = opt_add(child.size.main, Some(child.style.margins_bounded()?))?;
                let absolute = child.style.absolute;
                let seq = style.flow == Flow::Sequence;
                if !absolute && !child.is_page && seq && has_item {
                    cursor = opt_add(cursor, Some(style.gap))?;
                }
                let origin = if !absolute && seq { cursor } else { Some(zero) };
                // Relative offset affects the completion horizon, not normal flow occupancy.
                let shifted = opt_add(origin, Some(child.style.margin_start))?
                    .map(|v| math::add(v, child.style.offset))
                    .transpose()?
                    .map(|v| v.max(zero));
                horizon = opt_max(horizon, opt_add(shifted, child.size.horizon)?);
                if !absolute {
                    cursor = if seq {
                        opt_add(cursor, occupancy)?
                    } else {
                        opt_max(cursor, occupancy)
                    };
                    has_item |= !child.is_page;
                }
                children.push(child);
            }
            if let Kind::Effect { duration, .. } = animation.kind() {
                let own = Some(temporal::nonnegative("duration", duration)?);
                cursor = opt_max(cursor, own);
                horizon = opt_max(horizon, own);
            }
            let padding = Some(style.padding_bounded()?);
            Size {
                main: opt_add(cursor, padding)?,
                horizon: opt_add(opt_max(horizon, cursor), padding)?,
            }
        }
        Kind::Repeat {
            animation: child,
            count,
        } => {
            let child = measure(child.clone(), depth + 1, budget, need_targets)?;
            let occupied = opt_add(child.size.main, Some(child.style.margins_bounded()?))?;
            let repeat_gap = opt_add(occupied, Some(style.gap))?;
            let padding = Some(style.padding_bounded()?);
            let size = match count {
                Some(0) => Size::both(padding),
                Some(count) => {
                    if count > 1 && occupied.is_none() {
                        return Err("finite repeat requires a finite cycle; an infinite child never reaches the next repetition".into());
                    }
                    Size::both(opt_add(
                        repeat_span(occupied, style.gap, count, true)?,
                        padding,
                    )?)
                }
                None => {
                    if repeat_gap.is_none_or(|v| v <= zero)
                        || child.size.main != child.size.horizon
                        || child.style.absolute
                    {
                        return Err("repeat(forever) requires a positive finite relative cycle; put absolute on an enclosing Animation".into());
                    }
                    Size::both(None)
                }
            };
            children.push(child);
            size
        }
    };
    let mut size = match style.duration {
        TimeDimension::Fixed(v) => Size::finite(temporal::nonnegative("duration", v)?),
        TimeDimension::Infinite => Size::both(None),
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
    let targets: Arc<[Arc<N::Element>]> = if !need_targets {
        Arc::from([])
    } else {
        match animation.kind() {
            Kind::Element(element) => Arc::from([element.clone()]),
            Kind::Scope { elements, .. } => {
                *budget = budget
                    .checked_sub(elements.len())
                    .ok_or("Animation scope targets exceed the temporal layout work budget")?;
                collect_targets::<N>(elements.iter(), true)?
            }
            _ => {
                let mut non_empty = children.iter().filter(|child| !child.targets.is_empty());
                match (non_empty.next(), non_empty.next()) {
                    (None, _) => Arc::from([]),
                    (Some(only), None) => only.targets.clone(),
                    (Some(_), Some(_)) => collect_targets::<N>(
                        children.iter().flat_map(|child| child.targets.iter()),
                        false,
                    )?,
                }
            }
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

type TargetList<E> = Arc<[Arc<E>]>;

fn collect_targets<'a, N: PlanNode>(
    elements: impl Iterator<Item = &'a Arc<N::Element>>,
    check_conflicts: bool,
) -> Result<TargetList<N::Element>, LayoutError<N::Location>>
where
    N::Element: 'a,
{
    let mut unique = BTreeMap::new();
    for element in elements {
        let id = N::element_id(element);
        if let Some(old) = unique.insert(id, element.clone())
            && check_conflicts
            && !Arc::ptr_eq(&old, element)
            && old != *element
        {
            return Err(
                format!("Animation target identity '{id}' refers to different elements").into(),
            );
        }
    }
    Ok(unique.into_values().collect::<Vec<_>>().into())
}

struct Output<N: PlanNode> {
    placements: Vec<Placement<N>>,
    receipts: Vec<Receipt<N::Origin>>,
    budget: usize,
    clock: Option<Arc<Cycle>>,
}

fn extendable_source<N: PlanNode>(node: &Measured<N>) -> bool {
    node.extent.is_none() || node.style.duration == TimeDimension::MatchParent
}

fn resolve_extent<N: PlanNode>(
    node: &Measured<N>,
    parent: Option<Fraction>,
    root: bool,
    constrained: bool,
) -> Result<(Option<Fraction>, bool), LayoutError<N::Location>> {
    let style = &node.style;
    Ok(match style.duration {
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
                Some(math::sub(parent, style.margins_bounded()?)?.max(0.into())),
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
    })
}

fn child_occupied<N: PlanNode>(
    child: &Measured<N>,
    content: Option<Fraction>,
    constrained: bool,
) -> Result<Option<Fraction>, LayoutError<N::Location>> {
    Ok(resolve_extent(child, content, false, constrained)?
        .0
        .map(|v| temporal::end(v, child.style.margins_end()?))
        .transpose()?)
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
    let (duration, children_constrained) = resolve_extent(node, parent, root, constrained)?;
    let start = math::add(origin, style.offset)?;
    if start < zero {
        return Err("Animation offset places work before the beginning of the timeline".into());
    }
    if let Kind::WaitUntil(at) = node.animation.kind()
        && temporal::end(
            start,
            duration.ok_or("wait_until requires a finite duration")?,
        )? != at
    {
        return Err(
            "wait_until cannot follow a parent-sized action that shifts its start time".into(),
        );
    }
    // External presentation crops do not truncate an extendable source's native state.
    // Explicit descendant boxes keep their own clipping windows.
    let own_clip = if style.clips && !(root && extendable_source(node)) {
        duration
            .map(|v| temporal::end(start, v).map(|end| (start, end)))
            .transpose()?
    } else {
        None
    };
    let clip = intersect_clip(inherited_clip, own_clip);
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
        intrinsic: Extent::from_option(node.intrinsic.main),
        requested: style.duration,
        resolved: Extent::from_option(duration),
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
    let padding = style.padding_end()?;
    let content = duration
        .map(|v| math::sub(v, padding).map(|v| v.max(zero)))
        .transpose()?;
    let repeat = match node.animation.kind() {
        Kind::Repeat {
            count: Some(count), ..
        } => count,
        _ => 1,
    };
    let repeating = matches!(node.animation.kind(), Kind::Repeat { .. });
    let (mut occupied, mut infinite_occupancy, mut flow_count) = (zero, false, 0);
    let mut child_occupancies = Vec::with_capacity(node.children.len());
    for child in &node.children {
        if child.style.absolute {
            child_occupancies.push(None);
            continue;
        }
        let occ = child_occupied(child, content, children_constrained)?;
        child_occupancies.push(occ);
        if let Some(v) = occ {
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
        occupied = repeat_span(Some(occupied), style.gap, repeat, false)?.unwrap_or(zero);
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
    let mut cursor = temporal::sum_ends(&[start, style.padding_start, lead])?;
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
                math::sub(math::mul(period, Fraction::from(count as u64))?, spacing)?,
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

    let child_clip = intersect_clip(
        clip,
        cycle
            .filter(|_| style.clips)
            .map(|clock| (clock.start(), clock.end())),
    );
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
            cursor = temporal::sum_ends(&[cursor, style.gap, extra])?;
        }
        let at = if absolute {
            temporal::sum_ends(&[start, style.padding_start, child.style.margin_start])?
        } else if !sequential {
            let occupied = child_occupancies[child_index];
            let shift = match (style.justify, content, occupied) {
                (Justify::End | Justify::Center, Some(content), Some(occupied)) => {
                    temporal::alignment(style.justify, content, occupied, 1)?.0
                }
                _ => math::add(lead, math::mul(extra, Fraction::from(flow_index as u64))?)?,
            };
            temporal::sum_ends(&[start, style.padding_start, shift, child.style.margin_start])?
        } else {
            temporal::end(cursor, child.style.margin_start)?
        };
        place(
            child,
            at,
            content,
            false,
            children_constrained,
            child_clip,
            output,
        )?;
        if !absolute && sequential {
            let Some(occupied) = child_occupancies[child_index] else {
                if node.children.iter().skip(child_index + 1).any(|next| {
                    !next.style.absolute && (!next.is_page || next.size.main != Some(zero))
                }) {
                    return Err("an infinite animation must be the last blocking item; use absolute positioning to place it outside temporal flow".into());
                }
                past_infinite = true;
                continue;
            };
            cursor = temporal::end(cursor, occupied)?;
        }
        flow_index += usize::from(flow_item);
    }
    output.placements[index].end = output.placements.len();
    output.clock = previous_clock;
    Ok(())
}
