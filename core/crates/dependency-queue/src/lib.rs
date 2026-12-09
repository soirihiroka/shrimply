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

pub trait Task<P> {
    type Output;

    /// Artifact indices released by this task before it completes.
    const ARTIFACTS: usize = 0;

    fn run(self, context: &TaskContext<'_, P>) -> Result<Self::Output, String>;
}

impl<P, T, F> Task<P> for F
where
    F: FnOnce(&TaskContext<'_, P>) -> Result<T, String>,
{
    type Output = T;

    fn run(self, context: &TaskContext<'_, P>) -> Result<T, String> {
        self(context)
    }
}

#[derive(Clone, Copy)]
pub struct Dependency(usize, Option<usize>);

pub struct Output<T> {
    job: usize,
    artifacts: usize,
    value: Arc<Mutex<Option<T>>>,
}

impl<T> Output<T> {
    pub fn completion(&self) -> Dependency {
        Dependency(self.job, None)
    }

    pub fn artifact(&self, index: usize) -> Dependency {
        assert!(index < self.artifacts, "undeclared task artifact");
        Dependency(self.job, Some(index))
    }

    pub fn take(self) -> T {
        self.value
            .lock()
            .unwrap()
            .take()
            .expect("task output ready")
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

#[derive(Clone, Copy)]
enum Lane {
    Caller,
    Worker,
}

type Operation<'a, P> = dyn FnOnce(&TaskContext<'_, P>) -> Result<(), String> + 'a;
type WorkerOperation<'a, P> = dyn FnOnce(&TaskContext<'_, P>) -> Result<(), String> + Send + 'a;
type Notify<'a, P> = dyn FnMut(&[Progress<P>]) + Send + 'a;

pub struct Scheduler<'a, P> {
    state: State<P>,
    caller: HashMap<usize, Box<Operation<'a, P>>>,
    worker: HashMap<usize, Box<WorkerOperation<'a, P>>>,
}

impl<'a, P> Default for Scheduler<'a, P> {
    fn default() -> Self {
        Self {
            state: State {
                graph: DependencyQueue::new(),
                ready: Default::default(),
                progress: Vec::new(),
                artifacts: Vec::new(),
                unfinished: 0,
                failure: None,
            },
            caller: HashMap::new(),
            worker: HashMap::new(),
        }
    }
}

impl<'a, P: 'a> Scheduler<'a, P> {
    pub fn on_caller<T: Task<P> + 'a>(
        &mut self,
        label: &'static str,
        dependencies: impl IntoIterator<Item = Dependency>,
        task: T,
    ) -> Output<T::Output> {
        let output = self.state.register::<T>(label, Lane::Caller, dependencies);
        self.caller
            .insert(output.job, Box::new(bind(task, &output)));
        output
    }

    pub fn on_worker<T: Task<P> + Send + 'a>(
        &mut self,
        label: &'static str,
        dependencies: impl IntoIterator<Item = Dependency>,
        task: T,
    ) -> Output<T::Output>
    where
        T::Output: Send,
    {
        let output = self.state.register::<T>(label, Lane::Worker, dependencies);
        self.worker
            .insert(output.job, Box::new(bind(task, &output)));
        output
    }

    /// Run ready tasks on scoped workers and on the calling thread.
    /// Progress callbacks receive the entire graph in submission order.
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
        let workers = workers.get().min(self.worker.len());
        let worker = Mutex::new(self.worker);
        let runtime = Runtime {
            state: Mutex::new((self.state, Box::new(progress))),
            wake: Condvar::new(),
        };
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let (runtime, worker) = (&runtime, &worker);
                if let Err(error) = std::thread::Builder::new().spawn_scoped(scope, move || {
                    runtime.execute(Lane::Worker, |job, context| {
                        let task = worker
                            .lock()
                            .unwrap()
                            .remove(&job)
                            .expect("ready worker task");
                        task(context)
                    });
                }) {
                    runtime.abort(format!("Start task worker: {error}"));
                    return;
                }
            }
            runtime.execute(Lane::Caller, |job, context| {
                self.caller.remove(&job).expect("ready caller task")(context)
            });
        });
        match runtime
            .state
            .into_inner()
            .unwrap_or_else(|err| err.into_inner())
            .0
            .failure
        {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

fn bind<P, T: Task<P>>(
    task: T,
    output: &Output<T::Output>,
) -> impl FnOnce(&TaskContext<'_, P>) -> Result<(), String> + use<P, T> {
    let value = Arc::clone(&output.value);
    move |context| {
        let result = task.run(context)?;
        *value.lock().unwrap() = Some(result);
        Ok(())
    }
}

struct State<P> {
    graph: DependencyQueue<usize, Option<usize>, Lane>,
    ready: [VecDeque<usize>; 2],
    progress: Vec<Progress<P>>,
    artifacts: Vec<Vec<bool>>,
    unfinished: usize,
    failure: Option<String>,
}

impl<P> State<P> {
    fn register<T: Task<P>>(
        &mut self,
        label: &'static str,
        lane: Lane,
        dependencies: impl IntoIterator<Item = Dependency>,
    ) -> Output<T::Output> {
        let job = self.progress.len();
        self.graph.queue(
            job,
            lane,
            dependencies
                .into_iter()
                .map(|Dependency(producer, artifact)| {
                    assert!(producer < job, "task dependency must be registered first");
                    assert!(artifact.is_none_or(|index| index < self.artifacts[producer].len()));
                    (producer, artifact)
                }),
            1,
        );
        self.progress.push(Progress {
            label,
            status: Status::Waiting,
            waiting_for: Arc::default(),
            value: None,
        });
        self.artifacts.push(vec![false; T::ARTIFACTS]);
        self.unfinished += 1;
        Output {
            job,
            artifacts: T::ARTIFACTS,
            value: Arc::default(),
        }
    }

    fn enqueue_ready(&mut self) {
        while let Some((job, lane, _)) = self.graph.dequeue() {
            self.ready[lane as usize].push_back(job);
        }
        for job in 0..self.progress.len() {
            if self.progress[job].status == Status::Waiting {
                let mut producers: Vec<_> = self
                    .graph
                    .pending_dependencies(&job)
                    .map(|(producer, _)| *producer)
                    .collect();
                producers.sort_unstable();
                producers.dedup();
                self.progress[job].waiting_for = producers
                    .into_iter()
                    .map(|producer| self.progress[producer].label)
                    .collect();
            }
        }
    }
}

struct Runtime<'a, P> {
    state: Mutex<(State<P>, Box<Notify<'a, P>>)>,
    wake: Condvar,
}

impl<P> Runtime<'_, P> {
    fn abort(&self, error: String) {
        let mut shared = self.state.lock().unwrap_or_else(|err| err.into_inner());
        shared.0.failure.get_or_insert(error);
        self.wake.notify_all();
    }

    fn execute(
        &self,
        lane: Lane,
        mut run: impl FnMut(usize, &TaskContext<'_, P>) -> Result<(), String>,
    ) {
        if catch_unwind(AssertUnwindSafe(|| {
            loop {
                let mut shared = self.state.lock().unwrap();
                let job = loop {
                    let state = &mut shared.0;
                    if state.failure.is_some() || state.unfinished == 0 {
                        return;
                    }
                    if let Some(job) = state.ready[lane as usize].pop_front() {
                        break job;
                    }
                    shared = self.wake.wait(shared).unwrap();
                };
                let (state, notify) = &mut *shared;
                state.progress[job].status = Status::Running;
                notify(&state.progress);
                drop(shared);

                let update = |event| {
                    let mut shared = self.state.lock().unwrap();
                    let (state, notify) = &mut *shared;
                    if let Some(error) = &state.failure {
                        return Err(error.clone());
                    }
                    match event {
                        Update::Progress(value) => {
                            state.progress[job].value = Some(value);
                            notify(&state.progress);
                        }
                        Update::Artifact(index) => {
                            let published = &mut state.artifacts[job][index];
                            assert!(!*published, "task artifact already published");
                            *published = true;
                            state.graph.finish(&job, &Some(index));
                            state.enqueue_ready();
                            notify(&state.progress);
                            self.wake.notify_all();
                        }
                    }
                    Ok(())
                };
                let result = run(job, &TaskContext { update: &update });

                let mut shared = self.state.lock().unwrap();
                let (state, notify) = &mut *shared;
                state.unfinished -= 1;
                let result = result.and_then(|()| {
                    if state.artifacts[job].contains(&false) {
                        Err(format!(
                            "Task {} did not publish all its artifacts",
                            state.progress[job].label
                        ))
                    } else {
                        Ok(())
                    }
                });
                match result {
                    Ok(()) => {
                        state.progress[job].status = Status::Complete;
                        state.graph.finish(&job, &None);
                        state.enqueue_ready();
                    }
                    Err(error) => {
                        state.progress[job].status = Status::Failed;
                        state.failure.get_or_insert(error);
                    }
                }
                self.wake.notify_all();
                notify(&state.progress);
            }
        }))
        .is_err()
        {
            self.abort("A scheduled task panicked".into());
        }
    }
}

enum Update<P> {
    Progress(P),
    Artifact(usize),
}

pub struct TaskContext<'a, P> {
    update: &'a dyn Fn(Update<P>) -> Result<(), String>,
}

impl<P> TaskContext<'_, P> {
    pub fn progress(&self, value: P) -> Result<(), String> {
        (self.update)(Update::Progress(value))
    }

    /// Release dependencies on data already published by this task.
    pub fn publish(&self, index: usize) -> Result<(), String> {
        (self.update)(Update::Artifact(index))
    }
}
