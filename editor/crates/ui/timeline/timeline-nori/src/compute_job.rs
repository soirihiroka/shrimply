use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, TryRecvError},
};

#[cfg(not(target_arch = "wasm32"))]
use crate::project::Time;

#[derive(Clone)]
pub struct CancelHandle {
    cancelled: Arc<AtomicBool>,
    active_request: Arc<Mutex<Option<shrimply_tts::CancellationToken>>>,
}

impl CancelHandle {
    pub(crate) fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            active_request: Arc::new(Mutex::new(None)),
        }
    }

    pub fn cancel(&self) {
        if self.cancelled.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Some(request) = self
            .active_request
            .lock()
            .expect("compute active request poisoned")
            .as_ref()
        {
            request.cancel();
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub(crate) fn begin_request(&self, server_url: &str) -> Result<Option<RequestGuard>, String> {
        let token = shrimply_tts::CancellationToken::new(server_url)?;
        *self
            .active_request
            .lock()
            .expect("compute active request poisoned") = Some(token.clone());
        let guard = RequestGuard {
            token,
            active_request: Arc::clone(&self.active_request),
        };
        if self.is_cancelled() {
            guard.token.cancel();
            return Ok(None);
        }
        Ok(Some(guard))
    }
}

pub(crate) struct RequestGuard {
    token: shrimply_tts::CancellationToken,
    active_request: Arc<Mutex<Option<shrimply_tts::CancellationToken>>>,
}

impl std::ops::Deref for RequestGuard {
    type Target = shrimply_tts::CancellationToken;

    fn deref(&self) -> &Self::Target {
        &self.token
    }
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        self.active_request
            .lock()
            .expect("compute active request poisoned")
            .take();
    }
}

pub(crate) enum JobMessage<P, T> {
    Progress(P),
    Done(T),
}

pub(crate) struct ActiveJob<P, T, M = ()> {
    receiver: mpsc::Receiver<JobMessage<P, T>>,
    handle: CancelHandle,
    pub revision: u64,
    pub meta: M,
}

impl<P, T, M> Drop for ActiveJob<P, T, M> {
    fn drop(&mut self) {
        self.handle.cancel();
    }
}

pub(crate) enum PollOutcome<P, T, M> {
    Idle,
    Running(Option<P>),
    Finished {
        value: T,
        revision: u64,
        #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
        meta: M,
    },
    Disconnected,
}

impl<P, T, M> ActiveJob<P, T, M> {
    pub(crate) fn new(
        receiver: mpsc::Receiver<JobMessage<P, T>>,
        handle: CancelHandle,
        revision: u64,
        meta: M,
    ) -> Self {
        Self {
            receiver,
            handle,
            revision,
            meta,
        }
    }

    pub(crate) fn poll(slot: &mut Option<Self>) -> PollOutcome<P, T, M> {
        let Some(job) = slot.as_ref() else {
            return PollOutcome::Idle;
        };
        let mut progress = None;
        let terminal = loop {
            match job.receiver.try_recv() {
                Ok(JobMessage::Progress(p)) => progress = Some(p),
                Ok(JobMessage::Done(value)) => break Some(Ok(value)),
                Err(TryRecvError::Empty) => break None,
                Err(TryRecvError::Disconnected) => break Some(Err(())),
            }
        };
        match terminal {
            None => PollOutcome::Running(progress),
            Some(Err(())) => {
                slot.take();
                PollOutcome::Disconnected
            }
            Some(Ok(value)) => {
                let job = slot.take().expect("active compute job exists");
                PollOutcome::Finished {
                    value,
                    revision: job.revision,
                    meta: job.meta,
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_duration_field(value: &str, domain: &str) -> Result<Time, String> {
    let seconds: panko_core::Fraction = value
        .parse()
        .map_err(|_| format!("Invalid {domain} duration"))?;
    if !panko_core::fraction_is_finite(seconds) {
        let mut chars = domain.chars();
        let capitalized = chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(chars).collect()
        });
        return Err(format!("{capitalized} duration must be finite"));
    }
    Ok(Time { seconds })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn validate_duration_range(
    value: Time,
    max_seconds: i64,
    label: &str,
) -> Result<(), String> {
    if value < Time::ZERO || value > Time::from_seconds(max_seconds) {
        return Err(format!(
            "{label} must be between 0 and {max_seconds} seconds"
        ));
    }
    Ok(())
}
