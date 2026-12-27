//! Own a non-Send model on the thread where its CUDA context was created.
use anyhow::{Context, Result};
use cudarc::{
    cublas::{result::CublasError, sys::cublasStatus_t},
    driver::{result::DriverError, sys::CUresult},
};
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};

pub fn is_out_of_memory(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<DriverError>(),
        Some(DriverError(CUresult::CUDA_ERROR_OUT_OF_MEMORY))
    ) || matches!(
        error.downcast_ref::<CublasError>(),
        Some(CublasError(cublasStatus_t::CUBLAS_STATUS_ALLOC_FAILED))
    )
}

// The graph's inner operations return tensors. On a driver failure, abort
// the entire graph immediately and preserve the typed error at its boundary.
// Never dispatch further kernels against a partially initialized tensor.
pub(super) fn abort_graph(error: impl Into<anyhow::Error>) {
    std::panic::resume_unwind(Box::new(error.into()))
}

fn run<R>(job: impl FnOnce() -> Result<R>) -> Result<R> {
    catch_unwind(AssertUnwindSafe(job)).unwrap_or_else(|payload| {
        Err(match payload.downcast::<anyhow::Error>() {
            Ok(error) => *error,
            Err(_) => anyhow::anyhow!("native worker panicked"),
        })
    })
}

type Task<M> = Box<dyn FnOnce(&mut M) -> bool + Send>;
type Session = Box<dyn FnOnce() + Send>;

// CUDA retains driver metadata for each thread that loads a module. Keep one
// empty owner per server pool thread, released when the caller thread exits.
thread_local! {
    static SPARE: Cell<Option<SyncSender<Session>>> = const { Cell::new(None) };
}

pub struct ModelThread<M> {
    jobs: Option<SyncSender<Task<M>>>,
    owner: SyncSender<Session>,
}
impl<M> Drop for ModelThread<M> {
    fn drop(&mut self) {
        drop(self.jobs.take());
        // A zero-capacity send cannot complete until the previous session
        // has returned and dropped its model, CUDA handles and allocations.
        if self.owner.send(Box::new(|| {})).is_ok() {
            let _ = SPARE.try_with(|slot| slot.set(Some(self.owner.clone())));
        }
    }
}
impl<M: 'static> ModelThread<M> {
    pub fn new(init: impl FnOnce() -> Result<M> + Send + 'static) -> Result<Self> {
        let owner = if let Some(owner) = SPARE.take() {
            owner
        } else {
            let (owner, sessions) = sync_channel::<Session>(0);
            thread::Builder::new()
                .name("native-inference".into())
                .spawn(move || {
                    for session in sessions {
                        session();
                    }
                })?;
            owner
        };
        let (tx, rx) = sync_channel::<Task<M>>(0);
        let (ready, reply) = sync_channel(0);
        owner
            .send(Box::new(move || {
                let mut model = match run(init) {
                    Ok(model) => model,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(())).is_ok() {
                    for job in rx {
                        if !job(&mut model) {
                            break;
                        }
                    }
                }
            }))
            .map_err(|_| anyhow::anyhow!("native owner terminated"))?;
        let worker = Self {
            jobs: Some(tx),
            owner,
        };
        reply.recv().context("native model startup failed")??;
        Ok(worker)
    }

    pub fn call<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut M) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        let (send, reply) = sync_channel(0);
        self.jobs
            .as_ref()
            .context("native worker stopped")?
            .send(Box::new(move |model| {
                let result = run(|| job(model));
                let ok = result.is_ok();
                send.send(result).is_ok() && ok
            }))
            .map_err(|_| anyhow::anyhow!("native worker terminated"))?;
        reply.recv().context("native inference failed")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allocation_errors_trigger_retry() {
        let err = DriverError(CUresult::CUDA_ERROR_OUT_OF_MEMORY);
        let startup = ModelThread::<()>::new(move || Err(err.into()))
            .err()
            .unwrap();
        assert!(is_out_of_memory(&startup));
        let worker = ModelThread::new(|| Ok(())).unwrap();
        let failed = worker
            .call(|_| {
                Ok(abort_graph(CublasError(
                    cublasStatus_t::CUBLAS_STATUS_ALLOC_FAILED,
                )))
            })
            .unwrap_err();
        assert!(is_out_of_memory(&failed));
        assert!(worker.call(|_| Ok(())).is_err());
        assert!(!is_out_of_memory(
            &DriverError(CUresult::CUDA_ERROR_INVALID_VALUE).into()
        ));
        assert!(!is_out_of_memory(&anyhow::anyhow!("CUDA out of memory")));
    }

    #[test]
    fn teardown_releases_the_model_before_reusing_the_owner() {
        let (send, rx) = sync_channel(1);
        struct Owner(SyncSender<thread::ThreadId>);
        impl Drop for Owner {
            fn drop(&mut self) {
                self.0.send(thread::current().id()).unwrap();
            }
        }
        let worker = ModelThread::new(move || Ok((Owner(send), thread::current().id()))).unwrap();
        let id = worker
            .call(|m| {
                assert_eq!(m.1, thread::current().id());
                Ok(m.1)
            })
            .unwrap();
        drop(worker);
        assert_eq!(rx.try_recv().unwrap(), id);
        let next = ModelThread::new(|| Ok(thread::current().id())).unwrap();
        assert_eq!(next.call(|next_id| Ok(*next_id)).unwrap(), id);
        let concurrent = ModelThread::new(|| Ok(thread::current().id())).unwrap();
        assert_ne!(concurrent.call(|other| Ok(*other)).unwrap(), id);
    }
}
