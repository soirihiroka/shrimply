//! Coalesced progress and outcomes for export dialogs.
use crate::video::{
    ExportProgress,
    progress::{self, Row},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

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
    worker: Option<JoinHandle<()>>,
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
        let cancelled = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(Pending {
            progress: Some(ExportProgress::SettingUp("Preparing")),
            outcome: None,
        }));
        let (pending, flag) = (latest.clone(), cancelled.clone());
        let worker = std::thread::Builder::new()
            .name("shrimply-export".into())
            .spawn(move || {
                let result = operation(flag.clone(), &mut |progress| {
                    pending.lock().expect("export progress poisoned").progress = Some(progress);
                    wake();
                });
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
            worker: Some(worker),
            cancellation_reported: false,
            finished_reported: false,
        })
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn poll(&mut self) -> Option<Update<T>> {
        if self.finished_reported {
            return None;
        }
        let panicked = self.worker.as_ref().is_some_and(JoinHandle::is_finished)
            && self
                .worker
                .take()
                .expect("finished export worker")
                .join()
                .is_err();
        let (outcome, progress) = {
            let mut p = self.latest.lock().expect("export progress poisoned");
            (p.outcome.take(), p.progress.take())
        };
        if let Some(outcome) = outcome.or_else(|| {
            panicked.then(|| Outcome::Failed("The export worker stopped unexpectedly.".into()))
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

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
