use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use shrimply_editing_api::protocol::{Presence, ScopeRef};
use uuid::Uuid;

use super::{Project, SharedPlayerState, SharedSelectionState, player_state, selection_state};

const PEER_TTL: Duration = Duration::from_secs(3);

pub(super) fn local_name() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .filter(|name| !name.trim().is_empty() && name.len() <= 128)
        .unwrap_or_else(|| "Shrimply".into())
}

pub(super) fn capture(
    id: Uuid,
    name: &str,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    project: &Project,
) -> Presence {
    let player = player_state::snapshot(player);
    let scope = selection_state::active_scope(selection);
    let frame = shrimply_math_core::frame_index(player.position, project.fps);
    Presence {
        id,
        name: name.to_owned(),
        position: player.position,
        playing: player.playing,
        scrubbing: player.scrubbing,
        scope: ScopeRef {
            sequence_path: scope.instance_ids().to_vec(),
        },
        clips: selection_state::selected_item_addresses(selection, project),
        tracks: selection_state::selected_track_addresses(selection, project),
        playing_live: if (player.playing || player.scrubbing)
            && let Some(frame) = frame
        {
            project
                .live_clip_placements()
                .into_iter()
                .filter(|clip| {
                    clip.state.needs_recording()
                        && clip
                            .address
                            .sequence_path()
                            .starts_with(scope.instance_ids())
                        && clip.visible_start <= player.position
                        && player.position < clip.visible_end
                })
                .map(|clip| shrimply_project_protocol::LivePlaybackClaim {
                    item_id: clip.address.item_id(),
                    sequence_path: clip.address.sequence_path().to_vec(),
                    frame,
                })
                .collect()
        } else {
            Vec::new()
        },
    }
}

#[derive(Default)]
pub(super) struct Peers(BTreeMap<Uuid, (Instant, Presence)>);

impl Peers {
    pub(super) fn update(&mut self, presence: Presence) {
        self.0.insert(presence.id, (Instant::now(), presence));
    }

    pub(super) fn active(&mut self) -> Vec<Presence> {
        let now = Instant::now();
        self.0.retain(|_, (observed, _)| now - *observed < PEER_TTL);
        self.0
            .values()
            .map(|(_, presence)| presence.clone())
            .collect()
    }
}
