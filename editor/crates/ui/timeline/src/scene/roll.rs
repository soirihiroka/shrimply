use super::*;
use project::{AudioSource, ItemAddress, Keyboard, KeyboardNote, KeyboardSound};
use selection_state::PianoRoll;
use uuid::Uuid;

pub(super) const KEYS: f32 = 132.;
const BLACK_KEY: f32 = KEYS * 2. / 3.;
fn is_black(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

const HEADER: f32 = crate::metrics::RULER_HEIGHT as f32;
const ROW: f32 = 19.;
const BEAT: u32 = Keyboard::TICKS;
const STEP: u32 = Keyboard::GRID;

#[derive(Default)]
pub(super) struct View {
    scroll_remainder: f32,
    top: i32,
    zoom: f32,
    left: f32,
    drag: Option<Drag>,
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
    end: Time,
    synced: bool,
}
struct Drag {
    note: KeyboardNote,
    edge: Option<ItemEdge>,
    anchor: u32,
    press_x: f32,
    magnet: crate::snapping::SnapRepo,
}
struct Grid {
    drums: bool,
    rate: Fraction,
    top: i32,
    left: f32,
    scale: f32,
    first: u32,
    end: u32,
}
impl Grid {
    fn new(view: &View, size: Vec2, item: &AudioItem, k: &Keyboard) -> Self {
        let rate = Fraction::new(u64::from(k.bpm.max(1)) * u64::from(BEAT), 60u64);
        let first = item.time_offset.as_frame(rate).min(u64::from(u32::MAX - 1)) as u32;
        let end = item
            .end
            .saturating_sub(item.start)
            .saturating_add(item.time_offset)
            .as_frame_ceil(rate)
            .clamp(u64::from(first) + 1, u32::MAX.into()) as u32;
        let width = (size.x - KEYS).max(1.);
        let scale = (width / (end - first) as f32 * view.zoom.max(1.)).max(3. / STEP as f32);
        let left = view
            .left
            .clamp(first as f32, (end as f32 - width / scale).max(first as f32));
        let top = view.top.clamp(
            ((size.y - HEADER) / ROW).ceil().clamp(1., 128.) as i32 - 1,
            127,
        );
        Self {
            drums: k.sound == KeyboardSound::Drums,
            rate,
            top,
            left,
            scale,
            first,
            end,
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
            t.as_frame(self.rate).min(u64::from(u32::MAX)) as u32
        })
    }
    fn x(&self, tick: u32) -> f32 {
        KEYS + (tick as f32 - self.left) * self.scale
    }
    fn y(&self, pitch: u8) -> f32 {
        HEADER + (self.top - i32::from(pitch)) as f32 * ROW
    }
    fn pitch(&self, p: Vec2) -> u8 {
        let pitch = (self.top - ((p.y - HEADER) / ROW).floor() as i32).clamp(0, 127) as u8;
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
    fn hit<'a>(&self, k: &'a Keyboard, p: Vec2) -> Option<(&'a KeyboardNote, Option<ItemEdge>)> {
        let pitch = self.pitch(p);
        let mut boundary = None;
        for n in k.notes.iter().rev().filter(|n| n.pitch == pitch) {
            let start = self.x(n.start);
            let end = self.x(n.start.saturating_add(n.length));
            if p.x == end {
                boundary = Some((n, Some(ItemEdge::End)));
            } else if (start..end).contains(&p.x) {
                // Reserve a draggable centre even on the smallest visible step.
                let width =
                    ITEM_RESIZE_HANDLE_WIDTH.min(f64::from((end - start - 1.).max(0.)) / 3.);
                let edge = resize_edge_at(start.into(), end.into(), p.x.into(), width)
                    .map(|(edge, _)| edge);
                return Some((n, edge));
            }
        }
        boundary
    }
}

