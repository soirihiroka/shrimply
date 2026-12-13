//! Conservative visual invalidation intervals. Equality proves reuse; uncertainty invalidates.
use crate::{
    Animation, Fraction, HorizontalTransform, Property, RevealKind, Track, Value, earlier, math,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: Fraction,
    /// Exclusive end; None means every later sample.
    pub end: Option<Fraction>,
}

fn keys<'a, K: Ord>(
    a: impl Iterator<Item = &'a K>,
    b: impl Iterator<Item = &'a K>,
) -> BTreeSet<&'a K> {
    a.chain(b).collect()
}

fn contains_time(ranges: &[TimeRange], time: Fraction) -> bool {
    let count = ranges.partition_point(|range| range.start <= time);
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
        fn layers(animation: &Animation) -> BTreeMap<&str, (usize, &crate::Layer)> {
            animation
                .layers
                .iter()
                .enumerate()
                .map(|(index, layer)| (layer.element.id.as_str(), (index, layer)))
                .collect()
        }
        let (old_layers, new_layers) = (layers(old), layers(new));
        let births = |animation: &Animation| {
            let mut result = BTreeMap::new();
            animation.list_views.visit_reachable(
                animation
                    .layers
                    .iter()
                    .map(|layer| (&layer.element, layer.birth)),
                |reachable| {
                    result.insert(reachable.element.id.clone(), reachable.birth);
                },
            );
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
            let a = old.code_views.get(id).map_or(&empty, |state| &state.events);
            let b = new.code_views.get(id).map_or(&empty, |state| &state.events);
            for change in a.diff(b) {
                let start = match change {
                    imbl::ordmap::DiffItem::Add(_, event)
                    | imbl::ordmap::DiffItem::Remove(_, event) => event.start,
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
                    a.into_iter().chain(b).map(|(_, layer)| layer.birth).min(),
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
                .flat_map(|properties| properties.keys())
                .collect::<BTreeSet<_>>()
            {
                let a = a.and_then(|properties| properties.get(property));
                let b = b.and_then(|properties| properties.get(property));
                if a == b {
                    continue;
                }
                let Some(birth) = earliest_birth(id) else {
                    continue;
                };
                let paired_changes = a
                    .zip(b)
                    .map(|(a, b)| {
                        a.iter()
                            .zip(b.iter())
                            .filter_map(|(a, b)| a.changed_from(b))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if a.zip(b).is_some_and(|(a, b)| a.len() == b.len()) && paired_changes.is_empty() {
                    continue;
                }
                for cycle in a
                    .into_iter()
                    .chain(b)
                    .flatten()
                    .filter_map(|track| track.cycle)
                {
                    dirty_from = earlier(dirty_from, Some(cycle.start()));
                }
                changed.push((id, *property, birth));
                boundaries.insert(birth);
                boundaries.extend(paired_changes);
                boundaries.extend(
                    a.into_iter()
                        .chain(b)
                        .flatten()
                        .flat_map(|track| [track.start, track.end]),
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
            if let Some(previous) = invalidated.last_mut()
                && previous.end == Some(start)
            {
                previous.end = end;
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
        self.boundaries.insert(Fraction::from(0));
        self.moving.sort_by_key(|range| range.start);
        let mut moving: Vec<TimeRange> = Vec::new();
        for range in self.moving {
            if let Some(previous) = moving.last_mut()
                && previous.end.is_none_or(|end| end >= range.start)
            {
                previous.end = previous.end.zip(range.end).map(|(a, b)| a.max(b));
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
    animation.list_views.visit_reachable(
        animation
            .layers
            .iter()
            .map(|layer| (&layer.element, layer.birth)),
        |reachable| {
            let root = if layered { reachable.root } else { 0 };
            let id = reachable.element.id.as_str();
            events[root].boundaries.insert(reachable.birth);
            elements.insert(id, (root, reachable.birth));
            if let Some(properties) = animation.reactive.properties(id) {
                nodes[root].extend(properties.values().copied());
            }
            if let Some(cell) = animation.list_views.view_cell(id) {
                views.insert(cell, (root, reachable.birth));
            }
        },
    );
    for (id, properties) in &animation.tracks {
        if let Some(&(root, birth)) = elements.get(id.as_str()) {
            for track in properties.values().flatten() {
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
            Fraction::from(0)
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
            for event in state.events.values() {
                events[root].record(
                    event.start,
                    event.end,
                    event.from != event.to,
                    birth,
                    event.cycle,
                );
            }
        }
    }
    for (index, layer) in animation.layers.iter().enumerate() {
        events[if layered { index } else { 0 }]
            .cycle(layer.cycle.filter(|cycle| layer.birth > cycle.start()));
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
        if !math::finite(&time) || time < Fraction::from(0) {
            return Err("sample time must be finite and nonnegative".into());
        }
        if contains_time(&self.moving, time) {
            return Ok(None);
        }
        let count = self
            .boundaries
            .partition_point(|&boundary| boundary <= time);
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
    let tracks = animation.tracks.get(id)?.get(&property)?;
    Track::at(tracks, time).ok().flatten()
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
    let moving =
        |track: Option<&Track>| track.is_some_and(|track| time < track.end && track.is_changing());
    if moving(a) || moving(b) {
        return match (a, b) {
            (Some(a), Some(b)) => a.changed_from(b).is_none_or(|change| time < change),
            _ => false,
        };
    }
    let constant = |animation: &Animation,
                    track: Option<&Track>|
     -> Option<(Value, RevealKind, HorizontalTransform)> {
        let element = animation.find(id)?;
        Some(match track {
            Some(track) => (
                if time >= track.end {
                    track.to.clone()
                } else {
                    track.from.clone()
                },
                track.reveal.unwrap_or(element.reveal.kind),
                track.horizontal.unwrap_or(element.horizontal),
            ),
            None => (
                element.property(property).ok()?,
                element.reveal.kind,
                element.horizontal,
            ),
        })
    };
    constant(old, a) == constant(new, b)
}
