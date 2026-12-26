//! Synchronize native audio with the same transport events on every UI host.
use crate::{self as player_state, PlayerEvent, PositionChange, StateChange};
use shrimply_project_document::Project;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub fn connect_audio_playback(
    project: &Rc<RefCell<Project>>,
    player_state: &player_state::SharedPlayerState,
    audio_player: &Rc<shrimply_audio_engine::AudioPlayer>,
) {
    player_state.borrow_mut().audio_player = Rc::downgrade(audio_player);
    let project = Rc::downgrade(project);
    let media_player = Rc::downgrade(audio_player);
    let audio_alive = media_player.clone();
    let media_state = Rc::downgrade(player_state);
    let init = player_state::snapshot(player_state);
    let last = Cell::new((init.position, init.playing, init.playback_speed));
    player_state::connect_while_alive_named(
        player_state,
        "editor audio sync",
        move || audio_alive.strong_count() > 0,
        move |event| {
            let (Some(project), Some(player), Some(state)) = (
                project.upgrade(),
                media_player.upgrade(),
                media_state.upgrade(),
            ) else {
                return;
            };
            let snap = player_state::snapshot(&state);
            let (prev_pos, prev_playing, prev_speed) =
                last.replace((snap.position, snap.playing, snap.playback_speed));
            let audio_changed = matches!(event, PlayerEvent::Project(c) if c.audio);
            let seek = matches!(
                event,
                PlayerEvent::State(StateChange {
                    position: Some(PositionChange::Seek | PositionChange::Step),
                    ..
                })
            );
            if audio_changed {
                player.set_project(&project.borrow());
            }
            if prev_playing != snap.playing
                || (snap.playing && (seek || prev_speed != snap.playback_speed || audio_changed))
            {
                player.set_playing(
                    state.borrow().clock.is_some(),
                    snap.position,
                    snap.playback_speed,
                );
            }
            if prev_pos != snap.position && !snap.playing && seek {
                player.preview_from(snap.position);
            }
        },
    );
}
