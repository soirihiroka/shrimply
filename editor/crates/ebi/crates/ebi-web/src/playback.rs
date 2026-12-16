//! Bound outstanding browser frames and surface GPU failures to the player.
use ebi_render::wgpu;
use std::{
    future::poll_fn,
    sync::{Arc, Mutex, MutexGuard},
    task::{Poll, Waker},
};
use wasm_bindgen::JsError;

#[derive(Clone, Default)]
pub(super) struct Playback(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    submitted: usize,
    waiter: Option<Waker>,
    failure: Option<(String, bool)>,
}

impl Playback {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().expect("GPU playback lock")
    }

    pub(super) fn new(device: &wgpu::Device) -> Self {
        let playback = Self::default();
        let lost = playback.clone();
        device.set_device_lost_callback(move |_, message| {
            lost.fail(format!("Ebi GPU device lost: {message}"), true);
        });
        let errors = playback.clone();
        device.on_uncaptured_error(Arc::new(move |error| {
            let recoverable = !matches!(&error, wgpu::Error::Validation { .. });
            errors.fail(format!("Ebi GPU: {error}"), recoverable);
        }));
        playback
    }

    fn wake_with(&self, update: impl FnOnce(&mut State)) {
        let waiter = {
            let mut state = self.lock();
            update(&mut state);
            state.waiter.take()
        };
        if let Some(waiter) = waiter {
            waiter.wake();
        }
    }

    pub(super) fn fail(&self, message: String, recoverable: bool) {
        self.wake_with(|state| {
            if let Some((_, previous)) = &mut state.failure {
                *previous |= recoverable;
            } else {
                state.failure = Some((message, recoverable));
            }
        });
    }

    pub(super) fn ready(&self) -> Result<(), JsError> {
        match &self.lock().failure {
            Some((message, _)) => Err(JsError::new(message)),
            None => Ok(()),
        }
    }

    pub(super) fn needs_recovery(&self) -> bool {
        self.lock().failure.as_ref().is_some_and(|(_, r)| *r)
    }

    pub(super) async fn wait_for_slot(&self, playing: bool) -> Result<(), JsError> {
        // Triple-buffer continuous playback. Scrubbing keeps a shorter queue.
        self.wait_for_pending(if playing { 2 } else { 1 }).await
    }

    pub(super) async fn wait_for_pending(&self, pending: usize) -> Result<(), JsError> {
        poll_fn(|cx| {
            let mut state = self.lock();
            if state.submitted <= pending || state.failure.is_some() {
                Poll::Ready(())
            } else {
                state.waiter = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await;
        self.ready()
    }

    pub(super) fn presented(&self, queue: &wgpu::Queue) {
        // WebGL submits synchronously and cannot drive WebGPU queue promises.
        if cfg!(feature = "webgl") {
            return;
        }
        self.lock().submitted += 1;
        let playback = self.clone();
        queue.on_submitted_work_done(move || playback.wake_with(|s| s.submitted -= 1));
    }
}
