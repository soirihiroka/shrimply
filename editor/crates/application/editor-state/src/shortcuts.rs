use crate::{player_state, preferences::shortcuts::Command};

pub fn playback(player: &player_state::SharedPlayerState, command: Command) {
    match command {
        Command::PlayPause => player_state::toggle_playing(player),
        Command::StepPlayback => player_state::step_playback_speed_forward(player),
        Command::PreviousFrame => player_state::step_frames(player, -1),
        Command::NextFrame => player_state::step_frames(player, 1),
        _ => unreachable!("playback shortcut"),
    }
}
