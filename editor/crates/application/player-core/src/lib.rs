#[cfg(feature = "audio")]
mod audio;
#[cfg(feature = "audio")]
pub use audio::connect_audio_playback;

use std::cell::RefCell;
use std::rc::Rc;
use web_time::{Duration, Instant};

use panko_core::{Fraction, frame_index, time_from_frame, time_from_signed_frame};
use shrimply_project_document::project::{
    ItemAddress, SequenceScopeId, Time, TrackAddress, default_playback_speed, scaled_time_delta,
};

pub type SharedPlayerState = Rc<RefCell<PlayerState>>;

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
pub enum PlayerEvent {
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
    Rc<dyn Fn(PlayerEvent)>,
    Option<Rc<dyn Fn() -> bool>>,
);

pub struct PlayerState {
    state: Snapshot,
    clock: Option<(Time, Instant)>,
    #[cfg(feature = "audio")]
    audio_player: std::rc::Weak<shrimply_audio_engine::AudioPlayer>,
    listeners: Vec<ListenerEntry>,
    collaborators: Rc<[Collaborator]>,
}

pub fn new(duration: Time, frame_rate: Fraction) -> SharedPlayerState {
    assert_positive(frame_rate, "playback frame rate");
    Rc::new(RefCell::new(PlayerState {
        state: Snapshot {
            position: Time::ZERO,
            duration: duration.max(Time::ZERO),
            frame_rate,
            playing: false,
            scrubbing: false,
            playback_speed: default_playback_speed(),
            revision: 0,
        },
        clock: None,
        #[cfg(feature = "audio")]
        audio_player: std::rc::Weak::new(),
        listeners: Vec::new(),
        collaborators: Rc::from([]),
    }))
}

pub fn connect_named(
    state: &SharedPlayerState,
    label: &'static str,
    listener: impl Fn(PlayerEvent) + 'static,
) {
    state
        .borrow_mut()
        .listeners
        .push((label, Rc::new(listener), None));
}

pub fn connect_while_alive_named(
    state: &SharedPlayerState,
    label: &'static str,
    alive: impl Fn() -> bool + 'static,
    listener: impl Fn(PlayerEvent) + 'static,
) {
    state
        .borrow_mut()
        .listeners
        .push((label, Rc::new(listener), Some(Rc::new(alive))));
}

pub fn snapshot(state: &SharedPlayerState) -> Snapshot {
    state.borrow().state
}

pub fn collaborators(state: &SharedPlayerState) -> Rc<[Collaborator]> {
    state.borrow().collaborators.clone()
}

pub fn set_collaborators(state: &SharedPlayerState, collaborators: Vec<Collaborator>) {
    update(state, |s| {
        (s.collaborators.as_ref() != collaborators.as_slice()).then(|| {
            s.collaborators = collaborators.into();
            PlayerEvent::Presence
        })
    });
}

pub fn current_time(state: &SharedPlayerState) -> Time {
    state.borrow().state.position
}

pub fn refresh_project(state: &SharedPlayerState, change: ProjectChange) {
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
        if change.audio {
            reset_clock(s, now);
        }
        s.state.revision = s.state.revision.wrapping_add(1);
        Some(PlayerEvent::Project(change))
    });
}

pub fn seek_time(state: &SharedPlayerState, requested: Time) {
    seek(state, requested, PositionChange::Seek);
}

pub fn seek_step(state: &SharedPlayerState, requested: Time) {
    seek(state, requested, PositionChange::Step);
}

pub fn step_frames(state: &SharedPlayerState, delta: i32) {
    let snap = snapshot(state);
    let target = frame_index(snap.position, snap.frame_rate)
        .unwrap_or(0)
        .saturating_add(i64::from(delta))
        .max(0);
    if let Some(pos) = time_from_signed_frame(target, snap.frame_rate) {
        seek_step(state, pos);
    }
}

pub fn set_scrubbing(state: &SharedPlayerState, scrubbing: bool) {
    state.borrow_mut().state.scrubbing = scrubbing;
}

