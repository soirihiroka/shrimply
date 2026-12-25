//! Persistent list snapshots and indexed transitions; sampling never replays list edits.
mod fingerprint;
mod serialization;
use crate::{
    Animation, Easing, Element, Fraction, Geometry, List, Type, Value, math, timeline_diff,
};
use imbl::{OrdMap, OrdSet, Vector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

fn same_snapshot(a: &List, b: &List) -> bool {
    a.element_type == b.element_type && a.shares_values(b)
}

fn flow_ids(
    items: &List,
    reactive: &crate::reactive::ReactiveGraph,
) -> Result<OrdSet<String>, String> {
    let mut ids = OrdSet::new();
    for element in elements(items)? {
        if crate::scene::flow_controls_position(element, reactive) {
            ids.insert(element.id.clone());
        }
        crate::scene::collect_flow_positions(element, reactive, &mut ids);
    }
    Ok(ids)
}

const MAX_LIST_EVENTS: usize =
    crate::reactive::MAX_REACTIVE_BYTES / std::mem::size_of::<Transition>();
const MAX_LIST_ELEMENTS: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "serialization::ListViewsData")]
pub struct ListViews {
    channels: OrdMap<u64, Channel>,
    views: OrdMap<String, u64>,
    /// Each stable identity has one immutable definition, shared across snapshots.
    catalog: OrdMap<String, Element>,
    owners: OrdMap<String, u64>,
    events: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Channel {
    initial: Snapshot,
    transitions: Vector<Transition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    items: List,
    ids: OrdSet<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Transition {
    #[serde(default)]
    cycle: Option<crate::math::cycle::Cycle>,
    #[serde(default)]
    interpolation: Option<(Fraction, Fraction)>,
    start: Fraction,
    end: Fraction,
    from: Snapshot,
    to: Snapshot,
    easing: Easing,
    /// The same operation supplies proof checking and compact visual keys.
    operation: Option<crate::ListEdit>,
}

impl timeline_diff::TimedEvent for Transition {
    fn start(&self) -> Fraction {
        self.start
    }
    fn end(&self) -> Fraction {
        self.end
    }
    fn cycle(&self) -> Option<crate::math::cycle::Cycle> {
        self.cycle
    }
}

pub(crate) struct Selection<'a> {
    pub from: &'a List,
    pub to: &'a List,
    pub progress: Fraction,
    pub appearance: Fraction,
    pub active: bool,
}

pub(crate) fn elements(items: &List) -> Result<impl Iterator<Item = &Element>, String> {
    if items.element_type.as_ref() != &Type::Element {
        return Err(format!(
            "live Box children require List<Element>, found List<{}>",
            items.element_type
        ));
    }
    if items
        .values
        .iter()
        .any(|item| !matches!(item, Value::Element(_)))
    {
        return Err("live list contains a non-element value".into());
    }
    Ok(items.values.iter().map(|v| match v {
        Value::Element(e) => e.as_ref(),
        _ => unreachable!("validated element list"),
    }))
}

impl Channel {
    fn endpoints(
        &self,
        time: Fraction,
    ) -> Result<(Fraction, &List, &List, Option<&Transition>), String> {
        let (local, event) = timeline_diff::at_with_time(&self.transitions, time)?;
        let (from, to, active) = match event {
            Some(e) if local < e.end || e.interpolation.is_some_and(|(_, end)| end > e.end) => {
                (&e.from.items, &e.to.items, Some(e))
            }
            Some(e) => (&e.to.items, &e.to.items, None),
            None => (&self.initial.items, &self.initial.items, None),
        };
        Ok((local, from, to, active))
    }

    fn at(&self, time: Fraction) -> Result<Selection<'_>, String> {
        let (local, from, to, event) = self.endpoints(time)?;
        let (progress, appearance, active) = if let Some(e) = event {
            let (start, end) = e.interpolation.unwrap_or((e.start, e.end));
            let (p, a) =
                math::eased_progress(e.easing, math::progress(local.min(e.end), start, end)?)?;
            (p, a, true)
        } else {
            (1.into(), 1.into(), false)
        };
        Ok(Selection {
            from,
            to,
            progress,
            appearance,
            active,
        })
    }
}

/// A mounted element or a future item of a mounted live view.
#[derive(Clone, Copy)]
pub struct ReachableElement<'a> {
    pub element: &'a Element,
    pub birth: Fraction,
    pub root: usize,
    pub parent: Option<&'a Element>,
}

