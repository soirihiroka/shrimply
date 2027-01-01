use panko_core::Fraction;
use std::cell::RefCell;
use std::rc::Rc;

pub use crate::{
    ItemKey as SelectedItem, TrackGap as SelectedGap, TrackKey as SelectedTrack,
    TrackKind as SelectedItemKind,
};
use shrimply_project_document::project::{
    AudioItem, ItemAddress, ItemRef, Keyboard, KeyboardNote, Project, SequenceScopeId, Time,
    TrackAddress, TrackRef, TransitionSide,
};

pub type SharedSelectionState = Rc<RefCell<SelectionState>>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackAddressGap {
    pub track: TrackAddress,
    pub start: Time,
    pub end: Time,
}

/// Stable addresses survive document replacement, unlike track and item indices.
pub struct EditorSelection {
    roll: Option<PianoRoll>,
    items: Vec<ItemAddress>,
    focused_item: Option<ItemAddress>,
    tracks: Vec<TrackAddress>,
    focused_track: Option<TrackAddress>,
    gap: Option<TrackAddressGap>,
    active_scope: SequenceScopeId,
}

impl EditorSelection {
    pub fn capture(selection: &SharedSelectionState, project: &Project) -> Self {
        let gap = {
            let state = selection.borrow();
            state.data.gap_address.clone().or_else(|| {
                let gap = state.data.legacy_gap?;
                Some(TrackAddressGap {
                    track: track_address(project, gap.track)?,
                    start: gap.start,
                    end: gap.end,
                })
            })
        };
        Self {
            roll: piano_roll(selection),
            items: selected_item_addresses(selection, project),
            focused_item: focused_item_address(selection, project),
            tracks: selected_track_addresses(selection, project),
            focused_track: focused_track_address(selection, project),
            gap,
            active_scope: active_scope(selection),
        }
    }

    pub fn reconcile(mut self, project: &Project) -> Self {
        self.items.retain(|address| project.item(address).is_some());
        self.focused_item = self
            .focused_item
            .filter(|address| self.items.contains(address));
        self.tracks
            .retain(|address| project.track(address).is_some());
        self.focused_track = self
            .focused_track
            .filter(|address| self.tracks.contains(address));
        self.gap = self.gap.filter(|gap| project.track(&gap.track).is_some());
        if project.sequence_id_for_scope(&self.active_scope).is_none() {
            self.active_scope = SequenceScopeId::root();
        }
        self
    }

    pub fn restore(self, selection: &SharedSelectionState, project: &Project) {
        if !self.items.is_empty() {
            let roll = self
                .roll
                .and_then(|roll| roll.reconcile(project.audio_item(self.focused_item.as_ref()?)?));
            select_addresses(selection, project, self.items, self.focused_item, roll);
        } else if !self.tracks.is_empty() {
            set_selected_track_addresses(selection, project, self.tracks, self.focused_track);
        } else if let Some(gap) = self.gap {
            assert!(
                gap.start < gap.end,
                "selected gap must have positive duration"
            );
            assert!(project.track(&gap.track).is_some(), "gap track must exist");
            let scope = project
                .track_scope(&gap.track)
                .expect("gap track must have a valid sequence scope");
            let legacy_gap = track_key(project, &gap.track).map(|track| SelectedGap {
                track,
                start: gap.start,
                end: gap.end,
            });
            replace_selection(
                selection,
                SelectionData {
                    gap_address: Some(gap),
                    legacy_gap,
                    ..SelectionData::default()
                },
                Some(scope),
            );
        } else {
            set_selected_items(selection, Vec::new(), None);
            mutate_selection(selection, |state| {
                if state.active_scope == self.active_scope {
                    return false;
                }
                state.active_scope = self.active_scope;
                true
            });
        }
    }
}

#[derive(Clone, Default, PartialEq)]
struct SelectionData {
    roll: Option<PianoRoll>,
    item_addresses: Vec<ItemAddress>,
    focused_item_address: Option<ItemAddress>,
    // Compatibility for callers that still select root items by vector index.
    legacy_items: Vec<SelectedItem>,
    legacy_focused_item: Option<SelectedItem>,
    focused_transition: Option<TransitionSide>,
    track_addresses: Vec<TrackAddress>,
    focused_track_address: Option<TrackAddress>,
    legacy_tracks: Vec<SelectedTrack>,
    legacy_focused_track: Option<SelectedTrack>,
    gap_address: Option<TrackAddressGap>,
    legacy_gap: Option<SelectedGap>,
}