impl View {
    pub(super) fn cancel_drag(&mut self) {
        self.drag = None;
        self.audition(None);
    }
    fn audition(&mut self, pitch: Option<u8>) {
        if self.pressed == pitch {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(player) = &self.player {
            if let Some(old) = self.pressed {
                player.key(old, 0, true);
            }
            if let Some(key) = pitch {
                player.key(key, 100, true);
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
        if !self.in_roll() {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.recording_notes() {
            self.finish_notes()
        }
        self.roll = View::default();
        selection_state::set_piano_roll(&self.selection, None);
        true
    }
    fn roll_item<'a>(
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
        self.roll = View {
            top: i32::from(k.notes.first().map_or(60, |n| n.pitch))
                + ((self.viewport.height() - HEADER) / ROW / 2.) as i32,
            zoom: 1.,
            ..Default::default()
        };
        selection_state::select_item_address(&self.selection, &project, address);
        selection_state::set_piano_roll(
            &self.selection,
            Some(PianoRoll {
                clip: item.id,
                note: None,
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
        let (start, end, address, clip) = {
            let p = self.project.borrow();
            let (item, _, _) = self.roll_item(&p).ok_or("Keyboard clip unavailable")?;
            let pos = playback_state::current_time(&self.player);
            (
                if pos < item.start || pos >= item.end {
                    item.start
                } else {
                    pos
                },
                item.end,
                selection_state::focused_item_address(&self.selection, &p)
                    .ok_or("No clip selected")?,
                item.id,
            )
        };
        playback_state::set_playing(&self.player, false);
        playback_state::seek_time(&self.player, start);
        playback_state::set_playing(&self.player, true);
        self.roll.take = Some(Recording {
            origin: std::time::Instant::now(),
            start,
            end,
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
        let g = Grid::new(&self.roll, self.viewport.size(), item, k);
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
                .as_frame(g.rate)
                .min(u64::from(g.end)) as u32
        };
        let notes: Vec<_> = recorded
            .into_iter()
            .filter_map(|n| {
                let at = tick(n.start);
                if at >= g.end {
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
            self.modify_notes(address, PianoRoll { clip, note: None }, move |k, roll| {
                k.notes.extend(notes);
                roll.note = None;
                true
            });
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
                || state.position >= take.end
                || state.scrubbing
                || state.playback_speed != 1.into()
                || selection_state::piano_roll(&self.selection).is_none_or(|v| v.clip != take.clip)
            {
                self.finish_notes()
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
            self.roll = View::default();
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
    pub(super) fn paste_note(
        &mut self,
        mut note: KeyboardNote,
        position: Option<Time>,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        let (item, k, _) = self
            .roll_item(&project)
            .ok_or("Keyboard clip unavailable")?;
        let g = Grid::new(&self.roll, self.viewport.size(), item, k);
        note.start = if let Some(t) = position {
            t.saturating_sub(item.start)
                .saturating_add(item.time_offset)
                .as_frame(g.rate)
                .min(u64::from(u32::MAX)) as u32
        } else {
            note.start.saturating_add(note.length)
        };
        if note.start >= g.end {
            return Err("No room in the keyboard clip at this position".into());
        }
        note.length = note.length.min(g.end - note.start);
        note.id = Uuid::new_v4();
        drop(project);
        self.edit_note(note.id, Some(note));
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
        let note = k.notes.iter().find(|n| Some(n.id) == roll.note);
        match action {
            Cmd::Context(Clip::Copy | Clip::Cut) => {
                let Some(n) = note else { return Ok(None) };
                let id = n.id;
                self.clipboard = Some(Rc::new(ClipboardContent::Note(n.clone())));
                drop(project);
                if action == Cmd::Context(Clip::Cut) {
                    self.edit_note(id, None);
                }
                return Ok(Some(ContextMenuRequest::SetTimelineClipboardMarker));
            }
            Cmd::Context(Clip::Paste) => return Ok(Some(ContextMenuRequest::PasteFromClipboard)),
            Cmd::Duplicate => {
                if let Some(n) = note.cloned() {
                    drop(project);
                    self.paste_note(n, None)?;
                }
            }
            Cmd::Deselect => {
                roll.note = None;
                selection_state::set_piano_roll(&self.selection, Some(roll));
            }
            Cmd::Delete | Cmd::RippleCut => {
                if let Some(id) = roll.note {
                    drop(project);
                    self.edit_note(id, None);
                }
            }
            Cmd::ClipStart | Cmd::ClipEnd | Cmd::NextEdit | Cmd::PreviousEdit => {
                let current = playback_state::current_time(&self.player);
                let at = |tick| {
                    item.start
                        .saturating_add(k.time(tick).saturating_sub(item.time_offset))
                        .min(item.end)
                };
                let edges = k
                    .notes
                    .iter()
                    .flat_map(|n| [at(n.start), at(n.start.saturating_add(n.length))]);
                let next = match action {
                    Cmd::ClipStart => note.map_or(item.start, |n| at(n.start)),
                    Cmd::ClipEnd => note.map_or(item.end, |n| at(n.start.saturating_add(n.length))),
                    Cmd::NextEdit => edges.filter(|&t| t > current).min().unwrap_or(item.end),
                    _ => edges.filter(|&t| t < current).max().unwrap_or(item.start),
                };
                drop(project);
                playback_state::seek_time(&self.player, next);
            }
            Cmd::ZoomIn | Cmd::ZoomOut | Cmd::Fit | Cmd::Zoom => {
                let g = Grid::new(&self.roll, self.viewport.size(), item, k);
                self.roll.zoom = match action {
                    Cmd::ZoomIn => (self.roll.zoom * 2.).min(128.),
                    Cmd::ZoomOut => (self.roll.zoom * 0.5).max(1.),
                    Cmd::Zoom if self.roll.zoom == 1. => 2.,
                    _ => 1.,
                };
                let tick = playback_state::current_time(&self.player)
                    .saturating_sub(item.start)
                    .saturating_add(item.time_offset)
                    .as_frame(g.rate) as f32;
                let scaled = Grid::new(&self.roll, self.viewport.size(), item, k);
                self.roll.left = tick - (tick - g.left) * g.scale / scaled.scale;
                self.media_refresh.redraw.set(true);
            }
            Cmd::ScrollUp | Cmd::ScrollDown => {
                self.roll.top =
                    (self.roll.top + if action == Cmd::ScrollUp { 1 } else { -1 }).clamp(0, 127);
                self.media_refresh.redraw.set(true);
            }
            _ => return Err("This timeline action requires the parent sequence".into()),
        }
        Ok(None)
    }

    fn edit_note(&mut self, id: Uuid, note: Option<KeyboardNote>) {
        let Some(address) =
            selection_state::focused_item_address(&self.selection, &self.project.borrow())
        else {
            return;
        };
        let Some(roll) = selection_state::piano_roll(&self.selection) else {
            return;
        };
        self.modify_notes(address, roll, |k, roll| {
            roll.note = note.as_ref().map(|n| n.id);
            let index = k.notes.iter().position(|n| n.id == id);
            match (index, note) {
                (Some(i), Some(n)) if k.notes[i] == n => return false,
                (Some(i), Some(n)) => k.notes[i] = n,
                (Some(i), None) => {
                    k.notes.remove(i);
                }
                (None, Some(n)) => k.notes.push(n),
                (None, None) => return false,
            }
            true
        });
    }
    fn modify_notes(
        &mut self,
        address: ItemAddress,
        mut roll: PianoRoll,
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
                self.roll.drag = None;
                self.silence_keys();
                if roll.note.take().is_some() {
                    selection_state::set_piano_roll(&self.selection, Some(roll));
                } else {
                    self.leave_roll();
                }
            }
            Key::Delete | Key::Backspace if down => {
                self.roll.cancel_drag();
                if let Some(id) = roll.note {
                    self.edit_note(id, None);
                }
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
                    );
                }
            }
        }
        true
    }
    pub(super) fn roll_cursor(&self, p: Vec2) -> Option<Cursor> {
        let project = self.project.borrow();
        let (item, k, _) = self.roll_item(&project)?;
        let g = Grid::new(&self.roll, self.viewport.size(), item, k);
        Some(if p.x < KEYS || p.y < HEADER {
            Cursor::Pointer
        } else {
            match g.hit(k, p) {
                Some((_, Some(_))) => Cursor::ResizeHorizontal,
                Some(_) => Cursor::Move,
                None => Cursor::Crosshair,
            }
        })
    }
    pub(super) fn roll_pointer(&mut self, event: PointerEvent<'_>) -> bool {
        if !self.in_roll() {
            return false;
        }
        let project = self.project.borrow();
        let Some((item, k, mut roll)) = self.roll_item(&project) else {
            return false;
        };
        let g = Grid::new(&self.roll, self.viewport.size(), item, k);
        match event {
            PointerEvent::Begin(input) => {
                let p = input.sample.position;
                #[cfg(not(target_arch = "wasm32"))]
                if self.recording_notes() && (p.x >= KEYS || p.y < HEADER) {
                    return true;
                }
                if p.y < HEADER {
                    if p.x >= KEYS {
                        let tick = (g.tick(p.x).round() as u32).clamp(g.first, g.end);
                        let t = item
                            .start
                            .saturating_add(k.time(tick).saturating_sub(item.time_offset))
                            .min(item.end);
                        drop(project);
                        playback_state::seek_time(&self.player, t);
                    }
                    return true;
                }
                let pitch = g.pitch(p);
                let hit = g.hit(k, p);
                if p.x < KEYS {
                    if input.button != PointerButton::Primary {
                        return true;
                    }
                    roll.note = None;
                    self.roll.audition(Some(pitch));
                } else if input.button == PointerButton::Secondary {
                    if let Some((n, _)) = hit {
                        let id = n.id;
                        drop(project);
                        self.edit_note(id, None);
                        return true;
                    }
                    roll.note = None;
                } else if input.button == PointerButton::Primary {
                    let now = playback_state::current_time(&self.player);
                    let mut magnet = crate::snapping::keyboard(
                        k,
                        hit.map(|(n, _)| n.id),
                        g.first..g.end,
                        g.step(),
                        now.saturating_sub(item.start)
                            .saturating_add(item.time_offset),
                    );
                    let (note, edge) = if let Some((n, edge)) = hit {
                        (n.clone(), edge)
                    } else {
                        let tick = g.tick(p.x).round() as u32;
                        let start = g
                            .place(
                                &mut magnet,
                                k,
                                tick,
                                self.snap_radius(input.modifiers.shift),
                                None,
                            )
                            .clamp(g.first, g.end - 1);
                        (
                            KeyboardNote {
                                id: Uuid::new_v4(),
                                pitch,
                                start,
                                length: BEAT.min(g.end - start),
                                pan: 0.,
                                velocity: 100,
                            },
                            None,
                        )
                    };
                    let anchor = if edge == Some(ItemEdge::End) {
                        note.start.saturating_add(note.length)
                    } else {
                        note.start
                    };
                    roll.note = Some(note.id);
                    self.roll.audition(Some(note.pitch));
                    self.roll.drag = Some(Drag {
                        note,
                        edge,
                        anchor,
                        press_x: p.x,
                        magnet,
                    });
                }
                drop(project);
                selection_state::set_piano_roll(&self.selection, Some(roll));
            }
            PointerEvent::Samples { input, .. } => {
                let p = input.sample.position;
                let radius = self.snap_radius(input.modifiers.shift);
                if let Some(d) = &mut self.roll.drag {
                    let dx = p.x - d.press_x;
                    let tick = if dx.abs() < crate::metrics::CLICK_DRAG_TOLERANCE {
                        d.anchor
                    } else {
                        let raw = d
                            .anchor
                            .saturating_add_signed((dx / g.scale).round() as i32);
                        g.place(
                            &mut d.magnet,
                            k,
                            raw,
                            radius,
                            d.edge.is_none().then_some(d.note.length),
                        )
                    };
                    match d.edge {
                        None => {
                            d.note.pitch = g.pitch(p);
                            d.note.start = tick
                                .clamp(g.first, g.end.saturating_sub(d.note.length).max(g.first));
                            self.roll.audition(Some(g.pitch(p)));
                        }
                        Some(ItemEdge::Start) => {
                            let end = d.note.start.saturating_add(d.note.length);
                            d.note.start = tick.clamp(g.first, end.saturating_sub(1).max(g.first));
                            d.note.length = end.saturating_sub(d.note.start).max(1);
                        }
                        Some(ItemEdge::End) => {
                            d.note.length = tick.min(g.end).saturating_sub(d.note.start).max(1);
                        }
                    }
                } else if self.roll.pressed.is_some() {
                    self.roll.audition(Some(g.pitch(p)));
                }
            }
            PointerEvent::End(_) | PointerEvent::Cancel => {
                drop(project);
                self.roll.audition(None);
                if let Some(d) = self.roll.drag.take()
                    && matches!(event, PointerEvent::End(_))
                {
                    self.edit_note(d.note.id, Some(d.note));
                }
            }
            PointerEvent::Scroll { input, delta, unit } => {
                let dy = if delta.y != 0. { delta.y } else { delta.x };
                let lines = if unit == ScrollUnit::Pixel {
                    dy / ROW
                } else {
                    dy * 3.
                };
                if input.modifiers.primary() {
                    let x = input.sample.position.x;
                    self.roll.zoom = (self.roll.zoom * (lines * 0.08).exp()).clamp(1., 128.);
                    let scaled = Grid::new(&self.roll, self.viewport.size(), item, k);
                    self.roll.left = g.tick(x) - (x - KEYS) / scaled.scale;
                } else if input.modifiers.shift
                    || delta.x.abs() > delta.y.abs() && unit == ScrollUnit::Pixel
                {
                    self.roll.left = g.left - lines * ROW / g.scale;
                } else {
                    self.roll.scroll_remainder += lines;
                    self.roll.top =
                        (g.top + self.roll.scroll_remainder.trunc() as i32).clamp(0, 127);
                    self.roll.scroll_remainder = self.roll.scroll_remainder.fract();
                }
            }
            _ => return true,
        }
        self.media_refresh.redraw.set(true);
        true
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
        let g = Grid::new(&self.roll, size, item, k);
        let colors = theme.colors;
        if overlay {
            let pos = playback_state::current_time(&self.player);
            if pos >= item.start && pos < item.end {
                let time = pos
                    .saturating_sub(item.start)
                    .saturating_add(item.time_offset);
                let pixels_per_second = f64::from(g.scale) / k.time(1).as_secs_f64();
                let x = f64::from(KEYS - g.left * g.scale) + time.as_secs_f64() * pixels_per_second;
                if (f64::from(KEYS)..=f64::from(size.x)).contains(&x) {
                    crate::drawing::draw_playhead(
                        painter,
                        x,
                        frame_step_seconds(&project) * pixels_per_second,
                        f64::from(size.y),
                        colors.accent_bg,
                    );
                }
            }
            return true;
        }
        self.source_events.take();
        painter.rect_filled(self.viewport, 0., colors.view_bg);
        painter.rect_filled(
            Rect::from_xywh(0., 0., size.x, HEADER),
            0.,
            colors.headerbar_bg,
        );
        let text = |bounds: Rect, label: &str, color| {
            painter.text_ellipsized(bounds, label, FontId::proportional(11.), color);
        };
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
        for pitch in (0..=g.top as u8).rev() {
            let y = g.y(pitch);
            if y >= size.y {
                break;
            }
            let black = is_black(pitch);
            let active = held(pitch);
            if g.drums {
                painter.rect_filled(
                    Rect::from_xywh(0., y, KEYS - 1., ROW - 1.),
                    0.,
                    if active {
                        colors.accent_bg
                    } else {
                        colors.headerbar_bg
                    },
                );
                text(
                    Rect::from_xywh(8., y, KEYS - 10., ROW),
                    &format!("{pitch}  {}", audio::drum::label(pitch)),
                    if active { colors.accent_fg } else { fg },
                );
            } else if black {
                let half = ROW / 2.;
                for (dy, h, p) in [
                    (0., half - 0.5, pitch + 1),
                    (half + 0.5, half - 0.5, pitch - 1),
                ] {
                    painter.rect_filled(
                        Rect::from_xywh(BLACK_KEY, y + dy, KEYS - BLACK_KEY - 1., h),
                        0.,
                        natural(p),
                    );
                }
                if active {
                    painter.rect_filled(
                        Rect::from_xywh(0., y, BLACK_KEY, ROW),
                        0.,
                        colors.accent_bg,
                    );
                }
            } else {
                let gap = if pitch % 12 == 0 || pitch % 12 == 5 {
                    1.
                } else {
                    0.
                };
                painter.rect_filled(
                    Rect::from_xywh(0., y, KEYS - 1., ROW - gap),
                    0.,
                    natural(pitch),
                );
            }
            if !g.drums && pitch % 12 == 0 {
                text(
                    Rect::from_xywh(KEYS - 34., y, 33., ROW),
                    &name(pitch),
                    if active { colors.accent_fg } else { dark },
                );
            }
            if active || black != colors.dark {
                painter.rect_filled(
                    Rect::from_xywh(KEYS, y, grid.width(), ROW),
                    0.,
                    if active {
                        colors.accent_bg.alpha_multiply(0.22)
                    } else {
                        fg.alpha_multiply(0.075)
                    },
                );
            }
            painter.rect_filled(
                Rect::from_xywh(KEYS, y + ROW - 1., grid.width(), 1.),
                0.,
                fg.alpha_multiply(if pitch % 12 == 0 { 0.26 } else { 0.07 }),
            );
        }
        let first = g.left as u32 / STEP;
        let last = (g.tick(size.x) as u32).min(g.end) / STEP;
        for i in first..=last {
            let x = g.x(i * STEP).round();
            if x < KEYS {
                continue;
            }
            let bar = i % 16 == 0;
            let beat = i % 4 == 0;
            if beat || g.step() == STEP {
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
            }
            if bar || beat && g.scale * BEAT as f32 > 52. {
                let label = if bar {
                    (i / 16 + 1).to_string()
                } else {
                    format!("{}.{}", i / 16 + 1, i / 4 % 4 + 1)
                };
                text(
                    Rect::from_xywh(x + 5., 0., 48., HEADER),
                    &label,
                    colors
                        .headerbar_fg
                        .alpha_multiply(if bar { 1. } else { 0.65 }),
                );
                painter.rect_filled(Rect::from_xywh(x, HEADER - 7., 1., 7.), 0., colors.border);
            }
        }
        let notes = painter.with_clip_rect(grid);
        let (fill, accent) = crate::drawing::audio_colors(item);
        let draft = self.roll.drag.as_ref().map(|d| &d.note);
        for n in k
            .notes
            .iter()
            .filter(|n| !draft.is_some_and(|d| d.id == n.id))
            .chain(draft)
        {
            let x = g.x(n.start);
            let w = (n.length as f32 * g.scale - 1.).max(2.);
            let y = g.y(n.pitch) + 1.;
            if x + w < KEYS || x > size.x || y < HEADER || y > size.y {
                continue;
            }
            let bounds = Rect::from_xywh(x, y, w, ROW - 2.);
            let selected = Some(n.id) == roll.note;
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
        }
        true
    }
}