impl ListViews {
    fn visit_owned<'a>(
        &self,
        items: &'a List,
        visit: &mut impl FnMut(&'a Element) -> Result<(), String>,
    ) -> Result<(), String> {
        fn walk<'a>(
            el: &'a Element,
            views: &OrdMap<String, u64>,
            visit: &mut impl FnMut(&'a Element) -> Result<(), String>,
        ) -> Result<(), String> {
            visit(el)?;
            if !views.contains_key(&el.id)
                && let Some(children) = el.geometry.children()
            {
                for child in children {
                    walk(child, views, visit)?;
                }
            }
            Ok(())
        }
        for element in elements(items)? {
            walk(element, &self.views, visit)?;
        }
        Ok(())
    }

    fn snapshot_ids(&self, items: &List) -> Result<OrdSet<String>, String> {
        let mut ids = OrdSet::new();
        self.visit_owned(items, &mut |el| {
            ids.insert(el.id.clone());
            Ok(())
        })?;
        Ok(ids)
    }

    /// Reachability is prepared once from static roots and catalog ownership.
    /// Future children may themselves contain live views; their clocks must not
    /// disappear merely because they were absent from the initial scene tree.
    pub(crate) fn reachable_views<'a>(
        &'a self,
        roots: impl Iterator<Item = &'a Element>,
    ) -> BTreeSet<&'a str> {
        let mut views = BTreeSet::new();
        self.visit_reachable(roots.map(|e| (e, 0.into())), |r| {
            if self.views.contains_key(&r.element.id) {
                views.insert(r.element.id.as_str());
            }
        });
        views
    }

    /// Visit static and future catalog children once, at the earliest birth of
    /// any mounted view which can expose them. Catalog-only items stay absent.
    /// The callback also receives the input root index, preserving paint order.
    pub fn visit_reachable<'a>(
        &'a self,
        roots: impl Iterator<Item = (&'a Element, Fraction)>,
        mut visit: impl FnMut(ReachableElement<'a>),
    ) {
        let mut owned = std::collections::BTreeMap::<u64, Vec<&'a Element>>::new();
        for (id, element) in &self.catalog {
            if let Some(cell) = self.owners.get(id) {
                owned.entry(*cell).or_default().push(element);
            }
        }
        let mut pending: Vec<_> = roots
            .enumerate()
            .map(|(root, (element, birth))| ReachableElement {
                element,
                birth,
                root,
                parent: None,
            })
            .collect();
        pending.sort_unstable_by_key(|e| std::cmp::Reverse(e.birth));
        let mut seen = BTreeSet::new();
        while let Some(reachable) = pending.pop() {
            let ReachableElement {
                element,
                birth,
                root,
                ..
            } = reachable;
            if !seen.insert(element.id.as_str()) {
                continue;
            }
            visit(reachable);
            let mut push = |child: &'a Element| {
                pending.push(ReachableElement {
                    element: child,
                    birth,
                    root,
                    parent: Some(element),
                });
            };
            if let Some(children) = self.views.get(&element.id).and_then(|c| owned.get(c)) {
                children.iter().copied().for_each(&mut push);
            }
            if let Some(children) = element.geometry.children() {
                children.iter().for_each(&mut push);
            }
        }
    }

    pub fn has_cell(&self, cell: u64) -> bool {
        self.channels.contains_key(&cell)
    }
    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
    }
    pub fn active_transition_key(
        &self,
        element: &Element,
        time: Fraction,
    ) -> Result<Option<u64>, String> {
        if self.views.is_empty() {
            return Ok(None);
        }
        use std::hash::{Hash, Hasher};
        fn visit(
            lists: &ListViews,
            element: &Element,
            time: Fraction,
            hasher: &mut std::collections::hash_map::DefaultHasher,
            any: &mut bool,
        ) -> Result<(), String> {
            if let Some(s) = lists.selection(&element.id, time)?
                && s.active
            {
                *any = true;
                element.id.hash(hasher);
                s.progress.hash(hasher);
                s.appearance.hash(hasher);
                0u8.hash(hasher);
                for item in elements(s.from)? {
                    item.id.hash(hasher);
                }
                1u8.hash(hasher);
                for item in elements(s.to)? {
                    item.id.hash(hasher);
                }
            }
            if let Some(children) = element.geometry.children() {
                for child in children {
                    visit(lists, child, time, hasher, any)?;
                }
            }
            Ok(())
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let mut any = false;
        visit(self, element, time, &mut hasher, &mut any)?;
        Ok(any.then(|| hasher.finish()))
    }
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.catalog.values()
    }
    pub(crate) fn find(&self, id: &str) -> Option<&Element> {
        self.catalog.get(id)
    }
    pub(crate) fn views_in(&self, element: &Element, cell: u64) -> bool {
        self.views
            .iter()
            .any(|(view, owner)| *owner == cell && element.find(view).is_some())
    }
    pub(crate) fn owner(&self, id: &str) -> Option<u64> {
        self.owners.get(id).copied()
    }
    pub(crate) fn view_cell(&self, id: &str) -> Option<u64> {
        self.views.get(id).copied()
    }

    pub(crate) fn selection(
        &self,
        view: &str,
        time: Fraction,
    ) -> Result<Option<Selection<'_>>, String> {
        self.views
            .get(view)
            .map(|cell| {
                self.channels
                    .get(cell)
                    .ok_or_else(|| "list view references a missing channel".to_string())?
                    .at(time)
            })
            .transpose()
    }

    pub fn sample(&self, cell: u64, time: Fraction) -> Result<Option<List>, String> {
        timeline_diff::check_sample_time(time, "list sample time")?;
        // Logical sampling is a step lookup: no easing or visual interpolation work.
        self.channels
            .get(&cell)
            .map(|ch| Ok(ch.endpoints(time)?.1.clone()))
            .transpose()
    }

    pub(crate) fn visual_children(
        &self,
        view: &str,
        time: Fraction,
    ) -> Result<Option<Vector<Element>>, String> {
        let Some(cell) = self.views.get(view) else {
            return Ok(None);
        };
        let ch = self
            .channels
            .get(cell)
            .ok_or("list view references a missing channel")?;
        let (_, from, to, event) = ch.endpoints(time)?;
        let mut children: Vector<_> = elements(to)?.cloned().collect();
        if event.is_some() {
            let target: BTreeSet<_> = elements(to)?.map(|e| e.id.as_str()).collect();
            children.extend(
                elements(from)?
                    .filter(|e| !target.contains(e.id.as_str()))
                    .cloned(),
            );
        }
        Ok(Some(children))
    }

    pub(crate) fn events<'a>(
        &'a self,
        visible: impl Fn(&str) -> bool + 'a,
    ) -> impl Iterator<
        Item = (
            u64,
            Fraction,
            Fraction,
            bool,
            Option<crate::math::cycle::Cycle>,
        ),
    > + 'a {
        let cells: BTreeSet<_> = self
            .views
            .iter()
            .filter(|(v, _)| visible(v))
            .map(|(_, c)| *c)
            .collect();
        self.channels
            .iter()
            .filter(move |(c, _)| cells.contains(c))
            .flat_map(|(cell, ch)| {
                ch.transitions
                    .iter()
                    .map(move |e| (*cell, e.start, e.end, e.from != e.to, e.cycle))
            })
    }

    pub(crate) fn changed_from(&self, next: &Self) -> Option<Fraction> {
        if self.views != next.views {
            return Some(0.into());
        }
        let mut first = None;
        for cell in self.views.values().collect::<BTreeSet<_>>() {
            let (Some(old), Some(new)) = (self.channels.get(cell), next.channels.get(cell)) else {
                return Some(0.into());
            };
            if old.initial != new.initial {
                return Some(0.into());
            }
            first = crate::earlier(
                first,
                timeline_diff::first_change(&old.transitions, &new.transitions, |a, b| {
                    Some(a.start.min(b.start))
                }),
            );
        }
        first
    }

    fn validate(&self, cell: u64, items: &List) -> Result<OrdMap<String, Element>, String> {
        let mut additions = OrdMap::new();
        self.visit_owned(items, &mut |el| {
            if self.owners.get(&el.id).is_some_and(|&owner| owner != cell) {
                return Err(format!(
                    "list element '{}' is already owned by another list; construct a separate element for each view",
                    el.id
                ));
            }
            if self
                .catalog
                .get(&el.id)
                .is_some_and(|existing| existing != el)
            {
                return Err(format!(
                    "list element '{}' changed its definition; reuse the original element to move it, or give the replacement a new stable identity",
                    el.id
                ));
            }
            if additions.len() >= MAX_LIST_ELEMENTS {
                return Err("retained list element limit exceeded".into());
            }
            if additions.insert(el.id.clone(), el.clone()).is_some() {
                return Err(format!("duplicate list element identity '{}'", el.id));
            }
            Ok(())
        })?;
        if self.catalog.len().saturating_add(
            additions
                .keys()
                .filter(|id| !self.catalog.contains_key(*id))
                .count(),
        ) > MAX_LIST_ELEMENTS
        {
            return Err("retained list element limit exceeded".into());
        }
        if additions.keys().any(|id| self.views.contains_key(id)) {
            let mut candidate = self.clone();
            candidate.retain(cell, additions.clone());
            candidate.validate_view_graph(&self.views.values().copied().collect())?;
        }
        Ok(additions)
    }

    fn retain(&mut self, cell: u64, additions: OrdMap<String, Element>) {
        for (id, element) in additions {
            self.owners.insert(id.clone(), cell);
            self.catalog.insert(id, element);
        }
    }
}

