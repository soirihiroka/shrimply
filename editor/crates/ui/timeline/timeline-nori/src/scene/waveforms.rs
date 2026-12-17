use super::*;
use hashbrown::HashSet;
use shrimply_editing_api::bridge::Bridge;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Waveforms {
    pub(super) values: WaveformMap,
    inspected: Option<Uuid>,
    inputs: HashMap<Uuid, Input>,
    job: Option<Job>,
}

#[derive(PartialEq, Eq)]
struct Input {
    key: String,
    source_versions: Vec<String>,
}

impl Input {
    fn new(clip: &waveform::Clip) -> Self {
        Self {
            key: clip.key(),
            source_versions: clip
                .files()
                .filter(|i| !i.file.has_bound_reader())
                .filter_map(|i| i.file.snapshot().ok().map(|source| source.cache_key()))
                .collect(),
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
    pub(super) fn refresh(&mut self, project: &Project, visible: &HashSet<Uuid>) {
        let inspected = self.inspected.take();
        self.inputs = project
            .audio_items()
            .filter(|item| waveform::supports(item))
            .inspect(|item| {
                if inspected == Some(item.id) {
                    self.inspected = inspected;
                }
            })
            .filter_map(|item| {
                let input = self.inputs.get(&item.id)?;
                if self.values.get(&item.id).is_some_and(Option::is_none) {
                    return None;
                }
                if matches!(item.source, project::AudioSource::FoldedSequence(_))
                    && inspected != Some(item.id)
                    && !visible.contains(&item.id)
                {
                    return None;
                }
                let clip = waveform::Clip::new(project, item);
                if !clip.is_portable() {
                    return None;
                }
                let current = Input::new(&clip);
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
        self.values.insert(job.item, value);
        self.job = None;
        true
    }

    pub(super) fn inspect(&mut self, id: Option<Uuid>) {
        if self.inspected == id {
            return;
        }
        if self
            .job
            .as_ref()
            .is_some_and(|j| Some(j.item) == self.inspected)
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
            if Some(job.item) == inspected || (inspected.is_none() && visible.contains(&job.item)) {
                return;
            }
            self.cancel();
        }
        if inspected.is_none() && !visible.iter().any(|id| !self.values.contains_key(id)) {
            return;
        }
        let Some(item) = project.audio_items().find(|item| {
            !self.values.contains_key(&item.id)
                && inspected.map_or_else(|| visible.contains(&item.id), |id| item.id == id)
                && waveform::supports(item)
        }) else {
            return;
        };
        let id = item.id;
        let input = Input::new(&waveform::Clip::new(project, item));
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
