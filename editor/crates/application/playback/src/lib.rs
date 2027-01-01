#[cfg(feature = "audio")]
mod audio;
#[cfg(feature = "audio")]
pub use audio::connect_audio_playback;

use std::cell::RefCell;
use std::rc::Rc;
use web_time::{Duration, Instant};

use panko_core::{Fraction, frame_index, time_from_frame, time_from_signed_frame};
use shrimply_project_document::project::{
    ItemAddress, Project, SequenceScopeId, Time, TrackAddress, default_playback_speed,
    playback_speed_is_negative, scaled_time_delta,
};

pub type SharedPlaybackState = Rc<RefCell<PlaybackState>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub position: Time,
    pub duration: Time,
    pub frame_rate: Fraction,
    pub playing: bool,
    pub scrubbing: bool,
    pub playback_speed: Fraction,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProjectChange {
    pub duration: Option<Time>,
    pub frame_rate: Option<Fraction>,
    pub audio: bool,
    pub audio_beats: bool,
    pub audio_waveforms: bool,
    pub video: bool,
    pub asset_contents: bool,
    pub live_preview: bool,
    pub captions: bool,
    pub inspector: bool,
    pub remote_media_reconnected: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PositionChange {
    Seek,
    Step,
    Playback,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StateChange {
    pub position: Option<PositionChange>,
    pub duration: bool,
    pub playing: bool,
    pub playback_speed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaybackEvent {
    State(StateChange),
    Project(ProjectChange),
    Presence,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Collaborator {
    pub id: u128,
    pub name: String,
    pub position: Time,
    pub playing: bool,
    pub scope: SequenceScopeId,
    pub selected: Vec<ItemAddress>,
    pub selected_tracks: Vec<TrackAddress>,
}

type ListenerEntry = (
    &'static str,
    Rc<dyn Fn(PlaybackEvent)>,
    Option<Rc<dyn Fn() -> bool>>,
);

pub struct PlaybackState {
    state: Snapshot,
    item_preview: bool,
    clock: Option<(Time, Instant)>,
    preview_pending: bool,
    start_deadline: Option<Instant>,
    #[cfg(feature = "audio")]
    audio_player: std::rc::Weak<shrimply_audio_engine::AudioPlayer>,
    listeners: Vec<ListenerEntry>,
    collaborators: Rc<[Collaborator]>,
}

pub fn new(duration: Time, frame_rate: Fraction) -> SharedPlaybackState {
    assert_positive(frame_rate, "playback frame rate");
    Rc::new(RefCell::new(PlaybackState {
        state: Snapshot {
            position: Time::ZERO,
            duration: duration.max(Time::ZERO),
            frame_rate,
            playing: false,
            scrubbing: false,
            playback_speed: default_playback_speed(),
            revision: 0,
        },
        item_preview: false,
        clock: None,
        preview_pending: false,
        start_deadline: None,
        #[cfg(feature = "audio")]
        audio_player: std::rc::Weak::new(),
        listeners: Vec::new(),
        collaborators: Rc::from([]),
    }))
}

/// An isolated item has no playable position beyond its last frame.
pub fn new_item_preview(duration: Time, frame_rate: Fraction) -> SharedPlaybackState {
    let player = new(duration, frame_rate);
    player.borrow_mut().item_preview = true;
    player
}

pub fn from_project(project: &Project) -> SharedPlaybackState {
    let duration = project.duration();
    let player = new(duration, project.fps);
    if let Some(position) = project.cursor_position {
        let position = if duration > Time::ZERO {
            position.min(last_frame_time(duration, project.fps))
        } else {
            position
        };
        seek_time(&player, position);
    }
    player
}

pub fn connect_named(
    state: &SharedPlaybackState,
    label: &'static str,
    listener: impl Fn(PlaybackEvent) + 'static,
) {
    state
        .borrow_mut()
        .listeners
        .push((label, Rc::new(listener), None));
}

pub fn connect_while_alive_named(
    state: &SharedPlaybackState,
    label: &'static str,
    alive: impl Fn() -> bool + 'static,
    listener: impl Fn(PlaybackEvent) + 'static,
) {
    state
        .borrow_mut()
        .listeners
        .push((label, Rc::new(listener), Some(Rc::new(alive))));
}

pub fn snapshot(state: &SharedPlaybackState) -> Snapshot {
    state.borrow().state
}

pub fn collaborators(state: &SharedPlaybackState) -> Rc<[Collaborator]> {
    state.borrow().collaborators.clone()
}

pub fn set_collaborators(state: &SharedPlaybackState, collaborators: Vec<Collaborator>) {
    update(state, |s| {
        (s.collaborators.as_ref() != collaborators.as_slice()).then(|| {
            s.collaborators = collaborators.into();
            PlaybackEvent::Presence
        })
    });
}

pub fn current_time(state: &SharedPlaybackState) -> Time {
    state.borrow().state.position
}

pub fn refresh_project(state: &SharedPlaybackState, change: ProjectChange) {
    update(state, |s| {
        let now = Instant::now();
        advance_to(s, now, false);
        if let Some(frame_rate) = change.frame_rate {
            assert_positive(frame_rate, "playback frame rate");
            s.state.frame_rate = frame_rate;
            s.state.position = s.state.position.snapped(frame_step(frame_rate));
        }
        if let Some(duration) = change.duration {
            s.state.duration = duration.max(Time::ZERO);
        }
        if clamp_item_position(s) || change.audio {
            reset_clock(s, now);
        }
        s.state.revision = s.state.revision.wrapping_add(1);
        Some(PlaybackEvent::Project(change))
    });
}

pub fn seek_time(state: &SharedPlaybackState, requested: Time) {
    seek(state, requested, PositionChange::Seek);
}

pub fn seek_step(state: &SharedPlaybackState, requested: Time) {
    seek(state, requested, PositionChange::Step);
}

/// The duration is exclusive, including when it ends partway through a frame.
pub fn last_frame_time(end: Time, rate: Fraction) -> Time {
    time_from_frame(end.as_frame_ceil(rate).saturating_sub(1), rate)
        .expect("validated playback frame rate")
}

pub fn step_frames(state: &SharedPlaybackState, delta: i32, range: Option<[Time; 2]>) {
    set_playing(state, false);
    let snap = snapshot(state);
    let [start, end] = range.unwrap_or([Time::ZERO, snap.duration]);
    let first = start.as_frame_ceil(snap.frame_rate);
    let last = end
        .as_frame_ceil(snap.frame_rate)
        .saturating_sub(1)
        .max(first);
    let target = snap
        .position
        .as_frame(snap.frame_rate)
        .saturating_add_signed(i64::from(delta))
        .clamp(first, last);
    if let Some(pos) = time_from_frame(target, snap.frame_rate) {
        seek_step(state, pos);
    }
}

pub fn set_scrubbing(state: &SharedPlaybackState, scrubbing: bool) {
    state.borrow_mut().state.scrubbing = scrubbing;
}

pub fn set_duration(state: &SharedPlaybackState, duration: Time) {
    update(state, |s| {
        let duration = duration.max(Time::ZERO);
        (s.state.duration != duration).then(|| {
            s.state.duration = duration;
            let moved = clamp_item_position(s);
            if moved {
                reset_clock(s, Instant::now());
            }
            PlaybackEvent::State(StateChange {
                position: moved.then_some(PositionChange::Step),
                duration: true,
                ..Default::default()
            })
        })
    });
}

pub fn set_playing(state: &SharedPlaybackState, playing: bool) {
    set_transport(state, playing, None);
}

pub fn toggle_playing(state: &SharedPlaybackState, range: Option<[Time; 2]>) {
    let snap = snapshot(state);
    let [start, end] = range.unwrap_or([Time::ZERO, snap.duration]);
    if !snap.playing
        && (snap.position < start || snap.position >= last_frame_time(end, snap.frame_rate))
    {
        seek_time(state, start);
    }
    set_playing(state, !snap.playing);
}

pub fn step_playback_speed_forward(state: &SharedPlaybackState) {
    let snap = snapshot(state);
    let n = shrimply_project_document::project::fraction_numerator(snap.playback_speed);
    let speed = if !snap.playing || n <= 0 {
        default_playback_speed()
    } else {
        Fraction::new_raw(
            if n < 2 {
                2
            } else if n < 4 {
                4
            } else {
                8
            },
            1,
        )
    };
    set_transport(state, true, Some(speed));
}

pub fn step_playback_speed_reverse(state: &SharedPlaybackState) {
    let snap = snapshot(state);
    let n = shrimply_project_document::project::fraction_numerator(snap.playback_speed);
    let mag: i64 = if !snap.playing || n >= 0 {
        1
    } else if -n < 2 {
        2
    } else if -n < 4 {
        4
    } else {
        8
    };
    let speed = panko_core::fraction_new(-mag, 1);
    set_transport(state, true, Some(speed));
}

pub fn preview_pending(state: &SharedPlaybackState) -> bool {
    state.borrow().preview_pending
}

/// A visible preview can still be decoding the frame requested at open or seek.
/// Keep audio and the playhead together until that picture arrives.
pub fn set_preview_pending(state: &SharedPlaybackState, pending: bool) {
    let mut s = state.borrow_mut();
    s.preview_pending = pending;
    if !pending && s.start_deadline.is_some() {
        start_playback(&mut s);
    }
}

fn start_playback(s: &mut PlaybackState) {
    reset_clock(s, Instant::now());
    #[cfg(feature = "audio")]
    if let Some(player) = s.audio_player.upgrade() {
        player.set_playing(true, s.state.position, s.state.playback_speed);
    }
}

/// Advance from the playback clock and report whether the player moved or stopped.
pub fn tick(state: &SharedPlaybackState) -> bool {
    update(state, |s| {
        let previous = s.state.position;
        if let Some(deadline) = s.start_deadline {
            if Instant::now() >= deadline {
                start_playback(s);
            }
            return None;
        }
        let stopped = advance_to(s, Instant::now(), false);
        let speed_changed = stopped && s.state.playback_speed != default_playback_speed();
        if stopped {
            s.state.playing = false;
            s.state.playback_speed = default_playback_speed();
            s.clock = None;
        }
        let moved = previous != s.state.position;
        (moved || stopped).then_some(PlaybackEvent::State(StateChange {
            position: moved.then_some(PositionChange::Playback),
            playing: stopped,
            playback_speed: speed_changed,
            ..Default::default()
        }))
    })
}

/// Wake at the next nearest-frame boundary of the anchored playback clock.
pub fn next_update(state: &SharedPlaybackState, minimum_interval: Duration) -> Option<Duration> {
    assert!(
        !minimum_interval.is_zero(),
        "playback wake interval must be positive"
    );
    let s = state.borrow();
    if let Some(deadline) = s.start_deadline {
        return Some(deadline.saturating_duration_since(Instant::now()));
    }
    let anchor = s.clock?;
    let now = Instant::now();
    let elapsed = Time::from_duration(now.saturating_duration_since(anchor.1));
    let step = frame_step(s.state.frame_rate).seconds / s.state.playback_speed.abs();
    let interval = Time::from_duration(minimum_interval);
    let delay = if step < interval.seconds {
        let rate = Fraction::from(1_u64) / interval.seconds;
        let next = frame_index(elapsed, rate)
            .expect("validated refresh cadence")
            .checked_add(1)
            .expect("playback refresh index overflow");
        time_from_signed_frame(next, rate)
            .expect("validated refresh cadence")
            .saturating_sub(elapsed)
    } else {
        Time {
            seconds: s
                .state
                .position
                .signed_sub(playback_time_at(&s, anchor, now))
                .seconds
                / s.state.playback_speed
                + step / Fraction::from(2_u64),
        }
    };
    Some(
        delay
            .as_nonnegative_duration_ceil()
            .saturating_sub(now.elapsed()),
    )
}

fn set_transport(state: &SharedPlaybackState, playing: bool, speed: Option<Fraction>) {
    if let Some(speed) = speed {
        assert!(
            panko_core::fraction_is_finite(speed)
                && !shrimply_project_document::project::playback_speed_is_zero(speed),
            "playback speed must be finite and non-zero, got {speed}"
        );
    }
    update(state, |s| {
        let now = Instant::now();
        if playing {
            s.state.scrubbing = false;
        }
        let previous = s.state.position;
        advance_to(s, now, !playing);
        let moved = previous != s.state.position;
        let playing_changed = s.state.playing != playing;
        let next_speed = speed.unwrap_or_else(|| {
            if playing_changed {
                default_playback_speed()
            } else {
                s.state.playback_speed
            }
        });
        let speed_changed = s.state.playback_speed != next_speed;
        if !playing_changed && !speed_changed {
            return moved.then_some(PlaybackEvent::State(StateChange {
                position: Some(PositionChange::Playback),
                ..Default::default()
            }));
        }
        if playing_changed {
            tracing::trace!(
                "Player playing changed: {} -> {} at {}",
                s.state.playing,
                playing,
                s.state.position.as_label()
            );
        } else {
            tracing::info!(
                "Player playback speed changed: {} -> {}",
                s.state.playback_speed,
                next_speed
            );
        }
        s.state.playing = playing;
        s.state.playback_speed = next_speed;
        if playing_changed && playing && s.preview_pending {
            // Never stall the transport indefinitely on missing or remote media.
            const MAX_PREROLL: Duration = Duration::from_secs(1);
            s.start_deadline = Some(now + MAX_PREROLL);
        } else {
            reset_clock(s, now);
        }
        Some(PlaybackEvent::State(StateChange {
            position: moved.then_some(PositionChange::Playback),
            playing: playing_changed,
            playback_speed: speed_changed,
            ..Default::default()
        }))
    });
}

fn clamp_item_position(s: &mut PlaybackState) -> bool {
    if !s.item_preview || s.state.position < s.state.duration || s.state.position == Time::ZERO {
        return false;
    }
    s.state.position = last_frame_time(s.state.duration, s.state.frame_rate);
    true
}

fn seek(state: &SharedPlaybackState, requested: Time, change: PositionChange) {
    update(state, |s| {
        let previous = s.state.position;
        s.state.position = requested
            .max(Time::ZERO)
            .snapped(frame_step(s.state.frame_rate));
        clamp_item_position(s);
        if previous == s.state.position {
            return None;
        }
        tracing::trace!(
            "Player seek: {} -> {}",
            previous.as_label(),
            s.state.position.as_label()
        );
        reset_clock(s, Instant::now());
        Some(PlaybackEvent::State(StateChange {
            position: Some(change),
            ..Default::default()
        }))
    });
}

/// Advance the clock and report whether playback reached its boundary.
fn advance_to(s: &mut PlaybackState, now: Instant, stopping: bool) -> bool {
    let Some(anchor) = s.clock else { return false };
    let pos = playback_time_at(s, anchor, now)
        .max(Time::ZERO)
        .snapped(frame_step(s.state.frame_rate));
    let reverse = playback_speed_is_negative(s.state.playback_speed);
    s.state.position = if stopping {
        pos
    } else if reverse {
        pos.min(s.state.position)
    } else {
        pos.max(s.state.position)
    };
    if reverse {
        return s.state.position == Time::ZERO;
    }
    if s.state.position < s.state.duration {
        return false;
    }
    s.state.position = last_frame_time(s.state.duration, s.state.frame_rate);
    true
}

/// Unsnapped media clock used to schedule preview frames, including audio sync.
pub fn playback_clock(state: &SharedPlaybackState, now: Instant) -> Option<Time> {
    let s = state.borrow();
    Some(playback_time_at(&s, s.clock?, now))
}

fn playback_time_at(
    s: &PlaybackState,
    (origin, started_at): (Time, Instant),
    now: Instant,
) -> Time {
    #[cfg(feature = "audio")]
    if let Some(pos) = s
        .audio_player
        .upgrade()
        .and_then(|a| a.playback_time_at(now))
    {
        return pos;
    }
    origin
        .saturating_add(scaled_time_delta(
            Time::from_duration(now.saturating_duration_since(started_at)),
            s.state.playback_speed,
        ))
        .max(Time::ZERO)
}

fn reset_clock(s: &mut PlaybackState, now: Instant) {
    s.start_deadline = None;
    s.clock = s.state.playing.then_some((s.state.position, now));
}

fn frame_step(frame_rate: Fraction) -> Time {
    time_from_frame(1, frame_rate).expect("validated playback FPS must produce an exact frame step")
}

fn assert_positive(rate: Fraction, label: &str) {
    assert!(
        time_from_frame(0, rate).is_some(),
        "{label} must be positive"
    );
}

fn update(
    state: &SharedPlaybackState,
    change: impl FnOnce(&mut PlaybackState) -> Option<PlaybackEvent>,
) -> bool {
    let (event, listeners) = {
        let mut s = state.borrow_mut();
        let Some(event) = change(&mut s) else {
            return false;
        };
        s.listeners
            .retain(|(_, _, alive)| alive.as_ref().is_none_or(|a| a()));
        (event, s.listeners.clone())
    };
    let _span =
        tracing::debug_span!("player.dispatch", ?event, listener_count = listeners.len()).entered();
    let _measurement = shrimply_profiling::measure("Player / Dispatch");
    for (index, (label, listener, alive)) in listeners.into_iter().enumerate() {
        if alive.as_ref().is_some_and(|a| !a()) {
            continue;
        }
        let _listener_span = tracing::debug_span!("player.listener", label, index).entered();
        shrimply_process_reporting::crash::set_context(format!(
            "player listener begin {label} event={event:?}"
        ));
        listener(event);
        shrimply_process_reporting::crash::set_context(format!(
            "player listener end {label} event={event:?}"
        ));
    }
    true
}