impl Animation {
    fn check_list_additions(
        &self,
        cell: u64,
        additions: &OrdMap<String, Element>,
        view_id: Option<&str>,
    ) -> Result<(), String> {
        for (id, element) in additions {
            if self.find(id).is_some_and(|existing| existing != element)
                || self.find(id).is_some()
                    && self.list_views.owner(id) != Some(cell)
                    && view_id
                        .is_none_or(|v| self.find(v).is_none_or(|root| root.find(id).is_none()))
            {
                return Err(format!("duplicate element identity '{id}'"));
            }
        }
        Ok(())
    }

    fn commit_list_additions(
        &mut self,
        cell: u64,
        additions: OrdMap<String, Element>,
        flow: OrdSet<String>,
    ) {
        for id in additions.keys() {
            self.element_index.entry(id.clone()).or_default();
        }
        self.list_views.retain(cell, additions);
        self.flow_controlled.extend(flow);
    }

    pub fn set_list(&mut self, cell: u64, initial: List) -> Result<(), String> {
        if self.list_views.channels.contains_key(&cell) {
            return Err(format!("list cell {cell} is already registered"));
        }
        if self.list_views.channels.len() >= MAX_LIST_ELEMENTS {
            return Err("retained list channel limit exceeded".into());
        }
        self.list_views.channels.insert(
            cell,
            Channel {
                initial: Snapshot {
                    items: initial,
                    ids: OrdSet::new(),
                },
                transitions: Vector::new(),
            },
        );
        Ok(())
    }

