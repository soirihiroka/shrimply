use std::collections::HashMap;
use std::fs;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::{Event, JobContext, Pipeline, Processor, RequestDisposition, Subscription, TryNext};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BakeStatus {
    Missing,
    Baking { completed: u64, total: u64 },
    Ready,
    Failed(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BakeProgress {
    pub completed: u64,
    pub total: u64,
}

type CacheDirFn<K> = Box<dyn Fn(&K) -> PathBuf + Send + Sync>;
type ExecuteFn<K, I> =
    Box<dyn Fn(K, I, &JobContext<BakeProgress>) -> Result<(), String> + Send + Sync>;
type InvalidateFn<K> = Box<dyn Fn(&K) + Send + Sync>;

struct BakeJob<K> {
    status: BakeStatus,
    subscription: Option<Subscription<K, BakeProgress, ()>>,
}

impl<K> BakeJob<K> {
    fn refresh(&mut self, label: &str) -> bool {
        let Some(subscription) = self.subscription.as_mut() else {
            return false;
        };
        let terminal = loop {
            match subscription.try_next() {
                TryNext::Event(Event::Progress(progress)) => {
                    self.status = BakeStatus::Baking {
                        completed: progress.completed,
                        total: progress.total,
                    };
                }
                TryNext::Event(Event::Finished(_)) => break Some(BakeStatus::Ready),
                TryNext::Event(Event::Failed(error)) => {
                    break Some(BakeStatus::Failed(error.to_string()));
                }
                TryNext::Event(Event::Cancelled) => break Some(BakeStatus::Missing),
                TryNext::Empty => break None,
                TryNext::Closed => {
                    break Some(BakeStatus::Failed(format!(
                        "{label} cache job closed without a terminal event"
                    )));
                }
            }
        };
        let Some(status) = terminal else {
            return false;
        };
        self.status = status;
        self.subscription = None;
        true
    }
}

struct BakeProcessor<K, I> {
    label: &'static str,
    inputs: Arc<Mutex<HashMap<K, I>>>,
    execute: ExecuteFn<K, I>,
}

impl<K, I> Processor<K> for BakeProcessor<K, I>
where
    K: Eq + Hash + Send + Sync + 'static,
    I: Send + 'static,
{
    type Progress = BakeProgress;
    type Output = ();

    fn process(
        &self,
        key: K,
        context: &JobContext<Self::Progress>,
    ) -> Result<Self::Output, String> {
        let input = self
            .inputs
            .lock()
            .expect("baked cache input lock poisoned")
            .remove(&key)
            .ok_or_else(|| format!("{} cache bake input disappeared", self.label))?;
        (self.execute)(key, input, context)
    }
}

pub struct BakedCacheBuilder<K, I> {
    label: &'static str,
    cache_dir: CacheDirFn<K>,
    execute: ExecuteFn<K, I>,
    on_invalidate: Option<InvalidateFn<K>>,
}

impl<K, I> BakedCacheBuilder<K, I>
where
    K: Clone + Eq + Hash + Send + Sync + 'static,
    I: Send + 'static,
{
    pub fn on_invalidate(mut self, on_invalidate: impl Fn(&K) + Send + Sync + 'static) -> Self {
        self.on_invalidate = Some(Box::new(on_invalidate));
        self
    }

    pub fn build(self) -> BakedCache<K, I> {
        let label = self.label;
        let inputs = Arc::new(Mutex::new(HashMap::new()));
        BakedCache {
            label,
            pipeline: Pipeline::new(
                BakeProcessor {
                    label,
                    inputs: inputs.clone(),
                    execute: self.execute,
                },
                move |job| {
                    std::thread::Builder::new()
                        .name(format!("{label}-cache"))
                        .spawn(job)
                        .unwrap_or_else(|error| panic!("spawn {label} cache worker: {error}"));
                },
            ),
            inputs,
            jobs: Mutex::new(HashMap::new()),
            operations: Mutex::new(()),
            cache_dir: self.cache_dir,
            on_invalidate: self.on_invalidate.unwrap_or_else(|| Box::new(|_| {})),
        }
    }
}

pub struct BakedCache<K, I>
where
    K: Clone + Eq + Hash + Send + Sync + 'static,
    I: Send + 'static,
{
    label: &'static str,
    pipeline: Pipeline<K, BakeProcessor<K, I>>,
    inputs: Arc<Mutex<HashMap<K, I>>>,
    jobs: Mutex<HashMap<K, BakeJob<K>>>,
    operations: Mutex<()>,
    cache_dir: CacheDirFn<K>,
    on_invalidate: InvalidateFn<K>,
}

impl<K, I> BakedCache<K, I>
where
    K: Clone + Eq + Hash + Send + Sync + 'static,
    I: Send + 'static,
{
    pub fn builder(
        label: &'static str,
        cache_dir: impl Fn(&K) -> PathBuf + Send + Sync + 'static,
        execute: impl Fn(K, I, &JobContext<BakeProgress>) -> Result<(), String> + Send + Sync + 'static,
    ) -> BakedCacheBuilder<K, I> {
        BakedCacheBuilder {
            label,
            cache_dir: Box::new(cache_dir),
            execute: Box::new(execute),
            on_invalidate: None,
        }
    }

    pub fn status(
        &self,
        key: &K,
        check_ready: impl FnOnce(&K) -> Result<(), String>,
    ) -> BakeStatus {
        if let Some(status) = self.job_status(key) {
            return status;
        }
        match check_ready(key) {
            Ok(()) => BakeStatus::Ready,
            Err(error) if (self.cache_dir)(key).exists() => BakeStatus::Failed(error),
            Err(_) => BakeStatus::Missing,
        }
    }

    pub fn bake(
        &self,
        key: K,
        prepare: impl FnOnce() -> Result<(I, u64), String>,
    ) -> Result<(), String> {
        let _operation = self
            .operations
            .lock()
            .expect("baked cache operation lock poisoned");
        if matches!(self.job_status(&key), Some(BakeStatus::Baking { .. })) {
            return Err("this cache is already baking".to_string());
        }
        let (input, total) = prepare()?;
        self.invalidate_locked(&key)?;
        let (disposition, subscription) = self.request(key.clone(), input);
        if disposition == RequestDisposition::Joined {
            subscription.cancel();
            return Err("this cache is already baking".to_string());
        }
        self.jobs
            .lock()
            .expect("baked cache job lock poisoned")
            .insert(
                key,
                BakeJob {
                    status: BakeStatus::Baking {
                        completed: 0,
                        total,
                    },
                    subscription: Some(subscription),
                },
            );
        Ok(())
    }

    pub fn invalidate(&self, key: &K) -> Result<(), String> {
        let _operation = self
            .operations
            .lock()
            .expect("baked cache operation lock poisoned");
        self.invalidate_locked(key)
    }

    pub fn cancel_all(&self) {
        let _operation = self
            .operations
            .lock()
            .expect("baked cache operation lock poisoned");
        // Dropping the sole subscriptions signals cancellation to the pipeline.
        let drained: Vec<_> = self
            .jobs
            .lock()
            .expect("baked cache job lock poisoned")
            .drain()
            .collect();
        {
            let mut inputs = self.inputs.lock().expect("baked cache input lock poisoned");
            for (key, _) in &drained {
                inputs.remove(key);
            }
        }
        drop(drained);
    }

    pub fn commit(
        &self,
        key: &K,
        context: &JobContext<BakeProgress>,
        temporary: &Path,
    ) -> Result<(), String> {
        let destination = (self.cache_dir)(key);
        let _operation = self
            .operations
            .lock()
            .expect("baked cache operation lock poisoned");
        if context.is_cancelled() {
            return Err(format!("{} cache bake cancelled", self.label));
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("could not create {} cache destination: {error}", self.label)
            })?;
        }
        fs::rename(temporary, &destination)
            .map_err(|error| format!("could not finish {} cache: {error}", self.label))?;
        (self.on_invalidate)(key);
        Ok(())
    }

    fn job_status(&self, key: &K) -> Option<BakeStatus> {
        let job = {
            let mut jobs = self.jobs.lock().expect("baked cache job lock poisoned");
            jobs.get_mut(key).map(|job| {
                let terminal = job.refresh(self.label);
                (job.status.clone(), terminal)
            })
        };
        let (status, terminal) = job?;
        if terminal {
            self.discard_input(key);
        }
        Some(status)
    }

    fn invalidate_locked(&self, key: &K) -> Result<(), String> {
        self.pipeline.cancel(key);
        self.discard_input(key);
        let removed = self
            .jobs
            .lock()
            .expect("baked cache job lock poisoned")
            .remove(key);
        drop(removed);
        (self.on_invalidate)(key);
        match fs::remove_dir_all((self.cache_dir)(key)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!(
                "could not invalidate {} cache: {error}",
                self.label
            )),
        }
    }

    fn request(&self, key: K, input: I) -> (RequestDisposition, Subscription<K, BakeProgress, ()>) {
        let mut inputs = self.inputs.lock().expect("baked cache input lock poisoned");
        assert!(
            !inputs.contains_key(&key),
            "{} cache input already exists",
            self.label
        );
        inputs.insert(key.clone(), input);
        drop(inputs);
        let request = self.pipeline.request(key.clone());
        if request.0 == RequestDisposition::Joined {
            self.discard_input(&key);
        }
        request
    }

    fn discard_input(&self, key: &K) {
        self.inputs
            .lock()
            .expect("baked cache input lock poisoned")
            .remove(key);
    }
}
