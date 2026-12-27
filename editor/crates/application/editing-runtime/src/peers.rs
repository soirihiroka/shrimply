use std::{
    cell::RefCell,
    collections::BTreeMap,
    time::{Duration, Instant},
};

use panko_core::Time;
use serde_json::{Value, json};
use shrimply_editing_api::protocol::{Presence, ScopeRef};
use tokio::sync::oneshot;
use uuid::Uuid;

use super::{Project, SharedPlaybackState, SharedSelectionState, playback_state, selection_state};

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
    player: &SharedPlaybackState,
    selection: &SharedSelectionState,
    project: &Project,
) -> Presence {
    let player = playback_state::snapshot(player);
    let scope = selection_state::active_scope(selection);
    let frame = panko_core::frame_index(player.position, project.fps);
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
pub(super) struct Peers(BTreeMap<Uuid, Peer>);

struct Peer {
    observed: Instant,
    presence: Presence,
    performance: Option<Value>,
    seek: Option<(Uuid, Time, oneshot::Sender<()>)>,
}

// Commands run serially. Presence has its own queue and can acknowledge the
// seek while the command waits, without moving other editors' playheads.
pub(super) async fn seek(
    peers: &RefCell<Peers>,
    editor_id: Option<Uuid>,
    position: Time,
) -> Result<Option<Uuid>, String> {
    let (id, applied) = {
        let mut peers = peers.borrow_mut();
        peers.expire();
        let id = match editor_id {
            Some(id) => id,
            None if peers.0.len() > 1 => {
                return Err(
                    "Several editors are attached. Choose --editor-id from player performance"
                        .into(),
                );
            }
            None => {
                let Some(&id) = peers.0.keys().next() else {
                    return Ok(None);
                };
                id
            }
        };
        let editor = peers
            .0
            .get_mut(&id)
            .ok_or("The requested editor is not attached")?;
        let (send, receive) = oneshot::channel();
        editor.seek = Some((Uuid::new_v4(), position, send));
        (id, receive)
    };
    tokio::time::timeout(PEER_TTL, applied)
        .await
        .map_err(|_| "Editor did not acknowledge the seek")?
        .map_err(|_| "Editor disconnected during the seek")?;
    Ok(Some(id))
}

impl Peers {
    pub(super) fn update(
        &mut self,
        presence: Presence,
        performance: Option<Value>,
        applied_seek: Option<Uuid>,
    ) -> Option<(Uuid, Time)> {
        let observed = Instant::now();
        let mut next = Peer {
            observed,
            presence,
            performance,
            seek: None,
        };
        let mut seek = None;
        if let Some(peer) = self.0.get_mut(&next.presence.id)
            && observed.duration_since(peer.observed) < PEER_TTL
        {
            next.performance = next.performance.or_else(|| peer.performance.take());
            if let Some((id, position, applied)) = peer.seek.take() {
                if applied_seek == Some(id) {
                    let _ = applied.send(());
                } else if !applied.is_closed() {
                    next.seek = Some((id, position, applied));
                    seek = Some((id, position));
                }
            }
        }
        self.0.insert(next.presence.id, next);
        seek
    }

    pub(super) fn active(&mut self) -> Vec<Presence> {
        self.expire();
        self.0.values().map(|peer| peer.presence.clone()).collect()
    }

    pub(super) fn performance(&mut self) -> Value {
        self.expire();
        let editors: Vec<_> = self
            .0
            .iter()
            .filter_map(|(id, peer)| {
                let report = peer.performance.as_ref()?;
                Some(json!({"editor_id": id, "report": report}))
            })
            .collect();
        json!({"editors": editors})
    }

    fn expire(&mut self) {
        let now = Instant::now();
        self.0
            .retain(|_, peer| now.duration_since(peer.observed) < PEER_TTL);
    }
}