    pub fn bind_list(&mut self, cell: u64, view: &Element, initial: List) -> Result<(), String> {
        if !(view.layout.direction.is_some()
            && matches!(view.geometry.as_ref(), Geometry::Box { .. }))
        {
            return Err("live list children require a Box with flow layout".into());
        }
        if self.list_views.views.contains_key(&view.id) {
            return Err(format!("list view '{}' is already bound", view.id));
        }
        if self.list_views.views.values().any(|&owner| owner == cell) {
            return Err("a mutable element list currently supports one live view; use a separate list for each view".into());
        }
        let lists: Vec<&List> = std::iter::once(&initial)
            .chain(
                self.list_views
                    .channels
                    .get(&cell)
                    .into_iter()
                    .flat_map(|ch| {
                        std::iter::once(&ch.initial.items)
                            .chain(ch.transitions.iter().map(|e| &e.to.items))
                    }),
            )
            .collect();
        let mut additions = OrdMap::new();
        let mut flow = OrdSet::new();
        for list in &lists {
            additions.extend(self.list_views.validate(cell, list)?);
            flow.extend(flow_ids(list, &self.reactive)?);
        }
        self.check_list_additions(cell, &additions, Some(&view.id))?;
        self.check_flow_positions(&flow)?;
        if !self.list_views.channels.contains_key(&cell) {
            self.set_list(cell, initial)?;
        }
        let mut channel = self
            .list_views
            .channels
            .get(&cell)
            .expect("registered list channel")
            .clone();
        channel.initial.ids = self.list_views.snapshot_ids(&channel.initial.items)?;
        for event in &mut channel.transitions {
            event.from.ids = self.list_views.snapshot_ids(&event.from.items)?;
            event.to.ids = self.list_views.snapshot_ids(&event.to.items)?;
        }
        self.list_views.channels.insert(cell, channel);
        self.commit_list_additions(cell, additions, flow);
        self.list_views.views.insert(view.id.clone(), cell);
        Ok(())
    }

    pub fn write_list(
        &mut self,
        cell: u64,
        start: Fraction,
        end: Fraction,
        items: List,
        easing: Easing,
    ) -> Result<(), String> {
        self.write_list_transition(cell, start, end, items, easing, (None, Default::default()))
    }

    pub fn write_list_edit(
        &mut self,
        cell: u64,
        start: Fraction,
        end: Fraction,
        edit: &crate::ListEditResult,
        easing: Easing,
    ) -> Result<(), String> {
        self.write_list_transition(
            cell,
            start,
            end,
            edit.output().clone(),
            easing,
            (Some(edit), Default::default()),
        )
    }

