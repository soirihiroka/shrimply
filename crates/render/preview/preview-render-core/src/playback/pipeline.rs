//! Dependency-queued preview rendering and post-render analysis pipeline.
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

use shrimply_compute_client::{CancellationToken, ocr};
use shrimply_dependency_queue::DependencyQueue;
use shrimply_preview_provider_nori::accuracy::FINAL_PREVIEW_DELAY;
use shrimply_project_document::project::Time;

use crate::CompositeAccuracy;

const SETTLED_RENDER_RETRY_DELAY: Duration = Duration::from_millis(100);

pub type TextCapture = Arc<dyn Fn() -> Result<Vec<u8>, String> + Send + Sync>;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Job {
    InteractiveRender,
    AccurateDelay,
    AccurateRender,
    Settle,
    Ocr,
}

#[derive(Clone, Copy, Debug)]
enum Spec {
    Render(CompositeAccuracy),
    AccurateDelay,
    Settle,
    Ocr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Target {
    position: Time,
    revision: u64,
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

enum Active {
    Idle,
    InteractiveRender,
    AccurateDelay {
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
    Running {
        request: Request,
        server: String,
    },
    Done {
        server: String,
    },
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
    queue: DependencyQueue<Job, (), Spec>,
    active: Active,
    capture: Option<TextCapture>,
    still_since: Option<Instant>,
    ocr_enabled: bool,
    text_reset_pending: bool,
}

impl Default for Pipeline {
    fn default() -> Self {
        Self {
            target: None,
            created_at: Instant::now(),
            queue: DependencyQueue::new(),
            active: Active::Idle,
            capture: None,
            still_since: None,
            ocr_enabled: false,
            text_reset_pending: false,
        }
    }
}

impl Pipeline {
    pub(super) fn clear(&mut self) {
        self.target = None;
        self.queue = DependencyQueue::new();
        self.active = Active::Idle;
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
        self.target = Some(Target { position, revision });
        self.created_at = now;
        self.capture = None;
        self.still_since = None;
        self.text_reset_pending = true;

        let mut queue = DependencyQueue::new();
        if playing {
            queue.queue(Job::InteractiveRender, Spec::Render(accuracy), [], 1);
        } else if !accuracy.content_accurate() {
            let final_accuracy = if accuracy.local_scrub() {
                CompositeAccuracy::LOCAL_FULLY_ACCURATE
            } else {
                CompositeAccuracy::FULLY_ACCURATE
            };
            queue.queue(Job::InteractiveRender, Spec::Render(accuracy), [], 4);
            queue.queue(
                Job::AccurateDelay,
                Spec::AccurateDelay,
                [(Job::InteractiveRender, ())],
                3,
            );
            queue.queue(
                Job::AccurateRender,
                Spec::Render(final_accuracy),
                [(Job::AccurateDelay, ())],
                2,
            );
            queue.queue(Job::Settle, Spec::Settle, [(Job::AccurateRender, ())], 1);
            queue.queue(Job::Ocr, Spec::Ocr, [(Job::Settle, ())], 1);
        } else {
            queue.queue(Job::AccurateRender, Spec::Render(accuracy), [], 3);
            queue.queue(Job::Settle, Spec::Settle, [(Job::AccurateRender, ())], 2);
            queue.queue(Job::Ocr, Spec::Ocr, [(Job::Settle, ())], 1);
        }
        queue.queue_finished();

        self.queue = queue;
        self.active = Active::Idle;
        self.advance()
    }

    pub(super) fn on_loading(&mut self, position: Time, now: Instant) {
        let Some(target) = self.target else {
            return;
        };
        if target.position != position {
            return;
        }
        let retry_at = now + SETTLED_RENDER_RETRY_DELAY;
        match &mut self.active {
            Active::AccurateDelay { deadline } => {
                *deadline = (*deadline).min(retry_at);
            }
            Active::AccurateRender { retry, .. } => {
                retry.get_or_insert(retry_at);
            }
            _ => {}
        }
    }

    pub(super) fn on_frame(
        &mut self,
        position: Time,
        revision: u64,
        accuracy: CompositeAccuracy,
        settled: bool,
        capture: Option<TextCapture>,
    ) {
        let Some(target) = self.target else {
            return;
        };
        if revision < target.revision {
            return;
        }
        let accurate = accuracy.content_accurate() && settled && position == target.position;
        match self.active {
            Active::InteractiveRender => {
                if accurate {
                    self.capture = capture;
                    self.schedule_post_render();
                } else {
                    self.complete(Job::InteractiveRender);
                }
            }
            Active::AccurateDelay { .. } => {
                if accurate {
                    self.capture = capture;
                    self.schedule_post_render();
                }
            }
            Active::AccurateRender { .. } => {
                if accurate {
                    self.capture = capture;
                    self.complete(Job::AccurateRender);
                }
            }
            Active::Settle | Active::Ocr(_) | Active::Idle => {
                if position == target.position {
                    let next_capture = accurate.then_some(capture).flatten();
                    if self.capture.is_none()
                        && next_capture.is_none()
                        && matches!(self.active, Active::Idle)
                    {
                        return;
                    }
                    self.capture = next_capture;
                    self.text_reset_pending = true;
                    self.still_since = None;
                    if self.capture.is_some() {
                        self.schedule_post_render();
                    } else {
                        self.queue = DependencyQueue::new();
                        self.active = Active::Idle;
                    }
                }
            }
        }
    }

    pub(super) fn on_clear(&mut self, revision: u64) {
        let Some(target) = self.target else {
            return;
        };
        if revision < target.revision {
            return;
        }
        self.capture = None;
        self.text_reset_pending = true;
        match self.active {
            Active::InteractiveRender => {
                self.complete(Job::InteractiveRender);
            }
            Active::AccurateRender { .. } => {
                self.complete(Job::AccurateRender);
            }
            Active::Settle | Active::Ocr(_) => {
                self.queue = DependencyQueue::new();
                self.active = Active::Idle;
            }
            Active::AccurateDelay { .. } | Active::Idle => {}
        }
    }

    pub(super) fn on_error(&mut self) {
        if matches!(
            self.active,
            Active::InteractiveRender | Active::AccurateRender { .. }
        ) {
            self.queue = DependencyQueue::new();
            self.active = Active::Idle;
            self.capture = None;
            self.text_reset_pending = true;
        }
    }

    pub(super) fn poll(&mut self, env: Environment<'_>) -> Step {
        let mut step = Step::default();
        if self.text_reset_pending {
            self.text_reset_pending = false;
            step.ocr = Some(OcrUpdate::Reset);
        }
        self.ocr_enabled = env.ocr_enabled;
        if !env.visible {
            if self.target.is_some() {
                self.clear();
                self.text_reset_pending = false;
                step.ocr = Some(OcrUpdate::Reset);
            }
            return step;
        }
        let Some(target) = self.target else {
            return step;
        };
        let still = env.still && env.position == target.position && env.revision == target.revision;
        if still {
            self.still_since.get_or_insert(env.now);
        } else {
            self.still_since = None;
        }

        match &mut self.active {
            Active::AccurateDelay { deadline } if env.now >= *deadline => {
                step.render = self.complete(Job::AccurateDelay);
            }
            Active::AccurateRender { accuracy, retry }
                if retry.is_some_and(|deadline| env.now >= deadline) =>
            {
                *retry = None;
                if env.position == target.position {
                    step.render = Some((target.position, *accuracy));
                }
            }
            _ => {}
        }

        if matches!(self.active, Active::Settle) {
            if self.capture.is_none() {
                self.complete(Job::Settle);
            } else if let Some(since) = self.still_since
                && env.now.saturating_duration_since(since) >= FINAL_PREVIEW_DELAY
            {
                self.complete(Job::Settle);
            }
        }

        if let Active::Ocr(job) = &mut self.active {
            if self.capture.is_none() {
                self.complete(Job::Ocr);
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
                    self.schedule_post_render();
                    self.text_reset_pending = false;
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

    pub(super) fn next_update(&self, now: Instant) -> Option<Duration> {
        let deadline = match &self.active {
            Active::AccurateDelay { deadline } => Some(*deadline),
            Active::AccurateRender { retry, .. } => *retry,
            Active::Settle if self.capture.is_some() && self.ocr_enabled => {
                self.still_since.map(|since| since + FINAL_PREVIEW_DELAY)
            }
            _ => None,
        }?;
        Some(deadline.saturating_duration_since(now))
    }

    pub(super) fn recognizing(&self) -> bool {
        matches!(self.active, Active::Ocr(OcrJob::Running { .. }))
    }

    fn schedule_post_render(&mut self) {
        let mut queue = DependencyQueue::new();
        queue.queue(Job::Settle, Spec::Settle, [], 2);
        queue.queue(Job::Ocr, Spec::Ocr, [(Job::Settle, ())], 1);
        queue.queue_finished();
        self.queue = queue;
        self.active = Active::Idle;
        self.advance();
    }

    fn complete(&mut self, job: Job) -> Option<(Time, CompositeAccuracy)> {
        self.queue.finish(&job, &());
        self.active = Active::Idle;
        self.advance()
    }

    fn advance(&mut self) -> Option<(Time, CompositeAccuracy)> {
        if !matches!(self.active, Active::Idle) {
            return None;
        }
        let (job, spec, _) = self.queue.dequeue()?;
        match (job, spec) {
            (Job::InteractiveRender, Spec::Render(accuracy)) => {
                self.active = Active::InteractiveRender;
                self.target.map(|target| (target.position, accuracy))
            }
            (Job::AccurateDelay, Spec::AccurateDelay) => {
                self.active = Active::AccurateDelay {
                    deadline: self.created_at + FINAL_PREVIEW_DELAY,
                };
                None
            }
            (Job::AccurateRender, Spec::Render(accuracy)) => {
                self.active = Active::AccurateRender {
                    accuracy,
                    retry: None,
                };
                self.target.map(|target| (target.position, accuracy))
            }
            (Job::Settle, Spec::Settle) => {
                self.active = Active::Settle;
                None
            }
            (Job::Ocr, Spec::Ocr) => {
                self.active = Active::Ocr(OcrJob::Waiting);
                None
            }
            _ => unreachable!("preview pipeline job and spec mismatch"),
        }
    }
}

fn start_ocr(server: &str, capture: TextCapture) -> Result<Request, String> {
    let server = server.to_owned();
    let cancellation = CancellationToken::new(&server)?;
    let worker_cancellation = cancellation.clone();
    let (send, reply) = mpsc::channel();
    std::thread::Builder::new()
        .name("preview-ocr".into())
        .spawn(move || {
            if worker_cancellation.is_cancelled() {
                return;
            }
            let recognized =
                capture().and_then(|png| ocr::recognize(&server, &worker_cancellation, png));
            let _ = send.send(recognized);
        })
        .map_err(|error| format!("Could not start preview OCR: {error}"))?;
    Ok(Request {
        cancellation,
        reply,
    })
}
