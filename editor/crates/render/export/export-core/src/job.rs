//! Coalesced progress and outcomes for export dialogs.
use crate::video::{
    ExportProgress,
    progress::{self, Row},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::{sync::Notify, task::JoinHandle};

pub enum Update<T> {
    Progress { rows: Vec<Row>, cancelling: bool },
    Finished(Outcome<T>),
}

pub enum Outcome<T> {
    Complete(T),
    Cancelled,
    Failed(String),
}

pub type ProgressCallback<'a> = dyn FnMut(ExportProgress) + Send + 'a;

struct Pending<T> {
    progress: Option<ExportProgress>,
    outcome: Option<Outcome<T>>,
}

pub struct Job<T = ()> {
    cancelled: Arc<AtomicBool>,
    latest: Arc<Mutex<Pending<T>>>,
    worker: JoinHandle<()>,
    stop_setup: Arc<Notify>,
    cancellation_reported: bool,
    finished_reported: bool,
}

impl<T: Send + 'static> Job<T> {
    /// The operation constructs and owns its GPU backend on this worker.
    pub fn spawn(
        operation: impl FnOnce(Arc<AtomicBool>, &mut ProgressCallback<'_>) -> Result<T, String>
        + Send
        + 'static,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::spawn_after(
            |_| std::future::ready(Ok(())),
            move |(), cancelled, progress| operation(cancelled, progress),
            wake,
        )
    }

    pub(crate) fn spawn_after<
        I: Send + 'static,
        F: Future<Output = Result<I, String>> + Send + 'static,
    >(
        setup: impl FnOnce(Arc<AtomicBool>) -> F + Send + 'static,
        operation: impl FnOnce(I, Arc<AtomicBool>, &mut ProgressCallback<'_>) -> Result<T, String>
        + Send
        + 'static,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(Pending {
            progress: Some(ExportProgress::SettingUp("Preparing")),
            outcome: None,
        }));
        let stop_setup = Arc::new(Notify::new());
        let stop = stop_setup.clone();
        let (pending, flag) = (latest.clone(), cancelled.clone());
        let worker = shrimply_rpc::spawn(async move {
            let prepared = tokio::select! {
                result = setup(flag.clone()) => result,
                () = stop.notified() => Err("Export cancelled".into()),
            };
            let wake = Arc::new(wake);
            let result = match prepared {
                Err(error) => Err(error),
                Ok(_) if flag.load(Ordering::Acquire) => Err("Export cancelled".into()),
                Ok(input) => {
                    let (pending, flag, wake) = (pending.clone(), flag.clone(), wake.clone());
                    tokio::task::spawn_blocking(move || {
                        operation(input, flag, &mut |progress| {
                            pending.lock().expect("export progress poisoned").progress =
                                Some(progress);
                            wake();
                        })
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                }
            };
            pending.lock().expect("export progress poisoned").outcome = Some(match result {
                Ok(value) => Outcome::Complete(value),
                Err(_) if flag.load(Ordering::Acquire) => Outcome::Cancelled,
                Err(error) => Outcome::Failed(error),
            });
            wake();
        })
        .map_err(|e| format!("Start export worker: {e}"))?;
        Ok(Self {
            cancelled,
            latest,
            worker,
            stop_setup,
            cancellation_reported: false,
            finished_reported: false,
        })
    }

    pub fn poll(&mut self) -> Option<Update<T>> {
        if self.finished_reported {
            return None;
        }
        let finished = self.worker.is_finished();
        let (outcome, progress) = {
            let mut p = self.latest.lock().expect("export progress poisoned");
            (p.outcome.take(), p.progress.take())
        };
        if let Some(outcome) = outcome.or_else(|| {
            finished.then(|| Outcome::Failed("The export worker stopped unexpectedly.".into()))
        }) {
            self.finished_reported = true;
            return Some(Update::Finished(outcome));
        }
        let cancelling = self.cancelled.load(Ordering::Acquire);
        let progress = if cancelling {
            if std::mem::replace(&mut self.cancellation_reported, true) {
                return None;
            }
            ExportProgress::SettingUp("Cancelling…")
        } else {
            progress?
        };
        Some(Update::Progress {
            rows: progress::rows(progress),
            cancelling,
        })
    }
}

impl<T> Job<T> {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.stop_setup.notify_one();
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel();
    }
}