    pub fn write_list_in_window(
        &mut self,
        cell: u64,
        start: Fraction,
        duration: Fraction,
        items: List,
        easing: Easing,
        window: crate::math::temporal::Window,
    ) -> Result<(), String> {
        self.write_list_transition(
            cell,
            start,
            math::temporal::writer_end(start, duration)?,
            items,
            easing,
            (None, window),
        )
    }

    fn write_list_transition(
        &mut self,
        cell: u64,
        start: Fraction,
        end: Fraction,
        items: List,
        easing: Easing,
        (edit, window): (
            Option<&crate::ListEditResult>,
            crate::math::temporal::Window,
        ),
    ) -> Result<(), String> {
        let span = math::arithmetic("-", end, start)?;
        math::temporal::writer_end(start, span)?;
        let Some(interval) = window.interval(start, span)? else {
            return Ok(());
        };
        let (start, end, cycle) = (interval.start, interval.end, interval.cycle);
        if !math::finite(&start) || !math::finite(&end) || start < 0.into() || end < start {
            return Err("list edit requires finite nonnegative start and duration".into());
        }
        math::temporal::writer_end(start, math::arithmetic("-", end, start)?)?;
        if self.list_views.events >= MAX_LIST_EVENTS {
            return Err("retained list event limit exceeded".into());
        }
        let channel = self
            .list_views
            .channels
            .get(&cell)
            .ok_or("list is not registered as a timed list")?;
        if items.element_type != channel.initial.items.element_type {
            return Err("list edit cannot change its static element type".into());
        }
        if timeline_diff::has_cycle_conflict(&channel.transitions, start, cycle) {
            return Err("list already has a repeat forever writer; use a separate mutable list or join a finite task".into());
        }
        let mut transitions = channel.transitions.clone();
        let index = timeline_diff::slot(&transitions, start);
        if timeline_diff::overlaps_at(&transitions, index, start, end, cycle) {
            return Err("overlapping edits of the same list; sequence the edits or use separate mutable lists".into());
        }
        let from = if index > 0 {
            transitions[index - 1].to.clone()
        } else {
            channel.initial.clone()
        };
        let bound = self.list_views.views.values().any(|&owner| owner == cell);
        if let Some(edit) = edit
            && !same_snapshot(&from.items, edit.source())
        {
            return Err("list edit source differs from the state at its timeline start; schedule edits to the same list in chronological order".into());
        }
        let mut ids = from.ids.clone();
        let (changed_items, additions) = if bound {
            if let Some(edit) = edit {
                if let Some(Value::Element(el)) = edit.removed() {
                    for id in self.list_views.snapshot_ids(&List::typed(
                        Type::Element,
                        vec![Value::Element(el.clone())],
                    ))? {
                        ids.remove(&id);
                    }
                }
                let added = List::typed(Type::Element, edit.added().cloned().into_iter().collect());
                let additions = self.list_views.validate(cell, &added)?;
                for id in additions.keys() {
                    if ids.insert(id.clone()).is_some() {
                        return Err(format!("duplicate list element identity '{id}'"));
                    }
                }
                (added, additions)
            } else {
                let additions = self.list_views.validate(cell, &items)?;
                ids = additions.keys().cloned().collect();
                (items.clone(), additions)
            }
        } else {
            (List::typed(Type::Element, vec![]), OrdMap::new())
        };
        let flow = if bound {
            flow_ids(&changed_items, &self.reactive)?
        } else {
            OrdSet::new()
        };
        self.check_flow_positions(&flow)?;
        self.check_list_additions(cell, &additions, None)?;
        transitions.insert(
            index,
            Transition {
                cycle,
                interpolation: interval.interpolation,
                start,
                end,
                from,
                to: Snapshot {
                    ids,
                    items: items.clone(),
                },
                easing,
                operation: edit.map(|e| e.operation().clone()),
            },
        );
        let next_from = transitions[index].to.clone();
        if let Some(next) = transitions.get_mut(index + 1) {
            if next.operation.is_some() && !same_snapshot(&next.from.items, &items) {
                return Err("a future list edit depends on the previous state; schedule edits to the same list in chronological order".into());
            }
            next.from = next_from;
        }
        self.commit_list_additions(cell, additions, flow);
        self.list_views
            .channels
            .get_mut(&cell)
            .expect("validated list channel")
            .transitions = transitions;
        self.list_views.events += 1;
        self.duration = self.duration.max(end);
        Ok(())
    }

    pub fn sample_list(&self, cell: u64, time: Fraction) -> Result<Option<List>, String> {
        self.list_views.sample(cell, time)
    }
}
