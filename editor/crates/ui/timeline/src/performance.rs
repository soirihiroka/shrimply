use shrimply_playback::{self as playback_state, SharedPlaybackState};
use shrimply_playback_performance as playback_performance;
use shrimply_project_document::project::Project;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

pub(super) struct State {
    collector: playback_performance::SharedCollector,
    updates: async_channel::Receiver<()>,
    drawn_clip_cache: Arc<[(u128, playback_performance::ClipCacheState)]>,
    _lifetime: Rc<()>,
    player: std::rc::Weak<RefCell<playback_state::PlaybackState>>,
}

impl State {
    pub(super) fn new(
        project: Rc<RefCell<Project>>,
        player: SharedPlaybackState,
        collector: playback_performance::SharedCollector,
    ) -> Self {
        let initial = playback_state::snapshot(&player);
        let last_position = Rc::new(Cell::new(initial.position));
        let last_playing = Rc::new(Cell::new(initial.playing));
        let lifetime = Rc::new(());
        let alive = Rc::downgrade(&lifetime);
        let weak_player = Rc::downgrade(&player);
        let listener_player = weak_player.clone();
        let listener_collector = collector.clone();
        playback_state::connect_while_alive_named(
            &player,
            "timeline performance",
            move || alive.strong_count() > 0,
            move |event| {
                let Some(player) = listener_player.upgrade() else {
                    return;
                };
                let snapshot = playback_state::snapshot(&player);
                let position_changed = last_position.get() != snapshot.position;
                let playing_changed = last_playing.get() != snapshot.playing;
                let natural_playback = matches!(
                    event,
                    playback_state::PlaybackEvent::State(playback_state::StateChange {
                        position: Some(playback_state::PositionChange::Playback),
                        ..
                    })
                );
                let speed_changed = matches!(event, playback_state::PlaybackEvent::State(change) if change.playback_speed);
                if snapshot.playing
                    && (playing_changed || speed_changed || position_changed && !natural_playback)
                {
                    playback_performance::begin_playback(
                        &listener_collector,
                        playing_changed.then_some(snapshot.position),
                        snapshot.playback_speed,
                    );
                } else if playing_changed {
                    playback_performance::end_playback(&listener_collector, snapshot.position);
                }
                if matches!(event, playback_state::PlaybackEvent::Project(change) if change.video) {
                    playback_performance::set_project(
                        &listener_collector,
                        Arc::new(project.borrow().clone()),
                    );
                }
                last_position.set(snapshot.position);
                last_playing.set(snapshot.playing);
            },
        );
        if initial.playing {
            playback_performance::begin_playback(
                &collector,
                Some(initial.position),
                initial.playback_speed,
            );
        }
        Self {
            updates: playback_performance::subscribe(&collector),
            drawn_clip_cache: Arc::default(),
            collector,
            _lifetime: lifetime,
            player: weak_player,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn set_wake(&self, wake: std::sync::Weak<dyn Fn() + Send + Sync>) {
        let updates = playback_performance::subscribe(&self.collector);
        std::thread::Builder::new()
            .name("timeline-performance-wake".into())
            .spawn(move || {
                while updates.recv_blocking().is_ok() {
                    let Some(wake) = wake.upgrade() else {
                        break;
                    };
                    wake();
                }
            })
            .expect("start timeline performance notification");
    }

    pub(super) fn snapshot(&self) -> Arc<playback_performance::Snapshot> {
        playback_performance::snapshot(&self.collector)
    }

    pub(super) fn mark_clip_cache_drawn(
        &mut self,
        clip_cache: &Arc<[(u128, playback_performance::ClipCacheState)]>,
    ) {
        if !Arc::ptr_eq(&self.drawn_clip_cache, clip_cache) {
            self.drawn_clip_cache = Arc::clone(clip_cache);
        }
    }

    pub(super) fn clip_cache_changed(&self, snapshot: &playback_performance::Snapshot) -> bool {
        !Arc::ptr_eq(&self.drawn_clip_cache, &snapshot.clip_cache)
            && self.drawn_clip_cache != snapshot.clip_cache
    }

    pub(super) fn updated(&self) -> bool {
        let mut updated = false;
        while self.updates.try_recv().is_ok() {
            updated = true;
        }
        updated
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(player) = self.player.upgrade() {
            let snapshot = playback_state::snapshot(&player);
            if snapshot.playing {
                playback_performance::end_playback(&self.collector, snapshot.position);
            }
        }
    }
}
