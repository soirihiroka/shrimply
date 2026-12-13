//! Compact execution winners; repeated clocks never expand into individual cycles.
use super::{Fraction, TimeMapEntry, math};
use std::{collections::BTreeMap, mem::size_of, sync::Arc};

type Key = (usize, usize);
type Events<T, P = usize> = BTreeMap<P, Vec<(bool, T)>>;
const MISSING: usize = usize::MAX;

#[derive(Clone)]
pub(super) struct Index {
    count: Option<usize>,
    rate: Fraction,
    dense: Arc<[Option<Arc<TimeMapEntry>>]>,
    base: Runs<usize>,
    clocks: Vec<Clock>,
    active: Runs<imbl::OrdSet<usize>>,
}
#[derive(Clone)]
struct Clock {
    cycle: crate::math::cycle::Cycle,
    phases: Runs<usize, Fraction>,
    points: BTreeMap<Fraction, Key>,
}

#[derive(Clone, Default)]
struct Runs<T, P = usize> {
    starts: Vec<P>,
    values: Vec<T>,
}
impl<T, P: Ord> Runs<T, P> {
    fn get(&self, frame: P) -> Option<&T> {
        self.starts
            .partition_point(|s| *s <= frame)
            .checked_sub(1)
            .map(|i| &self.values[i])
    }
}

impl Default for Index {
    fn default() -> Self {
        Self {
            count: Some(0),
            rate: 0.into(),
            dense: Arc::default(),
            base: Runs::default(),
            clocks: Vec::new(),
            active: Runs::default(),
        }
    }
}

impl Index {
    pub(super) fn count(&self) -> Option<usize> {
        self.count
    }

    pub(super) fn at<'a>(
        &'a self,
        frame: usize,
        entries: &'a imbl::Vector<Arc<TimeMapEntry>>,
    ) -> Option<&'a TimeMapEntry> {
        if self.count.is_some_and(|c| frame >= c) {
            return None;
        }
        if !self.dense.is_empty() {
            return self.dense[frame].as_deref();
        }
        let time = math::arithmetic("/", Fraction::from(frame as u64), self.rate).ok()?;
        let mut winner = self.base.get(frame).copied().filter(|&i| i != MISSING);
        for &index in self.active.get(frame).into_iter().flatten() {
            let clock = &self.clocks[index];
            if time < clock.cycle.start() || clock.cycle.until().is_some_and(|e| time > e) {
                continue;
            }
            let phase = clock.cycle.time(time).ok()?;
            for cand in [
                clock.phases.get(phase).copied(),
                clock.points.get(&phase).map(|k| k.0),
            ]
            .into_iter()
            .flatten()
            .filter(|&i| i != MISSING)
            {
                if winner.is_none_or(|prev| key(&entries[cand], cand) > key(&entries[prev], prev)) {
                    winner = Some(cand);
                }
            }
        }
        entries.get(winner?).map(AsRef::as_ref)
    }

    pub(super) fn build(
        entries: &imbl::Vector<Arc<TimeMapEntry>>,
        count: Option<usize>,
        rate: Fraction,
        mut budget: usize,
        event_index: &crate::EventIndex,
    ) -> Result<Self, String> {
        if count == Some(0) {
            return Ok(Self::default());
        }
        let mut base = Events::new();
        let mut groups = vec![
            (
                None,
                Events::<Key, Fraction>::new(),
                BTreeMap::<Fraction, Key>::new()
            );
            event_index.groups().len()
        ];
        for (index, entry) in entries.iter().enumerate() {
            if let Some(cycle) = entry.clock.as_deref() {
                let group = event_index
                    .groups()
                    .binary_search_by_key(&(cycle.start(), cycle.end(), cycle.until()), |g| {
                        (g.start, g.end, g.until)
                    })
                    .map_err(
                        |_| "time map source clock is absent from its canonical event index",
                    )?;
                groups[group].0 = Some(*cycle);
                let end = entry.end.unwrap_or(cycle.end());
                if entry.start == end {
                    groups[group]
                        .2
                        .entry(entry.start)
                        .and_modify(|old| *old = (*old).max(key(entry, index)))
                        .or_insert(key(entry, index));
                } else {
                    push_span(
                        &mut groups[group].1,
                        entry.start,
                        Some(end),
                        key(entry, index),
                    );
                }
            } else {
                add(&mut base, entry, rate, index)?;
            }
        }
        let base = winners(base, count, &mut budget)?;
        let mut clocks = Vec::with_capacity(groups.len());
        let mut active = Events::new();
        for (cycle, events, points) in groups {
            let cycle = cycle.ok_or("time map event clock has no source provenance")?;
            let start = frame_at(cycle.start(), rate)?;
            let end = cycle
                .until()
                .map(|e| frame_at(e, rate))
                .transpose()?
                .map(|e| e.saturating_add(1))
                .into_iter()
                .chain(count)
                .min();
            if end.is_none_or(|e| start < e) {
                push_span(&mut active, start, end, clocks.len());
            }
            charge(
                &mut budget,
                points
                    .len()
                    .saturating_mul(size_of::<(Fraction, Key)>() + 4 * size_of::<usize>()),
            )?;
            clocks.push(Clock {
                cycle,
                phases: winners(events, None, &mut budget)?,
                points,
            });
        }
        charge(
            &mut budget,
            clocks.capacity().saturating_mul(size_of::<Clock>()),
        )?;
        let active = sweep(active, count, &mut budget, Clone::clone, |s| {
            s.len().saturating_mul(size_of::<usize>() * 4)
        })?;
        let mut index = Self {
            count,
            rate,
            dense: Arc::default(),
            base,
            clocks,
            active,
        };
        // Small timelines retain direct frame lookup. Large timelines retain only event runs.
        let dense_bytes = count.and_then(|c| c.checked_mul(size_of::<Option<Arc<TimeMapEntry>>>()));
        if let Some(count) =
            count.filter(|_| index.clocks.is_empty() && dense_bytes.is_some_and(|b| b <= budget))
        {
            let mut dense = vec![None; count];
            for (run, start) in index.base.starts.iter().copied().enumerate() {
                let end = index.base.starts.get(run + 1).copied().unwrap_or(count);
                let w = index.base.values[run];
                dense[start..end].fill((w != MISSING).then(|| entries[w].clone()));
            }
            (index.dense, index.base, index.active) =
                (dense.into(), Runs::default(), Runs::default());
        }
        Ok(index)
    }
}

