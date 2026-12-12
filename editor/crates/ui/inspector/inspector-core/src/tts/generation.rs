use std::sync::mpsc::{self, Receiver, TryRecvError};

use shrimply_compute_client::CancellationToken;
use shrimply_tts::{TtsModel, TtsSettings};

use super::TtsGeneration;

pub enum GenerationEvent {
    Progress(String),
    Done(Result<TtsGeneration, String>),
}

/// UI-independent generation worker. Keep this alive across inspector rebuilds
/// and poll it on the platform's normal UI timer.
pub struct GenerationTask {
    cancellation: CancellationToken,
    receiver: Option<Receiver<GenerationEvent>>,
}

impl GenerationTask {
    /// Call before dispatching work: the output directory belongs to the
    /// project active at invocation, even if another project is opened later.
    pub fn start(server_url: &str, model: TtsModel, settings: TtsSettings) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        let directory = shrimply_project_document::project::project_directory();
        let cancellation = CancellationToken::new(server_url)?;
        let worker_cancellation = cancellation.clone();
        let server_url = server_url.to_string();
        let (sender, receiver) = mpsc::channel();
        let messages = sender.clone();
        let token = cancellation.clone();
        let progress = move |message: &str| {
            messages
                .send(GenerationEvent::Progress(message.to_string()))
                .is_ok()
                && !token.is_cancelled()
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let result = super::generate_in(
                &directory,
                &server_url,
                &worker_cancellation,
                &model,
                &settings,
                progress,
            );
            let _ = sender.send(GenerationEvent::Done(result));
        });
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            let result = async {
                let request = shrimply_tts::speech_request(&model, &settings)?;
                let speech = shrimply_tts::synthesize_async(
                    &server_url,
                    &worker_cancellation,
                    &request,
                    progress,
                )
                .await?;
                let audio = hound::WavReader::new(&speech.wav[..]).map_err(|e| e.to_string())?;
                let duration = shrimply_project_document::project::Time::from_fraction(
                    audio.duration().into(),
                    audio.spec().sample_rate.into(),
                );
                let file = shrimply_project_document::project::Asset::from_bytes(
                    format!("{}-{}.wav", request.filename, uuid::Uuid::new_v4()),
                    speech.wav,
                );
                Ok(TtsGeneration {
                    audio: super::GeneratedWav { file, duration },
                    speed_factor: speech.speed_factor,
                })
            }
            .await;
            let _ = sender.send(GenerationEvent::Done(result));
        });
        Ok(Self {
            cancellation,
            receiver: Some(receiver),
        })
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancellation.is_cancelled()
    }

    /// Empty means the worker is still running, or its one terminal event has
    /// already been consumed. A disconnected worker produces a terminal error.
    pub fn poll(&mut self) -> Option<GenerationEvent> {
        let message = self.receiver.as_ref()?.try_recv();
        match message {
            Ok(event @ GenerationEvent::Progress(_)) => Some(event),
            Ok(GenerationEvent::Done(result)) => {
                self.receiver = None;
                let result = result.and_then(|generation| {
                    if self.is_cancelled() {
                        Err("Cancelled".to_string())
                    } else {
                        Ok(generation)
                    }
                });
                Some(GenerationEvent::Done(result))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                Some(GenerationEvent::Done(Err(
                    "Generation worker stopped unexpectedly".to_string(),
                )))
            }
        }
    }
}

impl Drop for GenerationTask {
    fn drop(&mut self) {
        if self.receiver.is_some() {
            self.cancel();
        }
    }
}
