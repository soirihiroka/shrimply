//! Preview rendering and post-render OCR settle pipeline.
use crate::CompositeAccuracy;
use shrimply_compute_client::{CancellationToken, ocr};
use shrimply_preview_provider_nori::accuracy::FINAL_PREVIEW_DELAY;
use shrimply_project_document::project::Time;
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

const SETTLED_RENDER_RETRY_DELAY: Duration = Duration::from_millis(100);

pub type PngCapture = Arc<dyn Fn() -> Result<Vec<u8>, String> + Send + Sync>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Target {
    position: Time,
    revision: u64,
    playing: bool,
}

pub(super) struct Environment<'a> {
    pub now: Instant,
    pub visible: bool,
    pub position: Time,
    pub revision: u64,
    pub still: bool,
    pub ocr_enabled: bool,
    pub server_url: &'a str,
}

pub(super) enum OcrUpdate {
    Reset,
    Started,
    Finished {
        position: Time,
        revision: u64,
        result: Result<Vec<ocr::Line>, String>,
    },
}

#[derive(Default)]
pub(super) struct Step {
    pub render: Option<(Time, CompositeAccuracy)>,
    pub ocr: Option<OcrUpdate>,
}

enum Stage {
    Idle,
    InteractiveRender {
        follow_up: Option<CompositeAccuracy>,
    },
    AccurateDelay {
        accuracy: CompositeAccuracy,
        deadline: Instant,
    },
    AccurateRender {
        accuracy: CompositeAccuracy,
        retry: Option<Instant>,
    },
    Settle,
    Ocr(OcrJob),
}

enum OcrJob {
    Waiting,
    Running { request: Request, server: String },
    Done { server: String },
}

struct Request {
    cancellation: CancellationToken,
    reply: Receiver<Result<Vec<ocr::Line>, String>>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

pub(super) struct Pipeline {
    target: Option<Target>,
    created_at: Instant,
    stage: Stage,
    capture: Option<PngCapture>,
    still_since: Option<Instant>,
    text_reset_pending: bool,
}

impl Default for Pipeline {
    fn default() -> Self {
        Self {
            target: None,
            created_at: Instant::now(),
            stage: Stage::Idle,
            capture: None,
            still_since: None,
            text_reset_pending: false,
        }
    }
}

impl Pipeline {
    pub(super) fn clear(&mut self) {
        self.target = None;
        self.stage = Stage::Idle;
        self.capture = None;
        self.still_since = None;
        self.text_reset_pending = true;
    }

    pub(super) fn schedule(
        &mut self,
        position: Time,
        revision: u64,
        accuracy: CompositeAccuracy,
        playing: bool,
        now: Instant,
    ) -> Option<(Time, CompositeAccuracy)> {
        self.target = Some(Target {
            position,
            revision,
            playing,
        });
        self.created_at = now;
        self.capture = None;
        self.still_since = None;
        self.text_reset_pending = true;
        self.stage = if playing {
            Stage::InteractiveRender { follow_up: None }
        } else if !accuracy.content_accurate() {
            let follow_up = if accuracy.local_scrub() {
                CompositeAccuracy::LOCAL_FULLY_ACCURATE
            } else {
                CompositeAccuracy::FULLY_ACCURATE
            };
            Stage::InteractiveRender {
                follow_up: Some(follow_up),
            }
        } else {
            Stage::AccurateRender {
                accuracy,
                retry: None,
            }
        };
        Some((position, accuracy))
    }

    pub(super) fn on_loading(&mut self, position: Time, now: Instant) {
        if self.target.is_none_or(|t| t.position != position) {
            return;
        }
        let retry_at = now + SETTLED_RENDER_RETRY_DELAY;
        match &mut self.stage {
            Stage::AccurateDelay { deadline, .. } => *deadline = (*deadline).min(retry_at),
            Stage::AccurateRender { retry, .. } => {
                retry.get_or_insert(retry_at);
            }
            _ => {}
        }
    }

    fn accurate_delay(&self, accuracy: CompositeAccuracy) -> Stage {
        Stage::AccurateDelay {
            accuracy,
            deadline: self.created_at + FINAL_PREVIEW_DELAY,
        }
    }

    pub(super) fn on_frame(
        &mut self,
        position: Time,
        revision: u64,
        accuracy: CompositeAccuracy,
        settled: bool,
        capture: Option<PngCapture>,
    ) {
        let Some(target) = self
            .target
            .filter(|t| revision >= t.revision && position == t.position)
        else {
            return;
        };
        let accurate = accuracy.content_accurate() && settled;
        match self.stage {
            Stage::InteractiveRender { follow_up } => {
                if accurate && !target.playing {
                    self.capture = capture;
                    self.stage = Stage::Settle;
                } else if let Some(accuracy) = follow_up {
                    self.stage = self.accurate_delay(accuracy);
                } else {
                    self.stage = Stage::Idle;
                }
            }
            Stage::AccurateDelay { .. } if accurate && !target.playing => {
                self.capture = capture;
                self.stage = Stage::Settle;
            }
            Stage::AccurateRender { .. } if accurate => {
                self.capture = capture;
                self.stage = Stage::Settle;
            }
            Stage::Settle | Stage::Ocr(_) | Stage::Idle if !target.playing => {
                let next_capture = accurate.then_some(capture).flatten();
                if self.capture.is_none()
                    && next_capture.is_none()
                    && matches!(self.stage, Stage::Idle)
                {
                    return;
                }
                self.capture = next_capture;
                self.text_reset_pending = true;
                self.still_since = None;
                self.stage = if self.capture.is_some() {
                    Stage::Settle
                } else {
                    Stage::Idle
                };
            }
            _ => {}
        }
    }

