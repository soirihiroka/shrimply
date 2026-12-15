use std::{
    collections::{HashMap, VecDeque},
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex},
};

use futures_util::{FutureExt, StreamExt, future::BoxFuture, stream::FuturesUnordered};
use serde::Serialize;

#[path = "../../../../vendor/cargo-dependency-queue/dependency_queue.rs"]
#[allow(clippy::unwrap_or_default)]
mod dependency_queue;
pub use dependency_queue::DependencyQueue;

#[cfg(not(target_arch = "wasm32"))]
mod inputs;
#[cfg(not(target_arch = "wasm32"))]
pub use inputs::{Deferred, Inputs, defer, evaluate, pending, prepare};
#[cfg(not(target_arch = "wasm32"))]
mod runtime;
#[cfg(not(target_arch = "wasm32"))]
pub use runtime::{enqueue, enqueue_cpu, enqueue_setup};

#[derive(Clone, Copy)]
pub struct Dependency(usize);

pub struct Output<T>(usize, Arc<Mutex<Option<T>>>);

impl<T> Output<T> {
    fn writer(&self) -> impl FnOnce(Result<T, String>) -> Result<(), String> + use<T> {
        let slot = self.1.clone();
        move |result| {
            *slot.lock().unwrap() = Some(result?);
            Ok(())
        }
    }

    pub fn completion(&self) -> Dependency {
        Dependency(self.0)
    }

    pub fn take(self) -> T {
        self.1.lock().unwrap().take().expect("task output ready")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Waiting,
    Running,
    Complete,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress<P> {
    pub label: &'static str,
    pub status: Status,
    pub waiting_for: Arc<[&'static str]>,
    pub value: Option<P>,
}

type Op<'a, P> = Box<dyn FnOnce(&TaskContext<'_, P>) -> Result<(), String> + 'a>;
type WorkerOp<'a, P> = Box<dyn FnOnce(&TaskContext<'_, P>) -> Result<(), String> + Send + 'a>;

pub struct Scheduler<'a, P> {
    state: State<P>,
    caller: HashMap<usize, Op<'a, P>>,
    worker: HashMap<usize, WorkerOp<'a, P>>,
}

impl<'a, P> Default for Scheduler<'a, P> {
    fn default() -> Self {
        Self {
            state: State::default(),
            caller: HashMap::new(),
            worker: HashMap::new(),
        }
    }
}

impl<'a, P: 'a> Scheduler<'a, P> {
    pub fn on_caller<T: 'a>(
        &mut self,
        label: &'static str,
        dependencies: impl IntoIterator<Item = Dependency>,
        task: impl FnOnce(&TaskContext<'_, P>) -> Result<T, String> + 'a,
    ) -> Output<T> {
        let out = self.state.register(label, 0, dependencies);
        let write = out.writer();
        self.caller
            .insert(out.0, Box::new(move |ctx| write(task(ctx))));
        out
    }

    pub fn on_worker<T: Send + 'a>(
        &mut self,
        label: &'static str,
        dependencies: impl IntoIterator<Item = Dependency>,
        task: impl FnOnce(&TaskContext<'_, P>) -> Result<T, String> + Send + 'a,
    ) -> Output<T> {
        let out = self.state.register(label, 1, dependencies);
        let write = out.writer();
        self.worker
            .insert(out.0, Box::new(move |ctx| write(task(ctx))));
        out
    }

    pub fn run(
        mut self,
        workers: NonZeroUsize,
        mut progress: impl FnMut(&[Progress<P>]) + Send,
    ) -> Result<(), String>
    where
        P: Send,
    {
        self.state.begin(&mut progress);
        let worker_count = workers.get().min(self.worker.len());
        let worker = Mutex::new(self.worker);
        let shared: Shared<'_, P> = Mutex::new((self.state, Box::new(progress)));
        let wake = Condvar::new();
        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                let (shared, wake, worker) = (&shared, &wake, &worker);
                if let Err(e) = std::thread::Builder::new().spawn_scoped(scope, move || {
                    execute(shared, wake, 1, |job, ctx| {
                        let task = worker
                            .lock()
                            .unwrap()
                            .remove(&job)
                            .expect("ready worker task");
                        task(ctx)
                    });
                }) {
                    abort(shared, wake, format!("Start task worker: {e}"));
                    return;
                }
            }
            execute(&shared, &wake, 0, |job, ctx| {
                self.caller.remove(&job).expect("ready caller task")(ctx)
            });
        });
        shared
            .into_inner()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .failure
            .map_or(Ok(()), Err)
    }
}

type AsyncOp<'a> = BoxFuture<'a, (usize, Result<(), String>)>;

/// Dependency-ordered futures driven by the caller's executor. Dropping the
/// run future or failing a task drops all outstanding work.
#[derive(Default)]
pub struct AsyncScheduler<'a> {
    state: State<()>,
    tasks: Vec<Option<AsyncOp<'a>>>,
}

