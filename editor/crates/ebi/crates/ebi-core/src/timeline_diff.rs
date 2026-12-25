//! Conservative visual invalidation intervals and shared sorted-timeline helpers.
use crate::{
    Animation, Fraction, HorizontalTransform, Property, RevealKind, Track, Value, earlier, math,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Common interval/cycle shape shared by element tracks, cell tracks, and list transitions.
pub(crate) trait TimedEvent {
    fn start(&self) -> Fraction;
    fn end(&self) -> Fraction;
    fn cycle(&self) -> Option<crate::math::cycle::Cycle>;
}

pub(crate) fn check_sample_time(time: Fraction, label: &str) -> Result<(), String> {
    if !math::finite(&time) || time < Fraction::from(0) {
        Err(format!("{label} must be finite and nonnegative"))
    } else {
        Ok(())
    }
}

pub(crate) fn slot<E: TimedEvent>(events: &imbl::Vector<E>, time: Fraction) -> usize {
    events
        .binary_search_by(|e| {
            if e.start() <= time {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        })
        .unwrap_err()
}

pub(crate) fn at_with_time<E: TimedEvent>(
    events: &imbl::Vector<E>,
    time: Fraction,
) -> Result<(Fraction, Option<&E>), String> {
    let find = |t| slot(events, t).checked_sub(1).map(|i| &events[i]);
    let Some(candidate) = find(time) else {
        return Ok((time, None));
    };
    match candidate.cycle() {
        Some(cycle) => {
            let local = cycle.time(time)?;
            Ok((local, find(local)))
        }
        None => Ok((time, Some(candidate))),
    }
}

pub(crate) fn at<E: TimedEvent>(
    events: &imbl::Vector<E>,
    time: Fraction,
) -> Result<Option<&E>, String> {
    Ok(at_with_time(events, time)?.1)
}

pub(crate) fn has_cycle_conflict<E: TimedEvent>(
    events: &imbl::Vector<E>,
    start: Fraction,
    cycle: Option<crate::math::cycle::Cycle>,
) -> bool {
    events.back().is_some_and(|e| {
        e.cycle().is_some_and(|prev| {
            Some(prev) != cycle && prev.until().is_none_or(|until| until > start)
        })
    })
}

pub(crate) fn overlaps_at<E: TimedEvent>(
    events: &imbl::Vector<E>,
    index: usize,
    start: Fraction,
    end: Fraction,
    cycle: Option<crate::math::cycle::Cycle>,
) -> bool {
    has_cycle_conflict(events, start, cycle)
        || index > 0 && events[index - 1].end() > start
        || events.get(index).is_some_and(|e| e.start() < end)
}

pub(crate) fn first_change<E: TimedEvent + PartialEq>(
    old: &imbl::Vector<E>,
    new: &imbl::Vector<E>,
    mut diff: impl FnMut(&E, &E) -> Option<Fraction>,
) -> Option<Fraction> {
    if old == new {
        return None;
    }
    let common = old
        .iter()
        .zip(new.iter())
        .take_while(|(a, b)| a == b)
        .count();
    old.iter()
        .skip(common)
        .zip(new.iter().skip(common))
        .find_map(|(a, b)| diff(a, b))
        .into_iter()
        .chain(old.iter().skip(new.len()).map(TimedEvent::start))
        .chain(new.iter().skip(old.len()).map(TimedEvent::start))
        .min()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: Fraction,
    /// Exclusive end; None means every later sample.
    pub end: Option<Fraction>,
}

pub(crate) fn keys<'a, K: Ord>(
    a: impl Iterator<Item = &'a K>,
    b: impl Iterator<Item = &'a K>,
) -> BTreeSet<&'a K> {
    a.chain(b).collect()
}