    pub(super) fn on_clear(&mut self, position: Time, revision: u64) {
        if self
            .target
            .is_none_or(|t| revision < t.revision || position != t.position)
        {
            return;
        }
        self.capture = None;
        self.text_reset_pending = true;
        match self.stage {
            Stage::InteractiveRender {
                follow_up: Some(accuracy),
            } => {
                self.stage = self.accurate_delay(accuracy);
            }
            Stage::AccurateDelay { .. } => {}
            _ => {
                self.stage = Stage::Idle;
            }
        }
    }

    pub(super) fn on_error(&mut self) {
        match &mut self.stage {
            Stage::InteractiveRender { follow_up } => {
                let follow_up = *follow_up;
                self.stage = match follow_up {
                    Some(accuracy) => self.accurate_delay(accuracy),
                    None => Stage::Idle,
                };
            }
            Stage::AccurateRender { retry, .. } => *retry = None,
            _ => {}
        }
    }

    pub(super) fn poll(&mut self, env: Environment<'_>) -> Step {
        let mut step = Step::default();
        if self.text_reset_pending {
            self.text_reset_pending = false;
            step.ocr = Some(OcrUpdate::Reset);
        }
        let Some(target) = self.target.filter(|_| env.visible) else {
            return step;
        };
        let still = env.still && env.position == target.position && env.revision == target.revision;
        self.still_since = still.then(|| self.still_since.unwrap_or(env.now));

        match &mut self.stage {
            Stage::AccurateDelay { accuracy, deadline } if env.now >= *deadline => {
                let accuracy = *accuracy;
                self.stage = Stage::AccurateRender {
                    accuracy,
                    retry: None,
                };
                step.render = Some((target.position, accuracy));
            }
            Stage::AccurateRender { accuracy, retry }
                if retry.is_some_and(|deadline| env.now >= deadline) =>
            {
                *retry = None;
                if env.position == target.position {
                    step.render = Some((target.position, *accuracy));
                }
            }
            Stage::Settle => {
                if self.capture.is_none() {
                    self.stage = Stage::Idle;
                } else if self.still_since.is_some_and(|since| {
                    env.now.saturating_duration_since(since) >= FINAL_PREVIEW_DELAY
                }) {
                    self.stage = Stage::Ocr(OcrJob::Waiting);
                }
            }
            _ => {}
        }

        if let Stage::Ocr(job) = &mut self.stage {
            if self.capture.is_none() {
                self.stage = Stage::Idle;
                return step;
            }
            if !env.ocr_enabled {
                if !matches!(job, OcrJob::Waiting) {
                    *job = OcrJob::Waiting;
                    step.ocr = Some(OcrUpdate::Reset);
                }
                return step;
            }
            if !still {
                if !matches!(job, OcrJob::Done { .. }) {
                    let was_running = matches!(job, OcrJob::Running { .. });
                    self.stage = Stage::Settle;
                    if was_running {
                        step.ocr = Some(OcrUpdate::Reset);
                    }
                }
                return step;
            }
            let server_changed = match job {
                OcrJob::Waiting => false,
                OcrJob::Running { server, .. } | OcrJob::Done { server } => {
                    server != env.server_url
                }
            };
            if server_changed {
                *job = OcrJob::Waiting;
                step.ocr = Some(OcrUpdate::Reset);
            }
            match job {
                OcrJob::Waiting => {
                    let capture = self.capture.clone().expect("OCR capture present");
                    match start_ocr(env.server_url, capture) {
                        Ok(request) => {
                            *job = OcrJob::Running {
                                request,
                                server: env.server_url.to_owned(),
                            };
                            step.ocr = Some(OcrUpdate::Started);
                        }
                        Err(error) => {
                            *job = OcrJob::Done {
                                server: env.server_url.to_owned(),
                            };
                            step.ocr = Some(OcrUpdate::Finished {
                                position: target.position,
                                revision: target.revision,
                                result: Err(error),
                            });
                        }
                    }
                }
                OcrJob::Running { request, server } => {
                    let outcome = match request.reply.try_recv() {
                        Ok(lines) => lines,
                        Err(TryRecvError::Empty) => return step,
                        Err(TryRecvError::Disconnected) => Err("Preview OCR worker stopped".into()),
                    };
                    let server = std::mem::take(server);
                    *job = OcrJob::Done { server };
                    step.ocr = Some(OcrUpdate::Finished {
                        position: target.position,
                        revision: target.revision,
                        result: outcome,
                    });
                }
                OcrJob::Done { .. } => {}
            }
        }
        step
    }

    pub(super) fn recognizing(&self) -> bool {
        matches!(self.stage, Stage::Ocr(OcrJob::Running { .. }))
    }
}

fn start_ocr(server: &str, capture: PngCapture) -> Result<Request, String> {
    let server = server.to_owned();
    let cancellation = CancellationToken::new(&server)?;
    let worker_cancellation = cancellation.clone();
    let (send, reply) = mpsc::channel();
    shrimply_rpc::spawn(async move {
        if worker_cancellation.is_cancelled() {
            return;
        }
        let captured = tokio::task::spawn_blocking(move || capture())
            .await
            .map_err(|error| format!("Preview OCR capture failed: {error}"))
            .and_then(|result| result);
        let result = match captured {
            Ok(png) => ocr::recognize(&server, &worker_cancellation, png).await,
            Err(error) => Err(error),
        };
        let _ = send.send(result);
    })
    .map_err(|error| format!("Could not start preview OCR: {error}"))?;
    Ok(Request {
        cancellation,
        reply,
    })
}