#[derive(Clone)]
pub struct SelectionState {
    data: SelectionData,
    active_scope: SequenceScopeId,
    listeners: Vec<SelectionListener>,
    performance_inspector: bool,
}

impl SelectionState {
    fn selection_changed(&mut self) -> Vec<SelectionListener> {
        self.performance_inspector = false;
        self.active_listeners()
    }

    fn active_listeners(&mut self) -> Vec<SelectionListener> {
        self.listeners.retain(SelectionListener::is_alive);
        self.listeners.clone()
    }
}

#[derive(Clone)]
struct SelectionListener {
    label: &'static str,
    callback: Rc<dyn Fn()>,
    alive: Option<Rc<dyn Fn() -> bool>>,
}

impl SelectionListener {
    fn is_alive(&self) -> bool {
        self.alive.as_ref().is_none_or(|alive| alive())
    }
}

/// Selection data for cancelling an interaction; subscriptions remain live.
pub struct SelectionSnapshot(SelectionState);

pub fn snapshot(state: &SharedSelectionState) -> SelectionSnapshot {
    let mut snapshot = state.borrow().clone();
    snapshot.listeners.clear();
    snapshot.performance_inspector = false;
    SelectionSnapshot(snapshot)
}

fn mutate_selection(
    state: &SharedSelectionState,
    update: impl FnOnce(&mut SelectionState) -> bool,
) {
    let listeners = {
        let mut state = state.borrow_mut();
        if !update(&mut state) {
            return;
        }
        state.selection_changed()
    };
    notify_listeners(listeners);
}

pub fn restore(state: &SharedSelectionState, snapshot: SelectionSnapshot) {
    mutate_selection(state, |state| {
        let listeners = std::mem::take(&mut state.listeners);
        *state = snapshot.0;
        state.listeners = listeners;
        true
    });
}

pub fn new() -> SharedSelectionState {
    Rc::new(RefCell::new(SelectionState {
        data: SelectionData::default(),
        active_scope: SequenceScopeId::root(),
        listeners: Vec::new(),
        performance_inspector: false,
    }))
}

pub fn connect_named(
    state: &SharedSelectionState,
    label: &'static str,
    listener: impl Fn() + 'static,
) {
    state.borrow_mut().listeners.push(SelectionListener {
        label,
        callback: Rc::new(listener),
        alive: None,
    });
}

pub fn connect_while_alive_named(
    state: &SharedSelectionState,
    label: &'static str,
    alive: impl Fn() -> bool + 'static,
    listener: impl Fn() + 'static,
) {
    state.borrow_mut().listeners.push(SelectionListener {
        label,
        callback: Rc::new(listener),
        alive: Some(Rc::new(alive)),
    });
}

pub fn performance_inspector(state: &SharedSelectionState) -> bool {
    state.borrow().performance_inspector
}

pub fn toggle_performance_inspector(state: &SharedSelectionState) -> bool {
    let visible = !performance_inspector(state);
    set_performance_inspector(state, visible);
    visible
}

pub fn set_performance_inspector(state: &SharedSelectionState, visible: bool) {
    let listeners = {
        let mut state = state.borrow_mut();
        if state.performance_inspector == visible {
            return;
        }
        state.performance_inspector = visible;
        state.active_listeners()
    };
    notify_listeners(listeners);
}

pub fn focused_item(state: &SharedSelectionState) -> Option<SelectedItem> {
    state.borrow().data.legacy_focused_item
}

pub fn selected_items(state: &SharedSelectionState) -> Vec<SelectedItem> {
    state.borrow().data.legacy_items.clone()
}

pub fn has_selected_items(state: &SharedSelectionState) -> bool {
    let state = state.borrow();
    !state.data.item_addresses.is_empty() || !state.data.legacy_items.is_empty()
}

pub fn focused_nested_item(state: &SharedSelectionState) -> Option<ItemAddress> {
    state
        .borrow()
        .data
        .focused_item_address
        .clone()
        .filter(|item| !item.is_root())
}

pub fn selected_nested_items(state: &SharedSelectionState) -> Vec<ItemAddress> {
    state
        .borrow()
        .data
        .item_addresses
        .iter()
        .filter(|item| !item.is_root())
        .cloned()
        .collect()
}

pub fn active_scope(state: &SharedSelectionState) -> SequenceScopeId {
    state.borrow().active_scope.clone()
}

