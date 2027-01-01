use super::*;
use crate::edit::time_ranges_collide;
use nori::input::PointerDrag;
use project::{AudioSource, ItemAddress, Keyboard, KeyboardNote, KeyboardSound};
use selection_state::{NoteWindow, PianoRoll};
use std::{collections::BTreeMap, ops::Range};
use uuid::Uuid;

pub(super) const KEYS: f32 = 132.;
const BLACK_KEY: f32 = KEYS * 2. / 3.;
fn is_black(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

const HEADER: f32 = crate::metrics::RULER_HEIGHT as f32;
pub(super) const ROW: f32 = 19.;
const BEAT: u32 = Keyboard::TICKS;
const STEP: u32 = Keyboard::GRID;

#[derive(Default)]
pub(super) struct View {
    parent: Option<TimelineViewState>,
    drag: Option<Drag>,
    envelope: Option<EnvelopeDrag>,
    pressed: Option<u8>,
    held: [u64; 2],
    sound: Option<KeyboardSound>,
    #[cfg(not(target_arch = "wasm32"))]
    player: Option<audio::audition::Audition>,
    #[cfg(not(target_arch = "wasm32"))]
    take: Option<Recording>,
}
#[cfg(not(target_arch = "wasm32"))]
struct Recording {
    address: ItemAddress,
    clip: Uuid,
    origin: std::time::Instant,
    start: Time,
    synced: bool,
}
enum NotePart {
    Body,
    Resize(ItemEdge),
    Envelope(ItemEdge),
}

struct EnvelopeDrag {
    id: Uuid,
    edge: ItemEdge,
    initial: u16,
    ms: u16,
}

struct Drag {
    note: KeyboardNote,
    edge: Option<ItemEdge>,
    ticks: i64,
    semitones: i16,
    mode: DragCollisionMode,
    stationary: Lanes,
    gap: i64,
    collisions: Vec<(u8, u32, u32)>,
    magnet: crate::snapping::SnapRepo,
}
type Lanes = BTreeMap<u8, Vec<Range<u32>>>;

fn note_span(n: &KeyboardNote) -> Range<u32> {
    n.start..n.start.saturating_add(n.length)
}

fn stationary_lanes(k: &Keyboard, roll: &PianoRoll) -> Lanes {
    let mut lanes = Lanes::new();
    for n in k.notes.iter().filter(|n| !roll.notes.contains(&n.id)) {
        lanes.entry(n.pitch).or_default().push(note_span(n));
    }
    lanes
}

fn resize_gap(k: &Keyboard, roll: &PianoRoll) -> i64 {
    let mut spans: Vec<_> = k
        .notes
        .iter()
        .filter(|n| roll.notes.contains(&n.id))
        .map(|n| (n.pitch, n.start, note_span(n).end))
        .collect();
    spans.sort_unstable();
    spans
        .windows(2)
        .filter(|pair| pair[0].0 == pair[1].0)
        .map(|pair| i64::from(pair[1].1.saturating_sub(pair[0].2)))
        .min()
        .unwrap_or(i64::MAX)
}

fn collisions(lanes: &Lanes, n: &KeyboardNote) -> impl Iterator<Item = (u8, u32, u32)> {
    let cut = note_span(n);
    let pitch = n.pitch;
    lanes
        .get(&pitch)
        .into_iter()
        .flatten()
        .filter(move |range| time_ranges_collide(cut.start, cut.end, range.start, range.end))
        .map(move |range| (pitch, range.start.max(cut.start), range.end.min(cut.end)))
}

fn resolve_notes(k: &mut Keyboard, roll: &PianoRoll, mode: DragCollisionMode) -> DragPreviewStatus {
    if roll.notes.is_empty() || roll.notes.len() == k.notes.len() {
        return DragPreviewStatus::Clear;
    }
    let lanes = stationary_lanes(k, roll);
    let mut cuts = Vec::new();
    for n in k.notes.iter().filter(|n| roll.notes.contains(&n.id)) {
        if collisions(&lanes, n).next().is_some() {
            match mode {
                DragCollisionMode::Block => return DragPreviewStatus::Blocked,
                DragCollisionMode::NewTrack => return DragPreviewStatus::NewTrack,
                DragCollisionMode::Overwrite => cuts.push((n.pitch, note_span(n))),
            }
        }
    }
    for (pitch, cut) in cuts {
        overwrite_segments(
            &mut k.notes,
            cut,
            |n| (n.pitch == pitch && !roll.notes.contains(&n.id)).then(|| note_span(n)),
            |n, start| {
                n.length -= start - n.start;
                n.start = start;
            },
            |n, end| n.length = end - n.start,
            |n| n.id = Uuid::new_v4(),
        );
    }
    DragPreviewStatus::Clear
}

impl Drag {
    fn apply(&self, n: &mut KeyboardNote) {
        if self.edge != Some(ItemEdge::End) {
            n.start = (i64::from(n.start) + self.ticks) as u32;
        }
        match self.edge {
            Some(ItemEdge::Start) => n.length = (i64::from(n.length) - self.ticks) as u32,
            Some(ItemEdge::End) => n.length = (i64::from(n.length) + self.ticks) as u32,
            None => n.pitch = (i16::from(n.pitch) + self.semitones) as u8,
        }
    }
}
struct Grid {
    drums: bool,
    ticks: NoteWindow,
    scroll_y: f32,
    left: f32,
    scale: f32,
    ms_per_pixel: f32,
}
impl Grid {
    fn new(view: TimelineViewState, item: &AudioItem, k: &Keyboard) -> Self {
        let tick = k.time(1).as_secs_f64();
        let scale = (tick / view.seconds_per_pixel) as f32;
        let left = ((item.time_offset.as_secs_f64() + view.scroll_seconds) / tick) as f32;
        Self {
            drums: k.sound == KeyboardSound::Drums,
            ticks: NoteWindow::new(item, k),
            scroll_y: view.scroll_y as f32,
            left,
            scale,
            ms_per_pixel: view.seconds_per_pixel as f32 * 1000.,
        }
    }
    fn step(&self) -> u32 {
        if STEP as f32 * self.scale > 6. {
            STEP
        } else {
            BEAT
        }
    }
    fn place(
        &self,
        magnet: &mut crate::snapping::SnapRepo,
        k: &Keyboard,
        tick: u32,
        radius: Option<u32>,
        length: Option<u32>,
    ) -> u32 {
        let Some(px) = radius else { return tick };
        let mut offsets = vec![Time::ZERO];
        if let Some(length) = length {
            offsets.push(k.time(length));
        }
        magnet.update_query(shrimply_timeline_snap::SnapQuery {
            candidates: Vec::new(),
            offsets,
            distance: Some(k.time((px as f32 / self.scale).floor() as u32)),
            dynamic_time: None,
        });
        magnet.snap(k.time(tick)).map_or(tick, |t| {
            t.as_frame(self.ticks.rate).min(u64::from(u32::MAX)) as u32
        })
    }
    fn x(&self, tick: u32) -> f32 {
        KEYS + (tick as f32 - self.left) * self.scale
    }
    fn y(&self, pitch: u8) -> f32 {
        HEADER + f32::from(127 - pitch) * ROW - self.scroll_y
    }
    fn pitch(&self, p: Vec2) -> u8 {
        let pitch =
            (127 - ((p.y - HEADER + self.scroll_y) / ROW).floor() as i32).clamp(0, 127) as u8;
        // Beyond the tip of a black key the surrounding white keys meet midway.
        if !self.drums && (BLACK_KEY..KEYS).contains(&p.x) && is_black(pitch) {
            if p.y < self.y(pitch) + ROW / 2. {
                pitch + 1
            } else {
                pitch - 1
            }
        } else {
            pitch
        }
    }
    fn tick(&self, x: f32) -> f32 {
        self.left + (x - KEYS) / self.scale
    }
    fn hit<'a>(&self, k: &'a Keyboard, p: Vec2) -> Option<(&'a KeyboardNote, NotePart)> {
        if p.x < self.x(self.ticks.first) || p.x > self.x(self.ticks.end) {
            return None;
        }
        let pitch = self.pitch(p);
        let mut boundary = None;
        for n in self.ticks.notes(k).rev().filter(|n| n.pitch == pitch) {
            let start = self.x(n.start);
            let end = self.x(n.start.saturating_add(n.length));
            if !(start..=end).contains(&p.x) {
                continue;
            }
            // Keep the lower edges available for trimming, even on short notes.
            let top = p.y - self.y(pitch) <= TRANSITION_HANDLE_RADIUS as f32;
            let width = if top {
                TRANSITION_HANDLE_RADIUS
            } else {
                ITEM_RESIZE_HANDLE_WIDTH.min(f64::from((end - start - 1.).max(0.)) / 3.)
            };
            let part = match resize_edge_at(start.into(), end.into(), p.x.into(), width) {
                Some((edge, _)) if top => NotePart::Envelope(edge),
                Some((edge, _)) => NotePart::Resize(edge),
                None => NotePart::Body,
            };
            if p.x == end {
                boundary = Some((n, part));
            } else {
                return Some((n, part));
            }
        }
        boundary
    }
}

