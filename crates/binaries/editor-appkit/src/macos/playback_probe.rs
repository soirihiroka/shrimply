//! Hosted verification of the new-video-frame AppKit surface submission interval.
use panko_core::Time;
use shrimply_cross_ui_core::editor::EditorSession;
use shrimply_editor_state::player_state;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

struct Probe {
    ready: Instant,
    start: Option<Instant>,
    samples: Vec<u128>,
    previous: Option<(Time, Instant)>,
    finished: bool,
}

thread_local! {
    static PROBE: RefCell<Option<Probe>> = RefCell::new(
        std::env::var_os("SHRIMPLY_MAC_PLAYBACK_PROBE").map(|_| Probe {
            ready: Instant::now(),
            start: None,
            samples: Vec::new(),
            previous: None,
            finished: false,
        })
    );
}

pub(super) fn tick(session: &EditorSession) {
    PROBE.with_borrow_mut(|probe| {
        let Some(probe) = probe.as_mut().filter(|probe| !probe.finished) else {
            return;
        };
        if let Some(start) = probe.start {
            if start.elapsed() >= Duration::from_secs(22) {
                probe.samples.sort_unstable();
                println!(
                    "UI_PLAYBACK_PROBE samples={} p95_submission_interval_ns={}",
                    probe.samples.len(),
                    panko_core::percentile(&probe.samples, 95)
                );
                for (stage, p95_ns) in shrimply_preview_render_core::playback_probe_p95() {
                    println!("UI_PLAYBACK_PROFILE_STAGE {stage} p95_ns={p95_ns}");
                }
                println!(
                    "UI_PLAYBACK_PROFILE {}",
                    shrimply_preview_render_core::playback_probe_report()
                );
                probe.finished = true;
            }
        } else if probe.ready.elapsed() >= Duration::from_secs(1) {
            // Hosted verification runs in the virtual WindowServer without an audio sink.
            session.audio_player.stop();
            player_state::set_playing(&session.player_state, true);
            probe.start = Some(Instant::now());
        }
    });
}

pub(super) fn submitted(position: Time) {
    PROBE.with_borrow_mut(|probe| {
        let Some(probe) = probe.as_mut().filter(|probe| !probe.finished) else {
            return;
        };
        if probe
            .start
            .is_none_or(|start| start.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        let now = Instant::now();
        if let Some((previous, at)) = probe.previous {
            if position <= previous {
                return;
            }
            probe.samples.push(now.duration_since(at).as_nanos());
        }
        probe.previous = Some((position, now));
    });
}