fn contains_time(ranges: &[TimeRange], time: Fraction) -> bool {
    let count = ranges.partition_point(|r| r.start <= time);
    count > 0 && ranges[count - 1].end.is_none_or(|end| time < end)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineDiff {
    pub invalidated: Vec<TimeRange>,
    pub old_duration: Fraction,
    pub new_duration: Fraction,
}

impl TimelineDiff {
    pub fn between(old: &Animation, new: &Animation) -> Self {
        let global = (&old.background, old.dpi, old.width, old.height, old.rate)
            != (&new.background, new.dpi, new.width, new.height, new.rate);
        fn layers(a: &Animation) -> BTreeMap<&str, (usize, &crate::Layer)> {
            a.layers
                .iter()
                .enumerate()
                .map(|(i, l)| (l.element.id.as_str(), (i, l)))
                .collect()
        }
        let (old_layers, new_layers) = (layers(old), layers(new));
        let mut traced = BTreeSet::new();
        let mut births = |a: &Animation| {
            let mut result = BTreeMap::new();
            a.list_views
                .visit_reachable(a.layers.iter().map(|l| (&l.element, l.birth)), |r| {
                    if let Some(trace) = &r.element.layout.trace {
                        traced.insert(trace.target.clone());
                    }
                    result.insert(r.element.id.clone(), r.birth);
                });
            result
        };
        let (old_births, new_births) = (births(old), births(new));
        let earliest_birth =
            |id: &str| earlier(old_births.get(id).copied(), new_births.get(id).copied());
        let mut dirty_from = global.then_some(Fraction::from(0));
        dirty_from = earlier(dirty_from, old.list_views.changed_from(&new.list_views));
        dirty_from = earlier(
            dirty_from,
            old.reactive.changed_from(&new.reactive, earliest_birth),
        );
        let empty = imbl::OrdMap::new();
        for id in keys(old.code_views.keys(), new.code_views.keys()) {
            let a = old.code_views.get(id).map_or(&empty, |s| &s.events);
            let b = new.code_views.get(id).map_or(&empty, |s| &s.events);
            for change in a.diff(b) {
                let start = match change {
                    imbl::ordmap::DiffItem::Add(_, e) | imbl::ordmap::DiffItem::Remove(_, e) => {
                        e.start
                    }
                    imbl::ordmap::DiffItem::Update {
                        old: (_, a),
                        new: (_, b),
                    } => a.start.min(b.start),
                };
                dirty_from = earlier(dirty_from, Some(start));
            }
        }
        for id in keys(old_layers.keys(), new_layers.keys()) {
            let (a, b) = (old_layers.get(id), new_layers.get(id));
            if a != b {
                dirty_from = earlier(
                    dirty_from,
                    a.into_iter().chain(b).map(|(_, l)| l.birth).min(),
                );
            }
        }
        let mut changed = Vec::new();
        let mut boundaries = BTreeSet::from([Fraction::from(0)]);
        boundaries.extend(dirty_from);
        for id in keys(old.tracks.keys(), new.tracks.keys()) {
            let (a, b) = (old.tracks.get(id), new.tracks.get(id));
            for property in a
                .into_iter()
                .chain(b)
                .flat_map(|p| p.keys())
                .collect::<BTreeSet<_>>()
            {
                let (a, b) = (
                    a.and_then(|p| p.get(property)),
                    b.and_then(|p| p.get(property)),
                );
                if a == b {
                    continue;
                }
                let Some(birth) = earliest_birth(id) else {
                    continue;
                };
                let paired_changes: Vec<_> = a
                    .zip(b)
                    .map(|(a, b)| {
                        a.iter()
                            .zip(b.iter())
                            .filter_map(|(a, b)| a.changed_from(b))
                            .collect()
                    })
                    .unwrap_or_default();
                if a.zip(b).is_some_and(|(a, b)| a.len() == b.len()) && paired_changes.is_empty() {
                    continue;
                }
                for cycle in a.into_iter().chain(b).flatten().filter_map(|t| t.cycle) {
                    dirty_from = earlier(dirty_from, Some(cycle.start()));
                }
                // A trail can still show a changed position after the next writer takes over.
                if *property == Property::Position && traced.contains(id.as_str()) {
                    dirty_from = earlier(dirty_from, Some(birth));
                }
                changed.push((id, *property, birth));
                boundaries.insert(birth);
                boundaries.extend(paired_changes);
                boundaries.extend(
                    a.into_iter()
                        .chain(b)
                        .flatten()
                        .flat_map(|t| [t.start, t.end]),
                );
            }
        }
        let boundaries: Vec<_> = boundaries.into_iter().collect();
        let mut invalidated: Vec<TimeRange> = Vec::new();
        for (index, &start) in boundaries.iter().enumerate() {
            let dirty = dirty_from.is_some_and(|from| start >= from)
                || changed.iter().any(|(id, property, birth)| {
                    start >= *birth
                        && !equivalent_track(
                            old,
                            new,
                            id,
                            *property,
                            select_track(old, id, *property, start),
                            select_track(new, id, *property, start),
                            start,
                        )
                });
            if !dirty {
                continue;
            }
            let end = boundaries.get(index + 1).copied();
            if let Some(prev) = invalidated.last_mut().filter(|p| p.end == Some(start)) {
                prev.end = end;
            } else {
                invalidated.push(TimeRange { start, end });
            }
        }
        Self {
            invalidated,
            old_duration: old.duration,
            new_duration: new.duration,
        }
    }

    pub fn affects(&self, time: Fraction) -> bool {
        contains_time(&self.invalidated, time)
    }
}

/// Exact sample equivalence during holds. Every moving interval retains rational time.
#[derive(Clone, Debug)]
pub struct SampleTimes {
    boundaries: Vec<Fraction>,
    moving: Vec<TimeRange>,
}

#[derive(Default)]
struct ClockEvents {
    boundaries: BTreeSet<Fraction>,
    moving: Vec<TimeRange>,
}

impl ClockEvents {
    fn track(&mut self, track: &Track, birth: Fraction) {
        self.record(
            track.start,
            track.end,
            track.is_changing(),
            birth,
            track.cycle,
        );
    }
    fn trace(
        &mut self,
        animation: &Animation,
        trace: &math::trace::Trace,
        birth: Fraction,
        budget: &mut usize,
    ) {
        // Include instantaneous writes. Their jump remains in the trail for one window.
        // Never expand a repeated cycle, even when it is clipped at a finite time.
        let mut add = |tracks: &imbl::Vector<Track>, budget: &mut usize| {
            for track in tracks {
                if *budget == 0 {
                    return;
                }
                *budget -= 1;
                let start = track.start.max(birth);
                let end = track
                    .cycle
                    .map_or(Some(track.end), |c| c.until())
                    .and_then(|end| math::arithmetic("+", end, trace.window).ok());
                if end.is_none_or(|t| t > start) {
                    self.moving.push(TimeRange { start, end });
                    self.boundaries.extend(end);
                }
            }
        };
        if let Some(tracks) = animation
            .tracks
            .get(trace.target.as_ref())
            .and_then(|p| p.get(&Property::Position))
        {
            add(tracks, budget);
        } else if *budget > 0
            && let Some(node) = animation
                .reactive
                .binding(&trace.target, Property::Position)
        {
            for cell in animation
                .reactive
                .cell_dependencies(node)
                .expect("validated position signal")
            {
                if let Some(cell) = animation.reactive.cells.get(&cell) {
                    add(&cell.tracks, budget);
                    if *budget == 0 {
                        break;
                    }
                }
            }
        }
        // Many trails can reference a single long timeline. Prefer exact-time rendering
        // over retaining an unbounded product of trail count and track count.
        if *budget == 0 {
            self.moving.push(TimeRange {
                start: birth,
                end: None,
            });
        }
    }
    fn record(
        &mut self,
        start: Fraction,
        end: Fraction,
        changed: bool,
        birth: Fraction,
        cycle: Option<crate::math::cycle::Cycle>,
    ) {
        if end >= birth {
            let (start, end) = (start.max(birth), end.max(birth));
            self.boundaries.extend([start, end]);
            if changed && start < end {
                self.moving.push(TimeRange {
                    start,
                    end: Some(end),
                });
            }
        }
        if changed {
            self.cycle(cycle);
        }
    }
    fn cycle(&mut self, cycle: Option<crate::math::cycle::Cycle>) {
        if let Some(cycle) = cycle {
            self.moving.push(TimeRange {
                start: cycle.start(),
                end: cycle.until(),
            });
            self.boundaries.extend(cycle.until());
        }
    }
    fn finish(mut self) -> SampleTimes {
        self.boundaries.insert(0.into());
        self.moving.sort_by_key(|r| r.start);
        let mut moving: Vec<TimeRange> = Vec::new();
        for range in self.moving {
            if let Some(prev) = moving
                .last_mut()
                .filter(|p| p.end.is_none_or(|e| e >= range.start))
            {
                prev.end = prev.end.zip(range.end).map(|(a, b)| a.max(b));
            } else {
                moving.push(range);
            }
        }
        SampleTimes {
            boundaries: self.boundaries.into_iter().collect(),
            moving,
        }
    }
}

/// One event collector serves both whole-scene and mounted-layer clocks. Future
/// live-list descendants participate before they enter an initial scene snapshot.
fn clocks(animation: &Animation, layered: bool) -> Vec<SampleTimes> {
    let count = if layered { animation.layers.len() } else { 1 };
    let mut events: Vec<ClockEvents> = (0..count).map(|_| ClockEvents::default()).collect();
    let mut nodes = vec![Vec::new(); count];
    if !layered {
        nodes[0].extend(animation.reactive.background);
    }
    let mut elements = BTreeMap::new();
    let mut views = BTreeMap::new();
    let mut trace_budget = crate::reactive::MAX_REACTIVE_NODES;
    let mut pending_scene_textures: Vec<(&crate::Element, usize, Fraction, usize)> = Vec::new();
    animation.list_views.visit_reachable(
        animation.layers.iter().map(|l| (&l.element, l.birth)),
        |r| {
            let root = if layered { r.root } else { 0 };
            let id = r.element.id.as_str();
            events[root].boundaries.insert(r.birth);
            if let Some(trace) = &r.element.layout.trace {
                events[root].trace(animation, trace, r.birth, &mut trace_budget);
            }
            elements.insert(id, (root, r.birth));
            if let Some(props) = animation.reactive.properties(id) {
                nodes[root].extend(props.values().copied());
            }
            if let Some(cell) = animation.list_views.view_cell(id) {
                views.insert(cell, (root, r.birth));
            }
            if let Some(crate::math::projection::Plot::Scene(scene)) =
                r.element.layout.plot.as_deref()
            {
                for st in scene.scene_textures() {
                    pending_scene_textures.push((&st.content, root, r.birth, 1));
                }
            }
        },
    );
    while let Some((el, root, birth, depth)) = pending_scene_textures.pop() {
        if depth > 4 {
            continue;
        }
        animation
            .list_views
            .visit_reachable(std::iter::once((el, birth)), |r| {
                let id = r.element.id.as_str();
                if let Some(trace) = &r.element.layout.trace {
                    events[root].trace(animation, trace, birth, &mut trace_budget);
                }
                elements.insert(id, (root, birth));
                if let Some(props) = animation.reactive.properties(id) {
                    nodes[root].extend(props.values().copied());
                }
                if let Some(cell) = animation.list_views.view_cell(id) {
                    views.insert(cell, (root, birth));
                }
                if let Some(crate::math::projection::Plot::Scene(scene)) =
                    r.element.layout.plot.as_deref()
                {
                    for st in scene.scene_textures() {
                        pending_scene_textures.push((&st.content, root, birth, depth + 1));
                    }
                }
            });
    }
    for (id, props) in &animation.tracks {
        if let Some(&(root, birth)) = elements.get(id.as_str()) {
            for track in props.values().flatten() {
                events[root].track(track, birth);
            }
        }
    }
    // The canonical graph walker visits shared ancestors once per layer instead
    // of rewalking the DAG independently for every bound property.
    for (root, nodes) in nodes.into_iter().enumerate() {
        if nodes.is_empty() {
            continue;
        }
        let cells = animation
            .reactive
            .dependency_cells(nodes)
            .expect("retained bindings reference a validated graph");
        let birth = if layered {
            animation.layers[root].birth
        } else {
            0.into()
        };
        for id in cells {
            if let Some(cell) = animation.reactive.cells.get(&id) {
                for track in &cell.tracks {
                    events[root].track(track, birth);
                }
            }
        }
    }
    for (cell, start, end, changed, cycle) in
        animation.list_views.events(|id| elements.contains_key(id))
    {
        if let Some(&(root, birth)) = views.get(&cell) {
            events[root].record(start, end, changed, birth, cycle);
        }
    }
    for (id, state) in &animation.code_views {
        if let Some(&(root, birth)) = elements.get(id.as_str()) {
            for e in state.events.values() {
                events[root].record(e.start, e.end, e.from != e.to, birth, e.cycle);
            }
        }
    }
    for (index, layer) in animation.layers.iter().enumerate() {
        events[if layered { index } else { 0 }]
            .cycle(layer.cycle.filter(|c| layer.birth > c.start()));
    }
    events.into_iter().map(ClockEvents::finish).collect()
}

impl SampleTimes {
    pub fn new(animation: &Animation) -> Self {
        clocks(animation, false)
            .pop()
            .expect("whole-scene sample clock")
    }
    /// Clocks match immutable mounted-layer indices and exclude unrelated layers.
    /// Build once per prepared scene; sampling performs only indexed lookups.
    pub fn for_layers(animation: &Animation) -> Vec<Self> {
        clocks(animation, true)
    }
    /// A hold's canonical time is reusable. None means some relevant state is moving.
    pub fn constant_time(&self, time: Fraction) -> Result<Option<Fraction>, String> {
        check_sample_time(time, "sample time")?;
        if contains_time(&self.moving, time) {
            return Ok(None);
        }
        let count = self.boundaries.partition_point(|&b| b <= time);
        Ok(Some(self.boundaries[count - 1]))
    }
    pub fn canonical(&self, time: Fraction) -> Result<Fraction, String> {
        Ok(self.constant_time(time)?.unwrap_or(time))
    }
}

fn select_track<'a>(
    animation: &'a Animation,
    id: &str,
    property: Property,
    time: Fraction,
) -> Option<&'a Track> {
    Track::at(animation.tracks.get(id)?.get(&property)?, time)
        .ok()
        .flatten()
}

fn equivalent_track(
    old: &Animation,
    new: &Animation,
    id: &str,
    property: Property,
    a: Option<&Track>,
    b: Option<&Track>,
    time: Fraction,
) -> bool {
    let moving = |t: Option<&Track>| t.is_some_and(|t| time < t.end && t.is_changing());
    if moving(a) || moving(b) {
        return match (a, b) {
            (Some(a), Some(b)) => a.changed_from(b).is_none_or(|change| time < change),
            _ => false,
        };
    }
    let constant = |animation: &Animation,
                    track: Option<&Track>|
     -> Option<(Value, RevealKind, HorizontalTransform)> {
        let el = animation.find(id)?;
        Some(match track {
            Some(t) => (
                if time >= t.end {
                    t.to.clone()
                } else {
                    t.from.clone()
                },
                t.reveal.unwrap_or(el.reveal.kind),
                t.horizontal.unwrap_or(el.horizontal),
            ),
            None => (el.property(property).ok()?, el.reveal.kind, el.horizontal),
        })
    };
    constant(old, a) == constant(new, b)
}