pub fn set_duration(state: &SharedPlayerState, duration: Time) {
    update(state, |s| {
        let duration = duration.max(Time::ZERO);
        (s.state.duration != duration).then(|| {
            s.state.duration = duration;
            PlayerEvent::State(StateChange {
                duration: true,
                ..Default::default()
            })
        })
    });
}

pub fn set_playing(state: &SharedPlayerState, playing: bool) {
    set_transport(state, playing, None);
}

pub fn toggle_playing(state: &SharedPlayerState) {
    let playing = state.borrow().state.playing;
    set_playing(state, !playing);
}

pub fn step_playback_speed_forward(state: &SharedPlayerState) {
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

pub fn step_playback_speed_reverse(state: &SharedPlayerState) {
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

pub fn tick(state: &SharedPlayerState) {
    update(state, |s| {
        let moved = advance_to(s, Instant::now(), false);
        let reverse_stopped = s.state.playing
            && shrimply_project_document::project::playback_speed_is_negative(
                s.state.playback_speed,
            )
            && s.state.position <= Time::ZERO;
        if reverse_stopped {
            s.state.playing = false;
            s.state.playback_speed = default_playback_speed();
            s.clock = None;
            return Some(PlayerEvent::State(StateChange {
                position: moved.then_some(PositionChange::Playback),
                playing: true,
                playback_speed: true,
                ..Default::default()
            }));
        }
        moved.then_some(PlayerEvent::State(StateChange {
            position: Some(PositionChange::Playback),
            ..Default::default()
        }))
    });
}

/// Wake at the next nearest-frame boundary of the anchored playback clock.
pub fn next_update(state: &SharedPlayerState, minimum_interval: Duration) -> Option<Duration> {
    assert!(
        !minimum_interval.is_zero(),
        "playback wake interval must be positive"
    );
    let s = state.borrow();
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

fn set_transport(state: &SharedPlayerState, playing: bool, speed: Option<Fraction>) {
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
        let moved = advance_to(s, now, !playing);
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
            return moved.then_some(PlayerEvent::State(StateChange {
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
        reset_clock(s, now);
        Some(PlayerEvent::State(StateChange {
            position: moved.then_some(PositionChange::Playback),
            playing: playing_changed,
            playback_speed: speed_changed,
            ..Default::default()
        }))
    });
}

fn seek(state: &SharedPlayerState, requested: Time, change: PositionChange) {
    update(state, |s| {
        let position = requested
            .max(Time::ZERO)
            .snapped(frame_step(s.state.frame_rate));
        if s.state.position == position {
            return None;
        }
        tracing::trace!(
            "Player seek: {} -> {}",
            s.state.position.as_label(),
            position.as_label()
        );
        s.state.position = position;
        reset_clock(s, Instant::now());
        Some(PlayerEvent::State(StateChange {
            position: Some(change),
            ..Default::default()
        }))
    });
}

fn advance_to(s: &mut PlayerState, now: Instant, stopping: bool) -> bool {
    let Some(anchor) = s.clock else { return false };
    let pos = playback_time_at(s, anchor, now)
        .max(Time::ZERO)
        .snapped(frame_step(s.state.frame_rate));
    let pos = if stopping {
        pos
    } else if shrimply_project_document::project::playback_speed_is_negative(s.state.playback_speed)
    {
        pos.min(s.state.position)
    } else {
        pos.max(s.state.position)
    };
    std::mem::replace(&mut s.state.position, pos) != pos
}

fn playback_time_at(s: &PlayerState, (origin, started_at): (Time, Instant), now: Instant) -> Time {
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

fn reset_clock(s: &mut PlayerState, now: Instant) {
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

fn update(state: &SharedPlayerState, change: impl FnOnce(&mut PlayerState) -> Option<PlayerEvent>) {
    let (event, listeners) = {
        let mut s = state.borrow_mut();
        let Some(event) = change(&mut s) else { return };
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
}