impl View {
    pub(super) fn cancel_drag(&mut self) {
        self.drag = None;
        self.envelope = None;
        self.audition(None);
    }
    fn audition(&mut self, pitch: Option<u8>) {
        if self.pressed == pitch {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(player) = &self.player {
            if let Some(old) = self.pressed {
                player.key(old, 0, true, None);
            }
            if let Some(key) = pitch {
                player.key(key, 100, true, self.drag.as_ref().map(|d| &d.note));
            }
        }
        self.pressed = pitch;
    }
}
impl Scene {
    pub fn in_roll(&self) -> bool {
        selection_state::piano_roll(&self.selection).is_some()
    }
    pub fn roll_title<'a>(&self, project: &'a Project) -> Option<&'a str> {
        self.roll_item(project)
            .map(|(_, keyboard, _)| keyboard.title())
    }
    pub fn leave_roll(&mut self) -> bool {
        if !self.in_roll() && self.roll.parent.is_none() {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.recording_notes() {
            self.finish_notes()
        }
        self.pointer_cancelled();
        if let Some(parent) = self.roll.parent.take() {
            self.view = parent;
        }
        self.scroll = Default::default();
        self.roll = View::default();
        selection_state::set_piano_roll(&self.selection, None);
        true
    }
    pub(super) fn roll_item<'a>(
        &self,
        project: &'a Project,
    ) -> Option<(&'a AudioItem, &'a Keyboard, PianoRoll)> {
        let roll = selection_state::piano_roll(&self.selection)?;
        let address = selection_state::focused_item_address(&self.selection, project)?;
        let item = project.audio_item(&address)?;
        let AudioSource::Keyboard(k) = &item.source else {
            return None;
        };
        (item.id == roll.clip).then_some((item, k, roll))
    }
    pub(super) fn open_roll(&mut self, address: ItemAddress) {
        self.pointer_cancelled();
        let project = self.project.borrow();
        let Some(item) = project.audio_item(&address) else {
            return;
        };
        let AudioSource::Keyboard(k) = &item.source else {
            return;
        };
        let pitch = NoteWindow::new(item, k)
            .notes(k)
            .next()
            .map_or(60, |n| n.pitch);
        self.roll = View {
            parent: Some(self.view),
            ..Default::default()
        };
        self.scroll = Default::default();
        self.view = TimelineViewState {
            fixed_label_width: Some(KEYS.into()),
            scroll_y: f64::from(
                (127. - f32::from(pitch) + 0.5) * ROW - (self.viewport.height() - HEADER) / 2.,
            ),
            ..Default::default()
        };
        selection_state::select_item_address(&self.selection, &project, address);
        selection_state::set_piano_roll(
            &self.selection,
            Some(PianoRoll {
                clip: item.id,
                notes: Default::default(),
            }),
        );
        let current = playback_state::current_time(&self.player);
        let start = item.start;
        let seek = current < start || current >= item.end;
        drop(project);
        if seek {
            playback_state::seek_time(&self.player, start);
        }
        self.poll_roll();
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn recording_notes(&self) -> bool {
        self.roll.take.is_some()
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn record_notes(&mut self) -> Result<(), String> {
        if self.recording_notes() {
            self.finish_notes();
            return Ok(());
        }
        let player = self
            .roll
            .player
            .as_ref()
            .ok_or("Keyboard input unavailable")?;
        let (start, address, clip) = {
            let p = self.project.borrow();
            let (item, _, _) = self.roll_item(&p).ok_or("Keyboard clip unavailable")?;
            let pos = playback_state::current_time(&self.player);
            (
                pos.max(item.start),
                selection_state::focused_item_address(&self.selection, &p)
                    .ok_or("No clip selected")?,
                item.id,
            )
        };
        playback_state::set_playing(&self.player, false);
        crate::recording::ensure_duration(&self.player, start);
        playback_state::seek_time(&self.player, start);
        playback_state::set_playing(&self.player, true);
        self.roll.take = Some(Recording {
            origin: std::time::Instant::now(),
            start,
            address,
            clip,
            synced: false,
        });
        player.record();
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn finish_notes(&mut self) {
        let Some(Recording {
            origin,
            start,
            address,
            clip,
            ..
        }) = self.roll.take.take()
        else {
            return;
        };
        playback_state::set_playing(&self.player, false);
        let duration = self.project.borrow().duration();
        playback_state::set_duration(&self.player, duration);
        let Some(player) = &self.roll.player else {
            return;
        };
        let recorded = player.finish();
        if recorded.is_empty() {
            return;
        }
        let now = std::time::Instant::now();
        let p = self.project.borrow();
        let Some(item) = p.audio_item(&address).filter(|item| item.id == clip) else {
            self.pending_errors
                .push_back("Recording destination was removed".to_owned());
            return;
        };
        let AudioSource::Keyboard(k) = &item.source else {
            return;
        };
        let ticks = NoteWindow::new(item, k);
        let tick = |instant: std::time::Instant| {
            start
                .saturating_sub(item.start)
                .saturating_add(item.time_offset)
                .saturating_add(Time::from_duration(
                    instant.saturating_duration_since(origin),
                ))
                .saturating_sub(Time::from_duration(
                    origin.saturating_duration_since(instant),
                ))
                .as_frame(ticks.rate)
                .clamp(u64::from(ticks.first), u64::from(u32::MAX)) as u32
        };
        let notes: Vec<_> = recorded
            .into_iter()
            .filter_map(|n| {
                let at = tick(n.start);
                if at == u32::MAX {
                    return None;
                }
                let length = tick(n.end.unwrap_or(now)).saturating_sub(at).max(1);
                Some(KeyboardNote {
                    start: at,
                    length,
                    ..n.note
                })
            })
            .collect();
        drop(p);
        if !notes.is_empty() {
            // Preserve the performance when Block forbids recording over existing notes.
            let mode = match self.app_settings.tools.get().drag_collision {
                DragCollisionMode::Block => DragCollisionMode::NewTrack,
                mode => mode,
            };
            self.modify_notes(
                address,
                PianoRoll {
                    clip,
                    notes: Rc::new(notes.iter().map(|n| n.id).collect()),
                },
                Some(mode),
                move |k, _| {
                    k.notes.extend(notes);
                    true
                },
            );
        }
    }
    pub(super) fn poll_roll(&mut self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(take) = &mut self.roll.take {
            let state = playback_state::snapshot(&self.player);
            if !take.synced {
                let now = std::time::Instant::now();
                if let Some(position) = playback_state::playback_clock(&self.player, now) {
                    take.origin = now;
                    take.start = position;
                    take.synced = true;
                }
            }
            if !state.playing
                || state.scrubbing
                || state.playback_speed != 1.into()
                || selection_state::piano_roll(&self.selection).is_none_or(|v| v.clip != take.clip)
            {
                self.finish_notes()
            } else {
                crate::recording::ensure_duration(&self.player, state.position);
            }
        }
        if !self.in_roll() && self.roll.sound.is_none() {
            return false;
        }
        let sound = {
            let p = self.project.borrow();
            self.roll_item(&p).map(|(_, k, _)| k.sound)
        };
        let Some(sound) = sound else {
            self.leave_roll();
            return true;
        };
        if self.roll.sound != Some(sound) {
            self.roll.sound = Some(sound);
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(player) = &self.roll.player {
                player.sound(sound);
            } else {
                match audio::audition::Audition::open(sound, self.wake.clone()) {
                    Ok(player) => self.roll.player = Some(player),
                    Err(e) => self.pending_errors.push_back(e),
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(player) = &self.roll.player {
            let held = player.held();
            if held != self.roll.held {
                self.roll.held = held;
                self.media_refresh.redraw.set(true);
                return true;
            }
        }
        false
    }
    pub(super) fn paste_notes(
        &mut self,
        notes: &[KeyboardNote],
        position: Option<Time>,
    ) -> Result<(), String> {
        let Some(first) = notes.iter().map(|n| n.start).min() else {
            return Ok(());
        };
        let project = self.project.borrow();
        let (item, k, _) = self
            .roll_item(&project)
            .ok_or("Keyboard clip unavailable")?;
        let ticks = NoteWindow::new(item, k);
        let start = if let Some(t) = position {
            t.saturating_sub(item.start)
                .saturating_add(item.time_offset)
                .as_frame(ticks.rate)
                .min(u64::from(u32::MAX)) as u32
        } else {
            notes
                .iter()
                .map(|n| n.start.saturating_add(n.length))
                .max()
                .unwrap()
        };
        if notes.iter().any(|n| {
            start
                .checked_add(n.start - first)
                .and_then(|at| at.checked_add(n.length))
                .is_none()
        }) {
            return Err("No room in the keyboard clip at this position".into());
        }
        drop(project);
        self.edit_notes(
            Some(self.app_settings.tools.get().drag_collision),
            |k, roll| {
                let mut ids = std::collections::BTreeSet::new();
                for n in notes {
                    let id = Uuid::new_v4();
                    let at = start + (n.start - first);
                    ids.insert(id);
                    k.notes.push(KeyboardNote {
                        id,
                        start: at,
                        ..n.clone()
                    });
                }
                roll.notes = Rc::new(ids);
                true
            },
        );
        Ok(())
    }

    pub(super) fn roll_command(
        &mut self,
        action: TimelineCommand,
    ) -> Result<Option<ContextMenuRequest>, String> {
        use ContextMenuAction as Clip;
        use TimelineCommand as Cmd;
        use context_edits::ClipboardContent;
        let project = self.project.borrow();
        let Some((item, k, mut roll)) = self.roll_item(&project) else {
            return Ok(None);
        };
        let ticks = NoteWindow::new(item, k);
        let selected = || ticks.notes(k).filter(|n| roll.notes.contains(&n.id));
        match action {
            Cmd::Context(Clip::Copy | Clip::Cut) | Cmd::Duplicate => {
                let notes: Box<[_]> = selected().cloned().collect();
                if notes.is_empty() {
                    return Ok(None);
                }
                drop(project);
                if action == Cmd::Duplicate {
                    self.paste_notes(&notes, None)?;
                    return Ok(None);
                }
                self.clipboard = Some(Rc::new(ClipboardContent::Notes(notes)));
                if action == Cmd::Context(Clip::Cut) {
                    self.delete_notes();
                }
                return Ok(Some(ContextMenuRequest::SetTimelineClipboardMarker));
            }
            Cmd::Context(Clip::Paste) => return Ok(Some(ContextMenuRequest::PasteFromClipboard)),
            Cmd::SelectAll | Cmd::SelectForward | Cmd::Deselect => {
                let now = playback_state::current_time(&self.player)
                    .saturating_sub(item.start)
                    .saturating_add(item.time_offset);
                roll.notes = Rc::new(
                    ticks
                        .notes(k)
                        .filter(|n| {
                            action == Cmd::SelectAll
                                || action == Cmd::SelectForward && k.time(n.start) >= now
                        })
                        .map(|n| n.id)
                        .collect(),
                );
                selection_state::set_piano_roll(&self.selection, Some(roll));
            }
            Cmd::Delete | Cmd::RippleCut => {
                drop(project);
                self.delete_notes();
            }
            Cmd::ClipStart | Cmd::ClipEnd | Cmd::NextEdit | Cmd::PreviousEdit => {
                let current = playback_state::current_time(&self.player);
                let at = |tick| {
                    item.start
                        .saturating_add(k.time(tick).saturating_sub(item.time_offset))
                        .min(item.end)
                };
                let edges = || {
                    ticks
                        .notes(k)
                        .flat_map(|n| [at(n.start), at(n.start.saturating_add(n.length))])
                };
                let next = match action {
                    Cmd::ClipStart => selected().map(|n| at(n.start)).min().unwrap_or(item.start),
                    Cmd::ClipEnd => selected()
                        .map(|n| at(n.start.saturating_add(n.length)))
                        .max()
                        .unwrap_or(item.end),
                    Cmd::NextEdit => edges().filter(|&t| t > current).min().unwrap_or(item.end),
                    _ => edges().filter(|&t| t < current).max().unwrap_or(item.start),
                };
                drop(project);
                playback_state::seek_time(&self.player, next);
            }
            _ => return Err("This timeline action requires the parent sequence".into()),
        }
        Ok(None)
    }

    fn delete_notes(&mut self) {
        self.edit_notes(None, |k, roll| {
            let len = k.notes.len();
            k.notes.retain(|n| !roll.notes.contains(&n.id));
            roll.notes = Default::default();
            k.notes.len() != len
        });
    }

    fn edit_notes(
        &mut self,
        mode: Option<DragCollisionMode>,
        edit: impl FnOnce(&mut Keyboard, &mut PianoRoll) -> bool,
    ) {
        let project = self.project.borrow();
        let Some(address) = selection_state::focused_item_address(&self.selection, &project) else {
            return;
        };
        // Inspector edits can move selected notes out of the clip between gestures.
        let Some(roll) = selection_state::piano_roll(&self.selection)
            .and_then(|roll| roll.reconcile(project.audio_item(&address)?))
        else {
            return;
        };
        drop(project);
        self.modify_notes(address, roll, mode, edit);
    }
    fn modify_notes(
        &mut self,
        address: ItemAddress,
        mut roll: PianoRoll,
        mode: Option<DragCollisionMode>,
        edit: impl FnOnce(&mut Keyboard, &mut PianoRoll) -> bool,
    ) {
        let mut edited = self.project.borrow().clone();
        let Some(item) = edited
            .audio_item_mut(&address)
            .filter(|item| item.id == roll.clip)
        else {
            return;
        };
        let AudioSource::Keyboard(k) = &mut item.source else {
            return;
        };
        if !edit(k, &mut roll) {
            return;
        }
        let old_extent = (item.end, item.source_duration);
        let crosses_clip = !roll.notes.is_empty()
            && audio::extend_keyboard(&self.project.borrow(), &address, item);
        let AudioSource::Keyboard(k) = &mut item.source else {
            unreachable!()
        };
        let status = if crosses_clip {
            DragPreviewStatus::NewTrack
        } else {
            mode.map_or(DragPreviewStatus::Clear, |mode| {
                resolve_notes(k, &roll, mode)
            })
        };
        match status {
            DragPreviewStatus::Blocked => return,
            DragPreviewStatus::NewTrack => {
                // A different row would transpose the notes. Keep the instrument and timing.
                let (moving, kept) = std::mem::take(&mut k.notes)
                    .into_iter()
                    .partition(|n| roll.notes.contains(&n.id));
                let mut layer = item.clone();
                (item.end, item.source_duration) = old_extent;
                layer.reset_id();
                layer.group_id = None;
                layer.transitions.to_next = None;
                let (AudioSource::Keyboard(dest), AudioSource::Keyboard(source)) =
                    (&mut layer.source, &mut item.source)
                else {
                    unreachable!()
                };
                dest.notes = moving;
                source.notes = kept;
                if edited
                    .insert_item_on_new_track(
                        address.sequence_path(),
                        project::ProjectItem::Audio(Box::new(layer)),
                    )
                    .is_none()
                {
                    self.pending_errors
                        .push_back("Could not create keyboard track".into());
                    return;
                }
                roll.notes = Default::default();
            }
            _ => {}
        }
        if let Err(e) = self.commit_project_edit(
            edited,
            "keyboard-note",
            ProjectChange {
                audio: true,
                inspector: true,
                ..Default::default()
            },
        ) {
            self.pending_errors.push_back(e);
        } else if selection_state::piano_roll(&self.selection).is_some_and(|v| v.clip == roll.clip)
        {
            selection_state::set_piano_roll(&self.selection, Some(roll));
        }
    }
    pub fn silence_keys(&mut self) {
        self.roll.audition(None);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(player) = &self.roll.player {
            player.silence();
        }
    }
    pub fn roll_key(&mut self, event: nori::input::KeyboardEvent, _pitch: Option<u8>) -> bool {
        use nori::input::{Key, KeyState};
        let Some(mut roll) = selection_state::piano_roll(&self.selection) else {
            return false;
        };
        let down = event.state == KeyState::Pressed;
        let m = event.modifiers;
        if down && (m.ctrl || m.alt || m.meta) {
            return false;
        }
        match event.key {
            Key::Escape if down => {
                let dragging = self.pointer.any_down();
                self.pointer_cancelled();
                self.silence_keys();
                if dragging {
                    return true;
                }
                if !roll.notes.is_empty() {
                    roll.notes = Default::default();
                    selection_state::set_piano_roll(&self.selection, Some(roll));
                } else {
                    self.leave_roll();
                }
            }
            Key::Delete | Key::Backspace if down => {
                self.pointer_cancelled();
                self.delete_notes();
            }
            #[cfg(target_arch = "wasm32")]
            _ => return false,
            #[cfg(not(target_arch = "wasm32"))]
            _ => {
                let Some(key) = _pitch else {
                    return false;
                };
                if !event.repeat
                    && let Some(player) = &self.roll.player
                {
                    player.key(
                        key,
                        if down {
                            if m.shift { 122 } else { 96 }
                        } else {
                            0
                        },
                        false,
                        None,
                    );
                }
            }
        }
        true
    }
    pub(super) fn roll_cursor(&self, p: Vec2) -> Option<Cursor> {
        let project = self.project.borrow();
        let (item, k, _) = self.roll_item(&project)?;
        let g = Grid::new(self.presented_view(), item, k);
        Some(if self.roll.envelope.is_some() {
            Cursor::Crosshair
        } else if p.x < KEYS || p.y < HEADER {
            Cursor::Pointer
        } else {
            match g.hit(k, p) {
                Some((_, NotePart::Envelope(_))) => Cursor::Crosshair,
                Some((_, NotePart::Resize(_))) => Cursor::ResizeHorizontal,
                Some(_) => Cursor::Move,
                None => Cursor::Default,
            }
        })
    }
    pub(super) fn roll_right_click(&mut self, p: Vec2) {
        if p.x < KEYS || p.y < HEADER || self.scrollbar_at(p).is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.recording_notes() {
            return;
        }
        let project = self.project.borrow();
        let Some((item, k, mut roll)) = self.roll_item(&project) else {
            return;
        };
        let g = Grid::new(self.presented_view(), item, k);
        let hit = g.hit(k, p).map(|(n, _)| n.id);
        drop(project);
        roll.notes = Rc::new(hit.into_iter().collect());
        selection_state::set_piano_roll(&self.selection, Some(roll));
        if hit.is_some() {
            self.delete_notes();
        }
    }

    pub(super) fn begin_roll_drag(
        &mut self,
        project: &Project,
        drag: PointerDrag<bool>,
    ) -> DragMode {
        let Some((item, k, roll)) = self.roll_item(project) else {
            return DragMode::None;
        };
        let mut roll = roll.reconcile(item).expect("validated keyboard clip");
        let p = drag.position;
        let g = Grid::new(self.presented_view(), item, k);
        #[cfg(not(target_arch = "wasm32"))]
        if self.recording_notes() && (p.x >= KEYS || p.y < HEADER) {
            return DragMode::None;
        }
        if p.y < HEADER {
            // Half the playhead handle sits over the keyboard at time zero.
            return if p.x >= KEYS - crate::metrics::PLAYHEAD_HANDLE_WIDTH as f32 * 0.5 {
                DragMode::Seek
            } else {
                DragMode::None
            };
        }
        if p.x < KEYS {
            roll.notes = Default::default();
            selection_state::set_piano_roll(&self.selection, Some(roll));
            self.roll.audition(Some(g.pitch(p)));
            return DragMode::None;
        }
        let Some((n, part)) = g.hit(k, p) else {
            if drag.state {
                self.roll.audition(Some(g.pitch(p)));
            }
            return pointer::begin_selection(self, p.x.into(), p.y.into());
        };
        if drag.modifiers.primary() {
            let ids = Rc::make_mut(&mut roll.notes);
            if !ids.insert(n.id) {
                ids.remove(&n.id);
                selection_state::set_piano_roll(&self.selection, Some(roll));
                return DragMode::None;
            }
        } else if !roll.notes.contains(&n.id) {
            roll.notes = Rc::new([n.id].into());
        }
        let edge = match part {
            NotePart::Body => None,
            NotePart::Resize(edge) => Some(edge),
            NotePart::Envelope(edge) => {
                let (attack, release) = n.envelope_ms(k.sound);
                let initial = if edge == ItemEdge::Start {
                    attack
                } else {
                    release
                };
                self.roll.envelope = Some(EnvelopeDrag {
                    id: n.id,
                    edge,
                    initial,
                    ms: initial,
                });
                roll.notes = Rc::new([n.id].into());
                selection_state::set_piano_roll(&self.selection, Some(roll));
                return DragMode::ResizeItem;
            }
        };
        let magnet = self.note_magnet(&g, item, k, &roll);
        self.roll.drag = Some(Drag {
            note: n.clone(),
            edge,
            ticks: 0,
            semitones: 0,
            mode: match (self.app_settings.tools.get().drag_collision, edge) {
                (DragCollisionMode::NewTrack, Some(_)) => DragCollisionMode::Block,
                (mode, _) => mode,
            },
            stationary: stationary_lanes(k, &roll),
            gap: if edge.is_some() {
                resize_gap(k, &roll)
            } else {
                i64::MAX
            },
            collisions: Vec::new(),
            magnet,
        });
        self.roll.audition(Some(n.pitch));
        selection_state::set_piano_roll(&self.selection, Some(roll));
        if edge.is_some() {
            DragMode::ResizeItem
        } else {
            DragMode::Item
        }
    }

    fn note_magnet(
        &self,
        g: &Grid,
        item: &AudioItem,
        k: &Keyboard,
        roll: &PianoRoll,
    ) -> crate::snapping::SnapRepo {
        let now = playback_state::current_time(&self.player);
        crate::snapping::keyboard(
            k,
            &roll.notes,
            g.ticks.first..g.ticks.end,
            g.step(),
            now.saturating_sub(item.start)
                .saturating_add(item.time_offset),
        )
    }

    pub(super) fn update_roll_drag(&mut self, project: &Project, drag: PointerDrag<bool>) {
        let Some((item, k, roll)) = self.roll_item(project) else {
            return;
        };
        let g = Grid::new(self.presented_view(), item, k);
        let p = drag.position;
        let dx = drag.delta().x
            + ((self.view.scroll_seconds - self.view.drag_start_scroll_seconds)
                / self.view.seconds_per_pixel) as f32;
        if let Some(d) = &mut self.roll.envelope {
            if drag.moved {
                let inward = if d.edge == ItemEdge::Start { dx } else { -dx };
                d.ms = crate::math::envelope_ms_after_drag(d.initial, inward, g.ms_per_pixel);
            }
            return;
        }
        let radius = self.snap_radius(self.pointer.modifiers.shift);
        let Some(d) = &mut self.roll.drag else {
            if self.roll.pressed.is_some() {
                self.roll.audition(Some(g.pitch(p)));
            }
            return;
        };
        if !drag.moved {
            return;
        }
        let anchor = if d.edge == Some(ItemEdge::End) {
            d.note.start.saturating_add(d.note.length)
        } else {
            d.note.start
        };
        let tick = if dx.abs() < crate::metrics::CLICK_DRAG_TOLERANCE {
            anchor
        } else {
            let raw = anchor.saturating_add_signed((dx / g.scale).round() as i32);
            g.place(
                &mut d.magnet,
                k,
                raw,
                radius,
                d.edge.is_none().then_some(d.note.length),
            )
        };
        let previous = (d.ticks, d.semitones);
        d.ticks = i64::from(tick) - i64::from(anchor);
        d.semitones = i16::from(g.pitch(p)) - i16::from(d.note.pitch);
        // Apply one bounded delta to the group so intervals survive at all four edges.
        for n in k.notes.iter().filter(|n| roll.notes.contains(&n.id)) {
            let left = i64::from(g.ticks.first) - i64::from(n.start);
            let right = i64::from(u32::MAX) - i64::from(n.start) - i64::from(n.length);
            let shrink = i64::from(n.length) - 1;
            let (min, max) = match d.edge {
                None => (left, right),
                Some(ItemEdge::Start) => (left.max(-d.gap), shrink),
                Some(ItemEdge::End) => (-shrink, right.min(d.gap)),
            };
            d.ticks = d.ticks.clamp(min.min(0), max.max(0));
            let pitch = i16::from(n.pitch);
            d.semitones = d.semitones.clamp(-pitch, 127 - pitch);
        }
        d.collisions.clear();
        if !d.stationary.is_empty() {
            for original in k.notes.iter().filter(|n| roll.notes.contains(&n.id)) {
                let mut preview = original.clone();
                d.apply(&mut preview);
                d.collisions.extend(collisions(&d.stationary, &preview));
            }
        }
        if d.mode == DragCollisionMode::Block && !d.collisions.is_empty() && d.edge.is_none() {
            (d.ticks, d.semitones) = previous;
        }
        if d.edge.is_none() {
            let pitch = (i16::from(d.note.pitch) + d.semitones) as u8;
            self.roll.audition(Some(pitch));
        }
    }

    pub(super) fn finish_roll_drag(&mut self, drag: PointerDrag<bool>) {
        self.roll.audition(None);
        if let Some(d) = self.roll.envelope.take() {
            if d.ms != d.initial {
                self.edit_notes(None, |k, _| {
                    let Some(n) = k.notes.iter_mut().find(|n| n.id == d.id) else {
                        return false;
                    };
                    match d.edge {
                        ItemEdge::Start => n.attack_ms = Some(d.ms),
                        ItemEdge::End => n.release_ms = Some(d.ms),
                    }
                    true
                });
            }
            return;
        }
        if let Some(d) = self.roll.drag.take() {
            if drag.moved && (d.ticks != 0 || d.edge.is_none() && d.semitones != 0) {
                self.edit_notes(Some(d.mode), |k, roll| {
                    for n in k.notes.iter_mut().filter(|n| roll.notes.contains(&n.id)) {
                        d.apply(n);
                    }
                    true
                });
            } else if !drag.moved
                && !drag.modifiers.primary()
                && let Some(mut roll) = selection_state::piano_roll(&self.selection)
            {
                roll.notes = Rc::new([d.note.id].into());
                selection_state::set_piano_roll(&self.selection, Some(roll));
            }
            return;
        }
        let Some(area) = self.view.selection.take() else {
            return;
        };
        let project = self.project.borrow();
        let Some((item, k, mut roll)) = self.roll_item(&project) else {
            return;
        };
        let g = Grid::new(self.presented_view(), item, k);
        if !area.add_to_selection {
            roll.notes = Default::default();
        }
        if drag.moved {
            let left = area.start.min(area.end).saturating_add(item.time_offset);
            let right = area.start.max(area.end).saturating_add(item.time_offset);
            let top = area.start_y.min(area.end_y) as f32;
            let bottom = area.start_y.max(area.end_y) as f32;
            let clip_end = k.time(g.ticks.end);
            Rc::make_mut(&mut roll.notes).extend(
                g.ticks
                    .notes(k)
                    .filter(|n| {
                        let y = HEADER + f32::from(127 - n.pitch) * ROW;
                        y < bottom
                            && y + ROW > top
                            && k.time(n.start) < right
                            && k.time(n.start.saturating_add(n.length)).min(clip_end) > left
                    })
                    .map(|n| n.id),
            );
        } else if drag.state {
            let p = drag.origin;
            let tick = g.tick(p.x).round() as u32;
            roll.notes = Default::default();
            let mut magnet = self.note_magnet(&g, item, k, &roll);
            let start = g
                .place(
                    &mut magnet,
                    k,
                    tick,
                    self.snap_radius(drag.modifiers.shift),
                    None,
                )
                .clamp(g.ticks.first, u32::MAX - 1);
            let pitch = g.pitch(p);
            let note = KeyboardNote {
                start,
                length: BEAT.min(u32::MAX - start),
                ..KeyboardNote::new(pitch, 100)
            };
            drop(project);
            self.edit_notes(
                Some(self.app_settings.tools.get().drag_collision),
                |k, roll| {
                    roll.notes = Rc::new([note.id].into());
                    k.notes.push(note);
                    true
                },
            );
            return;
        }
        selection_state::set_piano_roll(&self.selection, Some(roll));
    }
}

const NAMES: [&str; 12] = [
    "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
];
fn name(pitch: u8) -> String {
    format!(
        "{}{}",
        NAMES[usize::from(pitch % 12)],
        i32::from(pitch / 12) - 1
    )
}

impl Scene {
    pub(super) fn draw_roll(
        &self,
        painter: &Painter,
        theme: &nori_ui::ResolvedTheme,
        overlay: bool,
    ) -> bool {
        let project = self.project.borrow();
        let Some((item, k, roll)) = self.roll_item(&project) else {
            return false;
        };
        let size = self.viewport.size();
        let g = Grid::new(self.presented_view(), item, k);
        let colors = theme.colors;
        if overlay {
            let pos = playback_state::current_time(&self.player);
            if pos >= item.start {
                let view = self.presented_view();
                let x = crate::math::time_to_x(
                    pos.saturating_sub(item.start).as_secs_f64(),
                    view.timeline_x(),
                    view,
                );
                if (f64::from(KEYS)..=f64::from(size.x)).contains(&x) {
                    crate::drawing::draw_playhead(
                        painter,
                        x,
                        frame_width(view, frame_step_seconds(&project)),
                        f64::from(size.y),
                        colors.accent_bg,
                    );
                }
            }
            return true;
        }
        painter.rect_filled(self.viewport, 0., colors.view_bg);
        painter.rect_filled(
            Rect::from_xywh(0., 0., size.x, HEADER),
            0.,
            colors.headerbar_bg,
        );
        let font = FontId::proportional(11.);
        if size.x <= KEYS || size.y <= HEADER {
            return true;
        }
        let fg = colors.view_fg;
        let grid = Rect::from_xywh(KEYS, HEADER, size.x - KEYS, size.y - HEADER);
        let (white, dark) = if colors.dark {
            (fg, colors.window_bg)
        } else {
            (colors.view_bg, fg)
        };
        let held = |p: u8| self.roll.held[usize::from(p) / 64] & (1 << (p % 64)) != 0;
        let natural = |p| if held(p) { colors.accent_bg } else { white };
        painter.rect_filled(Rect::from_xywh(0., HEADER, KEYS, grid.height()), 0., dark);
        let rows = painter.with_clip_rect(Rect::from_xywh(0., HEADER, size.x, grid.height()));

        for pitch in (0..=127).rev() {
            let y = g.y(pitch);
            if y + ROW <= HEADER {
                continue;
            }
            if y >= size.y {
                break;
            }
            let black = is_black(pitch);
            let active = held(pitch);
            if g.drums {
                rows.rect_filled(
                    Rect::from_xywh(0., y, KEYS - 1., ROW - 1.),
                    0.,
                    if active {
                        colors.accent_bg
                    } else {
                        colors.headerbar_bg
                    },
                );
                rows.text_ellipsized(
                    Rect::from_xywh(8., y, KEYS - 10., ROW),
                    format!("{pitch}  {}", audio::drum::label(pitch)),
                    font,
                    if active { colors.accent_fg } else { fg },
                );
            } else if black {
                let half = ROW / 2.;
                for (dy, h, p) in [
                    (0., half - 0.5, pitch + 1),
                    (half + 0.5, half - 0.5, pitch - 1),
                ] {
                    rows.rect_filled(
                        Rect::from_xywh(BLACK_KEY, y + dy, KEYS - BLACK_KEY - 1., h),
                        0.,
                        natural(p),
                    );
                }
                if active {
                    rows.rect_filled(Rect::from_xywh(0., y, BLACK_KEY, ROW), 0., colors.accent_bg);
                }
            } else {
                let gap = if pitch % 12 == 0 || pitch % 12 == 5 {
                    1.
                } else {
                    0.
                };
                rows.rect_filled(
                    Rect::from_xywh(0., y, KEYS - 1., ROW - gap),
                    0.,
                    natural(pitch),
                );
            }
            if !g.drums && pitch % 12 == 0 {
                rows.text_ellipsized(
                    Rect::from_xywh(KEYS - 34., y, 33., ROW),
                    name(pitch),
                    font,
                    if active { colors.accent_fg } else { dark },
                );
            }
            if active || black != colors.dark {
                rows.rect_filled(
                    Rect::from_xywh(KEYS, y, grid.width(), ROW),
                    0.,
                    if active {
                        colors.accent_bg.alpha_multiply(0.22)
                    } else {
                        fg.alpha_multiply(0.075)
                    },
                );
            }
            rows.rect_filled(
                Rect::from_xywh(KEYS, y + ROW - 1., grid.width(), 1.),
                0.,
                fg.alpha_multiply(if pitch % 12 == 0 { 0.26 } else { 0.07 }),
            );
        }
        drop(rows);
        // Keep the beat grid sparse and bar numbers legible at overview scales.
        let mut stride = g.step();
        let bar_ticks = 4 * BEAT;
        while stride as f32 * g.scale < 6. {
            stride *= 2;
        }
        let mut label_stride = bar_ticks;
        while label_stride as f32 * g.scale < 52. {
            label_stride *= 2;
        }
        let first = g.left as u32 / stride;
        let last = g.tick(size.x) as u32 / stride;
        for i in first..=last {
            let tick = i * stride;
            let x = g.x(tick).round();
            if x < KEYS {
                continue;
            }
            let bar = tick.is_multiple_of(bar_ticks);
            let beat = tick.is_multiple_of(BEAT);
            painter.rect_filled(
                Rect::from_xywh(x, HEADER, 1., grid.height()),
                0.,
                fg.alpha_multiply(if bar {
                    0.32
                } else if beat {
                    0.17
                } else {
                    0.065
                }),
            );
            if tick.is_multiple_of(label_stride) || beat && g.scale * BEAT as f32 > 52. {
                let label = if bar {
                    (tick / bar_ticks + 1).to_string()
                } else {
                    format!("{}.{}", tick / bar_ticks + 1, tick / BEAT % 4 + 1)
                };
                painter.text_ellipsized(
                    Rect::from_xywh(x + 5., 0., 48., HEADER),
                    &label,
                    font,
                    colors
                        .headerbar_fg
                        .alpha_multiply(if bar { 1. } else { 0.65 }),
                );
                painter.rect_filled(Rect::from_xywh(x, HEADER - 7., 1., 7.), 0., colors.border);
            }
        }
        let notes = painter.with_clip_rect(grid);
        let clip_end = g.x(g.ticks.end);
        let trimmed = Rect::from_xywh(KEYS, HEADER, (clip_end - KEYS).max(0.), grid.height());
        let (fill, accent) = crate::drawing::audio_colors(item);
        let mut readout = None;
        for original in g.ticks.notes(k) {
            let selected = roll.notes.contains(&original.id);
            let mut preview;
            let moving = self.roll.drag.as_ref().filter(|_| selected);
            let n = if let Some(d) = moving {
                preview = original.clone();
                d.apply(&mut preview);
                &preview
            } else {
                original
            };
            let x = g.x(n.start);
            let w = (n.length as f32 * g.scale - 1.).max(2.);
            let y = g.y(n.pitch) + 1.;
            if x + w < KEYS || x > size.x || y + ROW <= HEADER || y > size.y {
                continue;
            }
            let bounds = Rect::from_xywh(x, y, w, ROW - 2.);
            let _trim = (bounds.right() > clip_end && moving.is_none())
                .then(|| notes.with_clip_rect(trimmed));
            crate::drawing::decoration::draw_labeled_item_box(
                &notes,
                bounds,
                fill,
                if selected {
                    accent
                } else {
                    colors.sidebar_border
                },
                colors.view_bg,
                &if g.drums {
                    audio::drum::label(n.pitch).to_owned()
                } else {
                    name(n.pitch)
                },
            );
            let mut envelope = n.envelope_ms(k.sound);
            if let Some(d) = self.roll.envelope.as_ref().filter(|d| d.id == n.id) {
                let label = match d.edge {
                    ItemEdge::Start => {
                        envelope.0 = d.ms;
                        "Attack"
                    }
                    ItemEdge::End => {
                        envelope.1 = d.ms;
                        "Release"
                    }
                };
                readout = Some((
                    bounds,
                    format!("{} {} ms", shrimply_i18n::text(label), d.ms),
                ));
            }
            let grip = 4_f32.min(w * 0.5);
            let color = accent.alpha_multiply(if selected { 1. } else { 0.65 });
            for (x, sign, ms) in [
                (bounds.left(), 1., envelope.0),
                (bounds.right(), -1., envelope.1),
            ] {
                let width = (f32::from(ms) / g.ms_per_pixel).min(w * 0.5);
                if width >= 1. {
                    crate::drawing::decoration::draw_transition_ramp(
                        &notes,
                        x,
                        x + sign * width,
                        y..bounds.bottom(),
                        color,
                        false,
                    );
                }
                notes.rect_filled(
                    Rect::from_xywh(x.min(x + sign * grip), y, grip, grip),
                    1.,
                    color,
                );
            }
        }
        if let Some((bounds, text)) = readout {
            let width = font.width(&text) + 2. * crate::metrics::LABEL_INSET;
            let x = bounds.left().min(size.x - width).max(KEYS);
            let y = if bounds.top() >= HEADER + ROW {
                bounds.top() - ROW
            } else {
                bounds.bottom()
            };
            let badge = Rect::from_xywh(x, y, width, ROW);
            notes.rect_filled(badge, 3., colors.headerbar_bg);
            crate::drawing::decoration::draw_label(&notes, badge, &text, colors.headerbar_fg);
        }
        if let Some(d) = &self.roll.drag {
            let status = match d.mode {
                DragCollisionMode::Overwrite => DragPreviewStatus::Overwrite,
                DragCollisionMode::Block => DragPreviewStatus::Blocked,
                DragCollisionMode::NewTrack => DragPreviewStatus::NewTrack,
            };
            for &(pitch, start, end) in &d.collisions {
                let bounds = Rect::from_xywh(
                    g.x(start),
                    g.y(pitch) + 1.,
                    (g.x(end) - g.x(start)).max(1.),
                    ROW - 2.,
                );
                crate::drawing::draw_status_frame(&notes, bounds, &colors, true, status, true);
            }
        }
        drop(notes);
        if let Some(selection) = self.view.selection {
            crate::drawing::draw_selection(
                painter,
                self.presented_view(),
                selection,
                grid.width().into(),
                size.y.into(),
                colors.accent_bg,
            );
        }
        true
    }
}