pub fn selected_item_addresses(
    state: &SharedSelectionState,
    project: &Project,
) -> Vec<ItemAddress> {
    let state = state.borrow();
    let data = &state.data;
    if !data.item_addresses.is_empty() {
        return data.item_addresses.clone();
    }
    data.legacy_items
        .iter()
        .filter_map(|key| item_address(project, *key))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PianoRoll {
    pub clip: uuid::Uuid,
    pub notes: Rc<std::collections::BTreeSet<uuid::Uuid>>,
}

impl PianoRoll {
    pub fn reconcile(mut self, item: &AudioItem) -> Option<Self> {
        let shrimply_project_document::project::AudioSource::Keyboard(k) = &item.source else {
            return None;
        };
        if self.clip != item.id {
            return None;
        }
        if !self.notes.is_empty() {
            self.notes = Rc::new(
                NoteWindow::new(item, k)
                    .notes(k)
                    .map(|n| n.id)
                    .filter(|id| self.notes.contains(id))
                    .collect(),
            );
        }
        Some(self)
    }
}

/// Trimming a keyboard clip keeps its source notes. Only notes overlapping the
/// clip can be selected, including notes crossing either trim boundary.
pub struct NoteWindow {
    pub rate: Fraction,
    pub first: u32,
    pub end: u32,
}

impl NoteWindow {
    pub fn new(item: &AudioItem, k: &Keyboard) -> Self {
        let rate = Fraction::new(u64::from(k.bpm.max(1)) * u64::from(Keyboard::TICKS), 60u64);
        let first = item.time_offset.as_frame(rate).min(u64::from(u32::MAX - 1)) as u32;
        let end = item
            .end
            .saturating_sub(item.start)
            .saturating_add(item.time_offset)
            .as_frame_ceil(rate)
            .clamp(u64::from(first) + 1, u32::MAX.into()) as u32;
        Self { rate, first, end }
    }

    pub fn notes<'a>(&self, k: &'a Keyboard) -> impl DoubleEndedIterator<Item = &'a KeyboardNote> {
        k.notes.iter().filter(|n| {
            crate::edit::time_ranges_collide(
                self.first,
                self.end,
                n.start,
                n.start.saturating_add(n.length),
            )
        })
    }
}

pub fn piano_roll(state: &SharedSelectionState) -> Option<PianoRoll> {
    state.borrow().data.roll.clone()
}
pub fn set_piano_roll(state: &SharedSelectionState, value: Option<PianoRoll>) {
    mutate_selection(state, |s| {
        if s.data.roll == value {
            return false;
        }
        s.data.roll = value;
        true
    });
}

pub fn focused_item_address(
    state: &SharedSelectionState,
    project: &Project,
) -> Option<ItemAddress> {
    let state = state.borrow();
    let data = &state.data;
    data.focused_item_address
        .clone()
        .or_else(|| item_address(project, data.legacy_focused_item?))
}

pub fn focused_video_address(
    state: &SharedSelectionState,
    project: &Project,
) -> Option<ItemAddress> {
    focused_item_address(state, project).filter(|a| matches!(a, ItemAddress::Video { .. }))
}

pub fn focused_transition_address(
    state: &SharedSelectionState,
    project: &Project,
) -> Option<(ItemAddress, TransitionSide)> {
    let side = state.borrow().data.focused_transition?;
    Some((focused_item_address(state, project)?, side))
}

pub fn set_focused_transition(state: &SharedSelectionState, side: TransitionSide) {
    mutate_selection(state, |state| {
        if (state.data.legacy_focused_item.is_none() && state.data.focused_item_address.is_none())
            || state.data.focused_transition == Some(side)
        {
            return false;
        }
        state.data.focused_transition = Some(side);
        true
    });
}

pub fn clear_focused_transition(state: &SharedSelectionState) {
    mutate_selection(state, |state| {
        state.data.focused_transition.take().is_some()
    });
}

pub fn focused_track(state: &SharedSelectionState) -> Option<SelectedTrack> {
    state.borrow().data.legacy_focused_track
}

pub fn selected_tracks(state: &SharedSelectionState) -> Vec<SelectedTrack> {
    state.borrow().data.legacy_tracks.clone()
}

pub fn selected_gap(state: &SharedSelectionState) -> Option<SelectedGap> {
    state.borrow().data.legacy_gap
}

pub fn focused_track_address(
    state: &SharedSelectionState,
    project: &Project,
) -> Option<TrackAddress> {
    let state = state.borrow();
    let data = &state.data;
    data.focused_track_address
        .clone()
        .or_else(|| track_address(project, data.legacy_focused_track?))
}

