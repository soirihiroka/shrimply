use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use panko_core::Fraction;

use shrimply_project_document::project::{Project, Time};

use super::{CHANNELS, output::TransportKind, runtime::AudioRuntime, worker::AudioCommand};

/// Initialize the application resources used by CPAL's native AAudio host.
///
/// # Safety
/// Both pointers must belong to this process and remain valid for its lifetime.
/// `context` must be a retained global reference to the Android application.
#[cfg(target_os = "android")]
pub unsafe fn initialize_android_context(
    vm: *mut std::ffi::c_void,
    context: *mut std::ffi::c_void,
) {
    static INITIALIZED: std::sync::Once = std::sync::Once::new();
    assert!(
        !vm.is_null() && !context.is_null(),
        "Android audio host requires live application resources"
    );
    INITIALIZED.call_once(|| unsafe { ndk_context::initialize_android_context(vm, context) });
    assert_eq!(
        ndk_context::android_context().vm(),
        vm,
        "Android audio VM changed"
    );
}

const SCRUB_PREVIEW_MS: u64 = 120;

#[derive(Default)]
pub struct AudioLevels {
    peaks: [AtomicU32; CHANNELS],
}

pub type SharedAudioLevels = Arc<AudioLevels>;

impl AudioLevels {
    pub fn take_peaks(&self) -> [f32; CHANNELS] {
        self.peaks
            .each_ref()
            .map(|peak| f32::from_bits(peak.swap(0, Ordering::Relaxed)))
    }

    pub(super) fn record(&self, peaks: [f32; CHANNELS]) {
        for (peak, sample) in self.peaks.iter().zip(peaks) {
            peak.fetch_max(sample.to_bits(), Ordering::Relaxed);
        }
    }
}

pub struct AudioPlayer {
    state: RefCell<PlayerState>,
    levels: SharedAudioLevels,
}

struct PlayerState {
    project: Project,
    runtime: Option<AudioRuntime>,
    failure: Option<String>,
    stopped: bool,
}

impl PlayerState {
    fn collect_failure(&mut self, report_render_error: bool) {
        let failure = self
            .runtime
            .as_ref()
            .and_then(|runtime| runtime.output.observe_failure(report_render_error));
        if let Some(failure) = failure {
            if !failure.render_error {
                self.runtime = None;
            }
            if failure.requested {
                self.failure.get_or_insert(failure.message);
            }
        }
    }

    fn runtime(&mut self, levels: &SharedAudioLevels) -> Option<&AudioRuntime> {
        self.collect_failure(false);
        if self.stopped || self.failure.is_some() {
            return None;
        }
        if self.runtime.is_none() {
            match AudioRuntime::new(&self.project, levels.clone()) {
                Ok(runtime) => {
                    self.runtime = Some(runtime);
                }
                Err(error) => {
                    tracing::error!(%error, "Could not initialize audio playback");
                    self.failure = Some(error);
                    return None;
                }
            }
        }
        self.runtime.as_ref()
    }
}

impl AudioPlayer {
    pub fn new(project: &Project, levels: SharedAudioLevels) -> Result<Self, String> {
        Ok(Self {
            state: RefCell::new(PlayerState {
                project: project.clone(),
                runtime: None,
                failure: None,
                stopped: false,
            }),
            levels,
        })
    }

    pub fn set_project(&self, project: &Project) {
        let mut state = self.state.borrow_mut();
        state.project = project.clone();
        if let Some(runtime) = &state.runtime {
            runtime.output.stop_transport();
            runtime.output.duration_frames.store(
                project.duration().as_sample_frame(runtime.sample_rate),
                Ordering::SeqCst,
            );
            runtime.send(AudioCommand::SetProject(Box::new(project.clone())));
        }
    }

    pub fn preview_from(&self, position: Time) {
        let mut state = self.state.borrow_mut();
        if position >= state.project.duration() {
            if let Some(runtime) = &state.runtime {
                runtime.output.stop_transport();
            }
            return;
        }
        let Some(runtime) = state.runtime(&self.levels) else {
            return;
        };
        let duration = runtime.output.duration_frames.load(Ordering::SeqCst);
        let frame = position.as_sample_frame(runtime.sample_rate).min(duration);
        let preview_frames = runtime.sample_rate as u64 * SCRUB_PREVIEW_MS / 1_000;
        let end_frame = frame.saturating_add(preview_frames).min(duration);
        if frame >= end_frame {
            runtime.output.stop_transport();
            return;
        }
        let transport = runtime
            .output
            .begin_transport(TransportKind::Audition, frame, end_frame);
        runtime.send(AudioCommand::Preview { frame, transport });
        runtime.start_output();
    }

    pub fn set_playing(&self, playing: bool, position: Time, speed: Fraction) {
        let mut state = self.state.borrow_mut();
        if playing {
            let Some(runtime) = state.runtime(&self.levels) else {
                return;
            };
            runtime.play_from(position, speed);
        } else if let Some(runtime) = &state.runtime {
            runtime.output.stop_transport();
            runtime.send(AudioCommand::Pause);
        }
    }

    pub fn playback_time_at(&self, now: Instant) -> Option<Time> {
        let state = self.state.borrow();
        let runtime = state.runtime.as_ref()?;
        runtime.output.playback_time_at(now, runtime.sample_rate)
    }

    pub fn stop(&self) {
        let mut state = self.state.borrow_mut();
        state.stopped = true;
        state.runtime = None;
    }

    pub fn take_failure(&self) -> Option<String> {
        let mut state = self.state.borrow_mut();
        state.collect_failure(true);
        state.failure.take()
    }
}
