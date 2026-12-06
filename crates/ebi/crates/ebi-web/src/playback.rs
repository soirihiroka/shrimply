//! Bound outstanding browser frames and surface WebGPU failures to the player.
use ebi_render::wgpu;
use std::{
    future::poll_fn,
    sync::{Arc, Mutex},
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
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let playback = Self::default();
        let lost = playback.clone();
        device.set_device_lost_callback(move |_, message| {
            lost.fail(format!("Ebi WebGPU device lost: {message}"), true);
        });
        let errors = playback.clone();
        device.on_uncaptured_error(Arc::new(move |error| {
            let recoverable = !matches!(&error, wgpu::Error::Validation { .. });
            errors.fail(format!("Ebi WebGPU: {error}"), recoverable);
        }));
        playback
    }

    pub(super) fn fail(&self, message: String, recoverable: bool) {
        let mut state = self.0.lock().expect("WebGPU playback lock");
        if let Some((_, previous)) = &mut state.failure {
            *previous |= recoverable;
        } else {
            state.failure = Some((message, recoverable));
        }
        let waiter = state.waiter.take();
        drop(state);
        if let Some(waiter) = waiter {
            waiter.wake();
        }
    }

    pub(super) fn ready(&self) -> Result<(), JsError> {
        match &self.0.lock().expect("WebGPU playback lock").failure {
            Some((message, _)) => Err(JsError::new(message)),
            None => Ok(()),
        }
    }

    pub(super) fn needs_recovery(&self) -> bool {
        self.0
            .lock()
            .expect("WebGPU playback lock")
            .failure
            .as_ref()
            .is_some_and(|(_, recoverable)| *recoverable)
    }

    pub(super) async fn wait_for_slot(&self, playing: bool) -> Result<(), JsError> {
        // Triple-buffer continuous playback. Scrubbing keeps a shorter queue.
        let in_flight_frames = if playing { 3 } else { 2 };
        self.wait_for_pending(in_flight_frames - 1).await
    }

    pub(super) async fn wait_for_pending(&self, pending: usize) -> Result<(), JsError> {
        poll_fn(|context| {
            let mut state = self.0.lock().expect("WebGPU playback lock");
            if state.submitted <= pending || state.failure.is_some() {
                Poll::Ready(())
            } else {
                state.waiter = Some(context.waker().clone());
                Poll::Pending
            }
        })
        .await;
        self.ready()
    }

    pub(super) fn presented(&self, queue: &wgpu::Queue) {
        self.0.lock().expect("WebGPU playback lock").submitted += 1;
        let state = self.0.clone();
        queue.on_submitted_work_done(move || {
            let mut state = state.lock().expect("WebGPU playback lock");
            state.submitted -= 1;
            let waiter = state.waiter.take();
            drop(state);
            if let Some(waiter) = waiter {
                waiter.wake();
            }
        });
    }
}