pub fn selected_track_addresses(
    state: &SharedSelectionState,
    project: &Project,
) -> Vec<TrackAddress> {
    let state = state.borrow();
    let data = &state.data;
    if !data.track_addresses.is_empty() {
        return data.track_addresses.clone();
    }
    data.legacy_tracks
        .iter()
        .filter_map(|track| track_address(project, *track))
        .collect()
}

fn replace_selection(
    state: &SharedSelectionState,
    next: SelectionData,
    scope: Option<SequenceScopeId>,
) {
    mutate_selection(state, |state| {
        if state.data == next {
            return false;
        }
        if let Some(scope) = scope {
            state.active_scope = scope;
        }
        state.data = next;
        true
    });
}

fn single_scope<T>(
    items: &[T],
    label: &str,
    mut scope_of: impl FnMut(&T) -> SequenceScopeId,
) -> Option<SequenceScopeId> {
    let mut scopes = items.iter().map(&mut scope_of);
    let first = scopes.next()?;
    assert!(
        scopes.all(|scope| scope == first),
        "{label} selection cannot span sequence scopes"
    );
    Some(first)
}

pub fn set_selected_items(
    state: &SharedSelectionState,
    selected_items: Vec<SelectedItem>,
    focused_item: Option<SelectedItem>,
) {
    assert!(
        focused_item.is_none_or(|focused| selected_items.contains(&focused)),
        "focused item must be selected"
    );
    let scope = (!selected_items.is_empty()).then(SequenceScopeId::root);
    replace_selection(
        state,
        SelectionData {
            legacy_items: selected_items,
            legacy_focused_item: focused_item,
            ..SelectionData::default()
        },
        scope,
    );
}

pub fn set_selected_nested_items(
    state: &SharedSelectionState,
    selected_items: Vec<ItemAddress>,
    focused_item: Option<ItemAddress>,
) {
    assert!(
        selected_items.iter().all(|item| !item.is_root()),
        "nested selection cannot contain root items"
    );
    assert!(
        focused_item
            .as_ref()
            .is_none_or(|focused| selected_items.contains(focused)),
        "focused nested item must be selected"
    );
    replace_selection(
        state,
        SelectionData {
            item_addresses: selected_items,
            focused_item_address: focused_item,
            ..SelectionData::default()
        },
        None,
    );
}

pub fn select_item_address(state: &SharedSelectionState, project: &Project, item: ItemAddress) {
    set_selected_item_addresses(state, project, vec![item.clone()], Some(item));
}

pub fn set_selected_item_addresses(
    state: &SharedSelectionState,
    project: &Project,
    selected_items: Vec<ItemAddress>,
    focused_item: Option<ItemAddress>,
) {
    select_addresses(state, project, selected_items, focused_item, None);
}
fn select_addresses(
    state: &SharedSelectionState,
    project: &Project,
    selected_items: Vec<ItemAddress>,
    focused_item: Option<ItemAddress>,
    roll: Option<PianoRoll>,
) {
    assert!(
        focused_item
            .as_ref()
            .is_none_or(|focused| selected_items.contains(focused)),
        "focused item must be selected"
    );
    let scope = single_scope(&selected_items, "item", |item| {
        assert!(project.item(item).is_some(), "selected item must exist");
        project
            .item_scope(item)
            .expect("selected item must have a valid sequence scope")
    });
    let legacy_items = selected_items
        .iter()
        .map(|item| item_key(project, item))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    let legacy_focused_item = focused_item
        .as_ref()
        .and_then(|item| item_key(project, item));
    replace_selection(
        state,
        SelectionData {
            roll,
            item_addresses: selected_items,
            focused_item_address: focused_item,
            legacy_items,
            legacy_focused_item,
            ..SelectionData::default()
        },
        scope,
    );
}

pub fn set_selected_tracks(
    state: &SharedSelectionState,
    selected_tracks: Vec<SelectedTrack>,
    focused_track: Option<SelectedTrack>,
) {
    assert!(
        focused_track.is_none_or(|focused| selected_tracks.contains(&focused)),
        "focused track must be selected"
    );
    let scope = (!selected_tracks.is_empty()).then(SequenceScopeId::root);
    replace_selection(
        state,
        SelectionData {
            legacy_tracks: selected_tracks,
            legacy_focused_track: focused_track,
            ..SelectionData::default()
        },
        scope,
    );
}