impl<'a> AsyncScheduler<'a> {
    pub fn schedule<T: Send + 'a>(
        &mut self,
        label: &'static str,
        dependencies: impl IntoIterator<Item = Dependency>,
        task: impl Future<Output = Result<T, String>> + Send + 'a,
    ) -> Output<T> {
        let out = self.state.register(label, 0, dependencies);
        let job = out.0;
        let write = out.writer();
        self.tasks.push(Some(Box::pin(async move {
            let result = AssertUnwindSafe(task)
                .catch_unwind()
                .await
                .unwrap_or_else(|_| Err("A scheduled task panicked".into()));
            (job, write(result))
        })));
        out
    }

    pub async fn run(
        mut self,
        concurrency: NonZeroUsize,
        mut progress: impl FnMut(&[Progress<()>]) + Send,
    ) -> Result<(), String> {
        self.state.begin(&mut progress);
        let mut active = FuturesUnordered::new();
        while self.state.unfinished > 0 {
            while active.len() < concurrency.get()
                && let Some(job) = self.state.ready[0].pop_front()
            {
                self.state.progress[job].status = Status::Running;
                progress(&self.state.progress);
                active.push(self.tasks[job].take().expect("ready async task"));
            }
            let (job, result) = active
                .next()
                .await
                .expect("unfinished task must be reachable");
            self.state.finish(job, result);
            progress(&self.state.progress);
            if let Some(error) = self.state.failure.take() {
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl AsyncScheduler<'static> {
    /// Consume a completed input on a worker without blocking the executor.
    pub fn then_cpu<I: Send + 'static, T: Send + 'static>(
        &mut self,
        label: &'static str,
        input: Output<I>,
        work: impl FnOnce(I) -> Result<T, String> + Send + 'static,
    ) -> Output<T> {
        self.schedule(
            label,
            [input.completion()],
            runtime::cpu(move || work(input.take())),
        )
    }

    /// Submit an owned graph as one cancellable job. Child tasks run within its slot.
    pub fn submit<T: Send + 'static>(
        self,
        output: Output<T>,
    ) -> shrimply_resource_pipeline::process::ProcessTask<T> {
        let label = self.state.progress[output.0].label;
        let concurrency = NonZeroUsize::new(self.tasks.len()).expect("graph has an output");
        enqueue(label, move |_| async move {
            self.run(concurrency, |_| {}).await?;
            Ok(output.take())
        })
    }
}

struct State<P> {
    graph: DependencyQueue<usize, (), usize>,
    ready: [VecDeque<usize>; 2],
    progress: Vec<Progress<P>>,
    unfinished: usize,
    failure: Option<String>,
}

impl<P> Default for State<P> {
    fn default() -> Self {
        Self {
            graph: DependencyQueue::new(),
            ready: Default::default(),
            progress: Vec::new(),
            unfinished: 0,
            failure: None,
        }
    }
}

impl<P> State<P> {
    fn begin(&mut self, progress: &mut impl FnMut(&[Progress<P>])) {
        self.graph.queue_finished();
        self.enqueue_ready();
        progress(&self.progress);
    }

    fn finish(&mut self, job: usize, result: Result<(), String>) {
        self.unfinished -= 1;
        match result {
            Ok(()) => {
                self.progress[job].status = Status::Complete;
                self.graph.finish(&job, &());
                self.enqueue_ready();
            }
            Err(error) => {
                self.progress[job].status = Status::Failed;
                self.failure.get_or_insert(error);
            }
        }
    }

    fn register<T>(
        &mut self,
        label: &'static str,
        lane: usize,
        deps: impl IntoIterator<Item = Dependency>,
    ) -> Output<T> {
        let job = self.progress.len();
        self.graph.queue(
            job,
            lane,
            deps.into_iter().map(|Dependency(p)| {
                assert!(p < job, "task dependency must be registered first");
                (p, ())
            }),
            1,
        );
        self.progress.push(Progress {
            label,
            status: Status::Waiting,
            waiting_for: Arc::default(),
            value: None,
        });
        self.unfinished += 1;
        Output(job, Arc::default())
    }

    fn enqueue_ready(&mut self) {
        while let Some((job, lane, _)) = self.graph.dequeue() {
            self.ready[lane].push_back(job);
        }
        for job in 0..self.progress.len() {
            if self.progress[job].status == Status::Waiting {
                let mut deps: Vec<_> = self
                    .graph
                    .pending_dependencies(&job)
                    .map(|&(p, _)| p)
                    .collect();
                deps.sort_unstable();
                deps.dedup();
                self.progress[job].waiting_for =
                    deps.into_iter().map(|p| self.progress[p].label).collect();
            }
        }
    }
}

type Shared<'a, P> = Mutex<(State<P>, Box<dyn FnMut(&[Progress<P>]) + Send + 'a>)>;

fn abort<P>(shared: &Shared<'_, P>, wake: &Condvar, error: String) {
    shared
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .0
        .failure
        .get_or_insert(error);
    wake.notify_all();
}

fn execute<P>(
    shared: &Shared<'_, P>,
    wake: &Condvar,
    lane: usize,
    mut run: impl FnMut(usize, &TaskContext<'_, P>) -> Result<(), String>,
) {
    if catch_unwind(AssertUnwindSafe(|| {
        loop {
            let mut guard = shared.lock().unwrap();
            let job = loop {
                if guard.0.failure.is_some() || guard.0.unfinished == 0 {
                    return;
                }
                if let Some(job) = guard.0.ready[lane].pop_front() {
                    break job;
                }
                guard = wake.wait(guard).unwrap();
            };
            let (state, notify) = &mut *guard;
            state.progress[job].status = Status::Running;
            notify(&state.progress);
            drop(guard);

            let update = |value| {
                let mut g = shared.lock().unwrap();
                let (state, notify) = &mut *g;
                if let Some(error) = &state.failure {
                    return Err(error.clone());
                }
                state.progress[job].value = Some(value);
                notify(&state.progress);
                Ok(())
            };
            let result = run(job, &TaskContext(&update));

            let mut g = shared.lock().unwrap();
            let (state, notify) = &mut *g;
            state.finish(job, result);
            wake.notify_all();
            notify(&state.progress);
        }
    }))
    .is_err()
    {
        abort(shared, wake, "A scheduled task panicked".into());
    }
}

pub struct TaskContext<'a, P>(&'a dyn Fn(P) -> Result<(), String>);

impl<P> TaskContext<'_, P> {
    pub fn progress(&self, value: P) -> Result<(), String> {
        (self.0)(value)
    }
}
