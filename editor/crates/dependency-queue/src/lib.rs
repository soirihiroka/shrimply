use std::{
    collections::{HashMap, VecDeque},
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex},
};

use serde::Serialize;

#[path = "../../../../vendor/cargo-dependency-queue/dependency_queue.rs"]
#[allow(clippy::unwrap_or_default)]
mod dependency_queue;
pub use dependency_queue::DependencyQueue;

#[derive(Clone, Copy)]
pub struct Dependency(usize);

pub struct Output<T>(usize, Arc<Mutex<Option<T>>>);

impl<T> Output<T> {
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
            state: State {
                graph: DependencyQueue::new(),
                ready: Default::default(),
                progress: Vec::new(),
                unfinished: 0,
                failure: None,
            },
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
        let slot = Arc::clone(&out.1);
        self.caller.insert(
            out.0,
            Box::new(move |ctx| {
                *slot.lock().unwrap() = Some(task(ctx)?);
                Ok(())
            }),
        );
        out
    }

    pub fn on_worker<T: Send + 'a>(
        &mut self,
        label: &'static str,
        dependencies: impl IntoIterator<Item = Dependency>,
        task: impl FnOnce(&TaskContext<'_, P>) -> Result<T, String> + Send + 'a,
    ) -> Output<T> {
        let out = self.state.register(label, 1, dependencies);
        let slot = Arc::clone(&out.1);
        self.worker.insert(
            out.0,
            Box::new(move |ctx| {
                *slot.lock().unwrap() = Some(task(ctx)?);
                Ok(())
            }),
        );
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
        self.state.graph.queue_finished();
        self.state.enqueue_ready();
        progress(&self.state.progress);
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

struct State<P> {
    graph: DependencyQueue<usize, (), usize>,
    ready: [VecDeque<usize>; 2],
    progress: Vec<Progress<P>>,
    unfinished: usize,
    failure: Option<String>,
}

impl<P> State<P> {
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
            state.unfinished -= 1;
            match result {
                Ok(()) => {
                    state.progress[job].status = Status::Complete;
                    state.graph.finish(&job, &());
                    state.enqueue_ready();
                }
                Err(error) => {
                    state.progress[job].status = Status::Failed;
                    state.failure.get_or_insert(error);
                }
            }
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