pub fn set_selected_track_addresses(
    state: &SharedSelectionState,
    project: &Project,
    selected_tracks: Vec<TrackAddress>,
    focused_track: Option<TrackAddress>,
) {
    assert!(
        focused_track
            .as_ref()
            .is_none_or(|focused| selected_tracks.contains(focused)),
        "focused track must be selected"
    );
    let scope = single_scope(&selected_tracks, "track", |track| {
        assert!(project.track(track).is_some(), "selected track must exist");
        project
            .track_scope(track)
            .expect("selected track must have a valid sequence scope")
    });
    let legacy_tracks = selected_tracks
        .iter()
        .map(|track| track_key(project, track))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    let legacy_focused_track = focused_track
        .as_ref()
        .and_then(|track| track_key(project, track));
    replace_selection(
        state,
        SelectionData {
            track_addresses: selected_tracks,
            focused_track_address: focused_track,
            legacy_tracks,
            legacy_focused_track,
            ..SelectionData::default()
        },
        scope,
    );
}

pub fn set_selected_gap(state: &SharedSelectionState, selected_gap: Option<SelectedGap>) {
    assert!(
        selected_gap.is_none_or(|gap| gap.start < gap.end),
        "selected gap must have positive duration"
    );
    let scope = selected_gap.is_some().then(SequenceScopeId::root);
    replace_selection(
        state,
        SelectionData {
            legacy_gap: selected_gap,
            ..SelectionData::default()
        },
        scope,
    );
}

fn notify_listeners(listeners: Vec<SelectionListener>) {
    for listener in listeners.into_iter().filter(SelectionListener::is_alive) {
        shrimply_process_reporting::crash::set_context(format!(
            "selection listener begin {}",
            listener.label
        ));
        (listener.callback)();
        shrimply_process_reporting::crash::set_context(format!(
            "selection listener end {}",
            listener.label
        ));
    }
}

pub fn root_item(project: &Project, key: SelectedItem) -> Option<(ItemAddress, ItemRef<'_>)> {
    let (address, track) = root_track(
        project,
        SelectedTrack {
            kind: key.kind,
            track_index: key.track_index,
        },
    )?;
    let item = match track {
        TrackRef::Comment(t) => ItemRef::Comment(t.items.get(key.item_index)?),
        TrackRef::Caption(t) => ItemRef::Caption(t.items.get(key.item_index)?),
        TrackRef::Video(t) => ItemRef::Video(t.items.get(key.item_index)?),
        TrackRef::Audio(t) => ItemRef::Audio(t.items.get(key.item_index)?),
    };
    Some((address.item(item.id()), item))
}

pub fn item_address(project: &Project, key: SelectedItem) -> Option<ItemAddress> {
    Some(root_item(project, key)?.0)
}

pub fn item_key(project: &Project, address: &ItemAddress) -> Option<SelectedItem> {
    if !address.is_root() {
        return None;
    }
    let kind = address.kind();
    let track_index = project.root_track_index(kind, address.track_id())?;
    let (_, track) = root_track(project, SelectedTrack { kind, track_index })?;
    let item_index = track
        .items()
        .position(|item| item.id() == address.item_id())?;
    Some(SelectedItem {
        kind,
        track_index,
        item_index,
    })
}

pub fn root_track(project: &Project, key: SelectedTrack) -> Option<(TrackAddress, TrackRef<'_>)> {
    let index = key.track_index;
    Some(match key.kind {
        SelectedItemKind::Comment => {
            let t = project.comment_tracks.get(index)?;
            (
                TrackAddress::Comment { track_id: t.id },
                TrackRef::Comment(t),
            )
        }
        SelectedItemKind::Caption => {
            let t = project.caption_tracks.get(index)?;
            (
                TrackAddress::Caption { track_id: t.id },
                TrackRef::Caption(t),
            )
        }
        SelectedItemKind::Video => {
            let t = project.video_tracks.get(index)?;
            (
                TrackAddress::Video {
                    sequence_path: Vec::new(),
                    track_id: t.id,
                },
                TrackRef::Video(t),
            )
        }
        SelectedItemKind::Audio => {
            let t = project.audio_tracks.get(index)?;
            (
                TrackAddress::Audio {
                    sequence_path: Vec::new(),
                    track_id: t.id,
                },
                TrackRef::Audio(t),
            )
        }
    })
}

pub fn track_address(project: &Project, key: SelectedTrack) -> Option<TrackAddress> {
    Some(root_track(project, key)?.0)
}

pub fn track_key(project: &Project, address: &TrackAddress) -> Option<SelectedTrack> {
    if !address.is_root() {
        return None;
    }
    let kind = address.kind();
    let track_index = project.root_track_index(kind, address.track_id())?;
    Some(SelectedTrack { kind, track_index })
}