fn key(entry: &TimeMapEntry, index: usize) -> Key {
    (index, entry.statement)
}
fn frame_at(time: Fraction, rate: Fraction) -> Result<usize, String> {
    usize::try_from(math::frame_count(time, rate)?)
        .map_err(|_| "time map frame exceeds address space".into())
}
fn push_span<T: Copy, P: Ord>(events: &mut Events<T, P>, start: P, end: Option<P>, item: T) {
    events.entry(start).or_default().push((true, item));
    if let Some(end) = end {
        events.entry(end).or_default().push((false, item));
    }
}
fn add(
    events: &mut Events<Key>,
    entry: &TimeMapEntry,
    rate: Fraction,
    index: usize,
) -> Result<(), String> {
    let start = frame_at(entry.start, rate)?;
    let end = match entry.end {
        None => None,
        Some(end) if entry.start == end => {
            if math::arithmetic("/", Fraction::from(start as u64), rate)? != entry.start {
                return Ok(());
            }
            Some(start.checked_add(1).ok_or("time map boundary overflow")?)
        }
        Some(end) => {
            let end_frame = frame_at(end, rate)?;
            if end_frame <= start {
                return Ok(());
            }
            Some(end_frame)
        }
    };
    push_span(events, start, end, key(entry, index));
    Ok(())
}
fn winners<P: Ord + Copy>(
    events: Events<Key, P>,
    count: Option<P>,
    budget: &mut usize,
) -> Result<Runs<usize, P>, String> {
    sweep(
        events,
        count,
        budget,
        |s| s.iter().next_back().map_or(MISSING, |k| k.0),
        |_| 0,
    )
}
fn sweep<K: Ord + Copy, V: PartialEq, P: Ord + Copy>(
    events: Events<K, P>,
    count: Option<P>,
    budget: &mut usize,
    value: impl Fn(&imbl::OrdSet<K>) -> V,
    extra: impl Fn(&imbl::OrdSet<K>) -> usize,
) -> Result<Runs<V, P>, String> {
    let mut active = imbl::OrdSet::new();
    let mut runs = Runs {
        starts: Vec::new(),
        values: Vec::new(),
    };
    for (frame, changes) in events {
        if count.is_some_and(|c| frame >= c) {
            break;
        }
        for (_, k) in changes.iter().filter(|(a, _)| !*a) {
            active.remove(k);
        }
        for (_, k) in changes.into_iter().filter(|(a, _)| *a) {
            active.insert(k);
        }
        let current = value(&active);
        if runs.values.last() != Some(&current) {
            charge(
                budget,
                (if runs.values.is_empty() { 4 } else { 2 }) * (size_of::<P>() + size_of::<V>())
                    + extra(&active),
            )?;
            runs.starts.push(frame);
            runs.values.push(current);
        }
    }
    Ok(runs)
}
fn charge(budget: &mut usize, bytes: usize) -> Result<(), String> {
    *budget = budget.checked_sub(bytes).ok_or("time map execution index exceeds its byte budget; reduce concurrent source events or increase the host's time-map limit")?;
    Ok(())
}
