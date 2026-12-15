use futures_util::{StreamExt, future::BoxFuture};
use shrimply_resource_pipeline::process::{self, ProcessContext, ProcessTask};
use std::sync::OnceLock;

type Job = BoxFuture<'static, ()>;

/// A graph may wait on a dynamically discovered input. Give those inputs their
/// own admission slots so even a full queue of waiting graphs can make progress.
pub(super) struct Queue {
    jobs: async_channel::Sender<Job>,
    pub(super) inputs: async_channel::Sender<Job>,
}

pub(super) fn queue() -> &'static Queue {
    static QUEUE: OnceLock<Queue> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (jobs, work) = async_channel::unbounded::<Job>();
        let (inputs, loads) = async_channel::unbounded::<Job>();
        let limit = std::thread::available_parallelism()
            .map_or(2, usize::from)
            .clamp(2, 8);
        for receiver in [work, loads] {
            shrimply_rpc::spawn(receiver.for_each_concurrent(limit, |job| job))
                .expect("start async dependency queue");
        }
        Queue { jobs, inputs }
    })
}

pub fn enqueue<T, F>(
    label: impl Into<String>,
    work: impl FnOnce(ProcessContext) -> F + Send + 'static,
) -> ProcessTask<T>
where
    T: Send + 'static,
    F: Future<Output = Result<T, String>> + Send + 'static,
{
    let (handle, job) = process::async_task(label, work);
    queue()
        .jobs
        .try_send(Box::pin(job))
        .expect("async dependency queue stopped");
    handle
}

/// Retry setup when its dynamically discovered inputs become ready.
pub fn enqueue_setup<T: Send + 'static>(
    label: impl Into<String>,
    mut work: impl FnMut(&ProcessContext) -> Result<T, String> + Send + 'static,
) -> ProcessTask<T> {
    enqueue(label, move |ctx| async move {
        super::prepare(move || work(&ctx)).await
    })
}

/// Run a one-shot native setup job off the async executor.
pub fn enqueue_cpu<T: Send + 'static>(
    label: impl Into<String>,
    work: impl FnOnce(ProcessContext) -> Result<T, String> + Send + 'static,
) -> ProcessTask<T> {
    enqueue(label, move |ctx| cpu(move || work(ctx)))
}

pub(super) async fn cpu<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}
