use super::*;
use hashbrown::HashSet;
use shrimply_editing_api::bridge::Bridge;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Waveforms {
    pub(super) values: WaveformMap,
    pub(super) explicit: HashSet<Uuid>,
    inspected: Option<Uuid>,
    inputs: HashMap<Uuid, Input>,
    job: Option<Job>,
}

#[derive(PartialEq, Eq)]
struct Input {
    key: String,
    source_version: Option<String>,
}

impl Input {
    fn new(item: &AudioItem, density: u32) -> Self {
        let source_version = if item.uses_file_asset() && !item.file.has_bound_reader() {
            item.file.snapshot().ok().map(|source| source.cache_key())
        } else {
            None
        };
        Self {
            key: waveform::key(item, density),
            source_version,
        }
    }
}

struct Job {
    item: Uuid,
    cancel: CancellationToken,
    result: mpsc::Receiver<Option<waveform::Waveform>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Waveforms {
    pub(super) fn refresh(&mut self, project: &Project) {
        let density = waveform::chunks_per_second(project.fps);
        let inspected = self.inspected.take();
        let mut requested = std::mem::take(&mut self.explicit);
        self.inputs = project
            .audio_items()
            .filter(|item| waveform::supports(item))
            .inspect(|item| {
                if inspected == Some(item.id) {
                    self.inspected = inspected;
                }
                if requested.remove(&item.id) {
                    self.explicit.insert(item.id);
                }
            })
            .filter(|item| waveform::is_portable(item))
            .filter_map(|item| {
                let input = self.inputs.get(&item.id)?;
                if self.values.get(&item.id).is_some_and(Option::is_none) {
                    return None;
                }
                let current = Input::new(item, density);
                (*input == current).then_some((item.id, current))
            })
            .collect();
        self.values.retain(|item, _| self.inputs.contains_key(item));
        if self
            .job
            .as_ref()
            .is_some_and(|job| !self.inputs.contains_key(&job.item))
        {
            self.cancel();
        }
    }

    pub(super) fn poll(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        let value = match job.result.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.explicit.remove(&job.item);
        self.values.insert(job.item, value);
        self.job = None;
        true
    }

    pub(super) fn inspect(&mut self, id: Option<Uuid>) {
        if self.inspected == id {
            return;
        }
        if let Some(job) = &self.job
            && Some(job.item) == self.inspected
            && !self.explicit.contains(&job.item)
        {
            self.cancel();
        }
        self.inspected = id;
    }

    pub(super) fn pending_inspection(&self) -> Option<Uuid> {
        self.inspected.filter(|id| !self.values.contains_key(id))
    }

    pub(super) fn request(
        &mut self,
        project: &Project,
        visible: &HashSet<Uuid>,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) {
        let inspected = self.pending_inspection();
        if let Some(job) = &self.job {
            if Some(job.item) == inspected
                || self.explicit.contains(&job.item)
                || (inspected.is_none() && visible.contains(&job.item))
            {
                return;
            }
            self.cancel();
        }
        if inspected.is_none()
            && !visible
                .iter()
                .chain(&self.explicit)
                .any(|id| !self.values.contains_key(id))
        {
            return;
        }
        let Some(item) = project.audio_items().find(|item| {
            !self.values.contains_key(&item.id)
                && inspected.map_or_else(
                    || visible.contains(&item.id) || self.explicit.contains(&item.id),
                    |id| item.id == id,
                )
                && waveform::supports(item)
        }) else {
            return;
        };
        let id = item.id;
        let input = Input::new(item, waveform::chunks_per_second(project.fps));
        let key = input.key.clone();
        self.inputs.insert(id, input);
        let (sender, result) = mpsc::channel();
        let cancel = CancellationToken::new();
        self.job = Some(Job {
            item: id,
            cancel: cancel.clone(),
            result,
        });
        let path = project::active_project_path();
        std::thread::spawn(move || {
            let result = Bridge::connect(&path)
                .and_then(|bridge| bridge.waveform(id.to_string(), key, &cancel));
            if !cancel.is_cancelled() {
                let value = result
                    .inspect_err(
                        |error| tracing::debug!(%error, item = %id, "Could not load waveform"),
                    )
                    .ok()
                    .map(waveform::Waveform::new);
                let _ = sender.send(value);
                if let Some(wake) = wake {
                    wake();
                }
            }
        });
    }

    pub(super) fn loading(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            self.inputs.remove(&job.item);
        }
    }
}
