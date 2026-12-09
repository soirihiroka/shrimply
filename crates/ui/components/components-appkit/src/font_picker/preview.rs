use super::FontPickerItem;
use ika::{fonts::catalog::FontFace, gpu::canvas::Canvas};
use panko::{Color, Vec2};
use shrimply_components_nori::{Rect, font_grid::FontSpecimen};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

pub(super) const SPECIMEN_EDGE: f64 = 180.0;
const SPECIMEN_SIZE: f32 = 100.0;
const SPECIMEN_INSET: f32 = 18.0;
const CACHE_ENTRIES: usize = 128;
const WORKERS: usize = 2;
pub(super) type Loader = Arc<dyn Fn(&FontPickerItem) -> Result<FontFace, String> + Send + Sync>;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct Key {
    pub id: String,
    pub scale: u32,
    pub dark: bool,
}

type Specimen = Arc<FontSpecimen>;
type Cache = VecDeque<(Key, Specimen)>;
static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

pub(super) struct Previews {
    jobs: Option<mpsc::SyncSender<(Key, FontPickerItem)>>,
    results: mpsc::Receiver<(Key, Result<Specimen, String>)>,
    wanted: Arc<Mutex<HashSet<Key>>>,
    pending: HashSet<Key>,
    failures: HashMap<Key, String>,
}

impl Previews {
    pub fn new(load: Loader) -> Self {
        let (jobs, receiver) = mpsc::sync_channel::<(Key, FontPickerItem)>(WORKERS);
        let receiver = Arc::new(Mutex::new(receiver));
        let (sender, results) = mpsc::channel();
        let wanted = Arc::new(Mutex::new(HashSet::new()));
        for _ in 0..WORKERS {
            let receiver = receiver.clone();
            let sender = sender.clone();
            let wanted = wanted.clone();
            let load = load.clone();
            std::thread::spawn(move || {
                loop {
                    let Ok((key, item)) = receiver.lock().expect("preview receiver lock").recv()
                    else {
                        break;
                    };
                    let result = if wanted.lock().expect("preview viewport lock").contains(&key) {
                        load(&item).and_then(|face| {
                            FontSpecimen::prepare(
                                &face,
                                SPECIMEN_SIZE * key.scale as f32,
                                color(&key),
                            )
                            .map(Arc::new)
                        })
                    } else {
                        Err(String::new())
                    };
                    if sender.send((key, result)).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            jobs: Some(jobs),
            results,
            wanted,
            pending: HashSet::new(),
            failures: HashMap::new(),
        }
    }

    pub fn visible(&mut self, keys: HashSet<Key>) -> HashSet<Key> {
        let mut changed = HashSet::new();
        self.failures.retain(|key, _| keys.contains(key));
        *self.wanted.lock().expect("preview viewport lock") = keys;
        while let Ok((key, result)) = self.results.try_recv() {
            self.pending.remove(&key);
            match result {
                Ok(specimen) => {
                    changed.insert(key.clone());
                    let mut cache = CACHE
                        .get_or_init(Mutex::default)
                        .lock()
                        .expect("preview cache lock");
                    cache.retain(|(cached, _)| cached != &key);
                    cache.push_front((key, specimen));
                    cache.truncate(CACHE_ENTRIES);
                }
                Err(error) if !error.is_empty() => {
                    changed.insert(key.clone());
                    self.failures.insert(key, error);
                }
                Err(_) => {}
            }
        }
        changed
    }

    pub fn cached(&self, key: &Key) -> Option<Result<Specimen, String>> {
        let mut cache = CACHE
            .get_or_init(Mutex::default)
            .lock()
            .expect("preview cache lock");
        if let Some(index) = cache.iter().position(|(cached, _)| cached == key) {
            let entry = cache.remove(index).expect("cached preview index");
            let specimen = entry.1.clone();
            cache.push_front(entry);
            return Some(Ok(specimen));
        }
        drop(cache);
        self.failures.get(key).map(|error| Err(error.clone()))
    }

    pub fn request(&mut self, key: &Key, item: &FontPickerItem) {
        if self.cached(key).is_none()
            && !self.pending.contains(key)
            && let Some(jobs) = &self.jobs
            && jobs.try_send((key.clone(), item.clone())).is_ok()
        {
            self.pending.insert(key.clone());
        }
    }

    pub fn close(&mut self) {
        self.wanted.lock().expect("preview viewport lock").clear();
        self.jobs.take();
    }
}

impl Drop for Previews {
    fn drop(&mut self) {
        self.close();
    }
}

fn color(key: &Key) -> Color {
    let channel = if key.dark { 235 } else { 40 };
    Color::from(Color::<u8>::from([channel; 3]))
}

pub(super) fn record(specimen: &FontSpecimen, key: &Key) -> Canvas {
    let scale = key.scale as f32;
    let edge = (SPECIMEN_EDGE as f32 * scale) as u32;
    let inset = SPECIMEN_INSET * scale;
    let canvas = Canvas::new([edge; 2]);
    specimen.draw_centered(
        &canvas,
        Rect::from_min_size(Vec2::splat(inset), Vec2::splat(edge as f32 - 2.0 * inset)),
        color(key),
    );
    canvas
}
