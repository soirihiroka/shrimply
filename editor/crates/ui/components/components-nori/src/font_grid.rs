use hashbrown::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cached::{Cached, stores::LruCache};
use ika::{
    draw::{self, FillRule, Path},
    gpu::canvas::{Bitmap, Canvas, ImageSampling},
};
use ika_fonts::catalog::FontFace;
use panko::Affine2;

use crate::{
    Color, Rect, Vec2,
    canvas::{FontId, TimelinePainter, ika_rect},
    spinner,
};

pub const CELL_HEIGHT: f32 = 224.0;
pub const OUTER_PADDING: f32 = 16.0;
pub const CELL_GAP: f32 = 8.0;
const MIN_CELL_WIDTH: f32 = 240.0;
pub const SPECIMEN_SIZE: f32 = 128.0;
const LABEL_SIZE: f32 = 15.0;
const SPINNER_SIZE: f32 = 38.0;

struct LoadJob<K> {
    key: K,
    generation: u64,
}

struct LoadResult<K> {
    key: K,
    generation: u64,
    specimen: Result<FontSpecimen, String>,
}

pub struct FontLoader<K> {
    jobs: async_channel::Sender<LoadJob<K>>,
    results: async_channel::Receiver<LoadResult<K>>,
    visible: Arc<Mutex<HashMap<K, u64>>>,
    current_visible: HashSet<K>,
    scratch_visible: HashSet<K>,
    pending: HashMap<K, u64>,
    queue_full: bool,
    failed: HashSet<K>,
    cache: LruCache<K, Arc<FontSpecimen>>,
    generation: u64,
}

impl<K> FontLoader<K>
where
    K: Clone + Eq + Hash + Send + 'static,
{
    pub fn new(
        worker_count: usize,
        cache_entries: usize,
        #[cfg(target_arch = "wasm32")] load: impl AsyncFn(K) -> Result<FontSpecimen, String> + 'static,
        #[cfg(not(target_arch = "wasm32"))] load: impl Fn(&K) -> Result<FontSpecimen, String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let worker_count = worker_count.max(1);
        let (jobs, job_receiver) = async_channel::bounded::<LoadJob<K>>(worker_count);
        let (result_sender, results) = async_channel::unbounded::<LoadResult<K>>();
        let visible = Arc::new(Mutex::new(HashMap::new()));
        let load = Arc::new(load);
        for _ in 0..worker_count {
            let jobs = job_receiver.clone();
            let results = result_sender.clone();
            let visible = visible.clone();
            let load = load.clone();
            let is_wanted = move |job: &LoadJob<K>| {
                visible
                    .lock()
                    .unwrap_or_else(|_| panic!("visible font lock died"))
                    .get(&job.key)
                    .is_some_and(|generation| *generation == job.generation)
            };
            #[cfg(not(target_arch = "wasm32"))]
            shrimply_rpc::spawn_blocking(move || {
                while let Ok(job) = jobs.recv_blocking() {
                    let specimen = if is_wanted(&job) {
                        load(&job.key)
                    } else {
                        Err("font left the viewport".to_string())
                    };
                    let _ = results.try_send(LoadResult {
                        key: job.key,
                        generation: job.generation,
                        specimen,
                    });
                }
            });
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(async move {
                while let Ok(job) = jobs.recv().await {
                    let specimen = if is_wanted(&job) {
                        load(job.key.clone()).await
                    } else {
                        Err("font left the viewport".to_string())
                    };
                    let _ = results.try_send(LoadResult {
                        key: job.key,
                        generation: job.generation,
                        specimen,
                    });
                }
            });
        }
        Self {
            jobs,
            results,
            visible,
            current_visible: HashSet::new(),
            scratch_visible: HashSet::new(),
            pending: HashMap::new(),
            queue_full: false,
            failed: HashSet::new(),
            cache: LruCache::builder()
                .max_size(cache_entries.max(1))
                .build()
                .expect("valid font cache size"),
            generation: 0,
        }
    }

    pub fn prepare_visible(
        &mut self,
        width: f32,
        scroll: f32,
        viewport_height: f32,
        item_count: usize,
        mut key_at: impl FnMut(usize) -> K,
    ) -> Range<usize> {
        self.drain_results();
        self.queue_full = false;
        let range = visible_range(width, scroll, viewport_height, item_count);
        self.scratch_visible.clear();
        self.scratch_visible.extend(range.clone().map(&mut key_at));
        if self.scratch_visible != self.current_visible {
            self.generation = self.generation.wrapping_add(1);
            std::mem::swap(&mut self.current_visible, &mut self.scratch_visible);
            self.pending
                .retain(|key, _| self.current_visible.contains(key));
            let mut visible = self.visible.lock().expect("visible font lock died");
            visible.clear();
            visible.extend(
                self.current_visible
                    .iter()
                    .cloned()
                    .map(|key| (key, self.generation)),
            );
        }
        range
    }

    pub fn specimen(&mut self, key: &K) -> Option<Arc<FontSpecimen>> {
        self.drain_results();
        if let Some(specimen) = self.cache.cache_get(key).cloned() {
            return Some(specimen);
        }
        if self.current_visible.contains(key)
            && !self.pending.contains_key(key)
            && !self.failed.contains(key)
        {
            let job = LoadJob {
                key: key.clone(),
                generation: self.generation,
            };
            if self.jobs.try_send(job).is_ok() {
                self.pending.insert(key.clone(), self.generation);
            } else {
                self.queue_full = true;
            }
        }
        None
    }

    pub fn failed(&self, key: &K) -> bool {
        self.failed.contains(key)
    }

    pub fn is_loading(&self) -> bool {
        self.queue_full || !self.pending.is_empty()
    }

    fn drain_results(&mut self) {
        while let Ok(result) = self.results.try_recv() {
            if self.pending.get(&result.key) == Some(&result.generation) {
                self.pending.remove(&result.key);
            }
            if self.generation == result.generation && self.current_visible.contains(&result.key) {
                match result.specimen {
                    Ok(specimen) => {
                        self.cache.cache_set(result.key, Arc::new(specimen));
                    }
                    Err(_) => {
                        self.failed.insert(result.key);
                    }
                }
            }
        }
    }
}
struct GridMetrics {
    columns: usize,
    cell_width: f32,
}

impl GridMetrics {
    fn new(width: f32) -> Self {
        let columns = (((width - OUTER_PADDING * 2.0 + CELL_GAP) / (MIN_CELL_WIDTH + CELL_GAP))
            .floor() as usize)
            .max(1);
        let usable = (width - OUTER_PADDING * 2.0).max(1.0);
        let cell_width = (usable - CELL_GAP * (columns - 1) as f32) / columns as f32;
        Self {
            columns,
            cell_width,
        }
    }
}

pub fn columns(width: f32) -> usize {
    GridMetrics::new(width).columns
}

pub fn content_height(width: f32, item_count: usize) -> f32 {
    OUTER_PADDING * 2.0 + item_count.div_ceil(columns(width)) as f32 * CELL_HEIGHT
}

pub fn visible_range(
    width: f32,
    scroll: f32,
    viewport_height: f32,
    item_count: usize,
) -> Range<usize> {
    let cols = columns(width);
    let first_row = ((scroll - OUTER_PADDING).max(0.0) / CELL_HEIGHT).floor() as usize;
    let last_row =
        ((scroll + viewport_height - OUTER_PADDING).max(0.0) / CELL_HEIGHT).ceil() as usize;
    first_row.saturating_mul(cols).min(item_count)..last_row.saturating_mul(cols).min(item_count)
}

pub fn cell_bounds(width: f32, scroll: f32, index: usize) -> Rect {
    let GridMetrics {
        columns,
        cell_width,
    } = GridMetrics::new(width);
    Rect::from_xywh(
        OUTER_PADDING + (index % columns) as f32 * (cell_width + CELL_GAP),
        OUTER_PADDING + (index / columns) as f32 * CELL_HEIGHT - scroll,
        cell_width,
        CELL_HEIGHT - CELL_GAP,
    )
}

enum SpecimenGlyphs {
    Vector(Path),
    Raster(Bitmap),
}

pub struct FontSpecimen {
    glyphs: SpecimenGlyphs,
    ink: Rect,
}

impl FontSpecimen {
    pub fn prepare(face: &FontFace, size: f32, color: Color) -> Result<Self, String> {
        let text = face
            .specimen_text()
            .ok_or("This font has no displayable specimen")?;
        if let Some(shaped) = face.specimen_outline(&text, size)? {
            let [x, y, right, bottom] = shaped.bounds.map(|value| value as f32);
            return Ok(Self {
                glyphs: SpecimenGlyphs::Vector(draw::outline(&shaped.outline)),
                ink: Rect::from_min_max(Vec2::new(x, y), Vec2::new(right, bottom)),
            });
        }
        let glyph = text
            .chars()
            .find_map(|character| face.specimen_bitmap(character, size))
            .ok_or("This font has no visible specimen outlines or bitmap glyphs")?;
        let ink = Rect::from_min_size(
            Vec2::ZERO,
            Vec2::new(
                glyph.width as f32 / glyph.ppem_x,
                glyph.height as f32 / glyph.ppem_y,
            ) * size,
        );
        let bitmap = ika::portable_text::glyph_bitmap(glyph, color)?;
        Ok(Self {
            glyphs: SpecimenGlyphs::Raster(bitmap),
            ink,
        })
    }

    pub fn draw_centered(&self, canvas: &Canvas, area: Rect, color: Color) {
        if area.width() <= 0.0 || area.height() <= 0.0 || color.is_transparent() {
            return;
        }
        let scale = (area.size() / self.ink.size()).min_element().min(1.0);
        canvas.save();
        canvas.translate(area.center() - self.ink.center() * scale);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        match &self.glyphs {
            SpecimenGlyphs::Vector(path) => canvas.fill(path, color, FillRule::NonZero),
            SpecimenGlyphs::Raster(bitmap) => {
                canvas.image_sampled(ika_rect(self.ink), bitmap, color.a, ImageSampling::Bicubic);
            }
        }
        canvas.restore();
    }
}

pub fn draw_content(
    painter: &TimelinePainter<'_>,
    bounds: Rect,
    name: &str,
    glyphs: Option<&FontSpecimen>,
    google: bool,
    foreground: Color,
    (elapsed, spinner_style): (Duration, nori_ui::theme::SpinnerStyle),
) {
    let canvas = painter.canvas();
    let specimen_area = Rect::from_xywh(
        bounds.min.x + 8.0,
        bounds.min.y + 6.0,
        (bounds.width() - 16.0).max(0.0),
        (bounds.height() - 48.0).max(0.0),
    );
    if let Some(glyphs) = glyphs {
        glyphs.draw_centered(canvas, specimen_area, foreground);
    } else {
        let size = Vec2::splat(SPINNER_SIZE);
        spinner::draw_styled(
            canvas,
            Rect::from_min_size(specimen_area.center() - size / 2.0, size),
            foreground,
            elapsed,
            spinner_style,
        );
    }

    let label = Rect::from_xywh(
        bounds.min.x + 8.0,
        bounds.max.y - 38.0,
        (bounds.width() - if google { 34.0 } else { 16.0 }).max(0.0),
        28.0,
    );
    painter.centered_text_ellipsized(label, name, FontId::proportional(LABEL_SIZE), foreground);
    if google {
        nori_ui::icon(
            painter,
            "cloud-symbolic",
            Rect::from_xywh(bounds.max.x - 22.0, bounds.max.y - 31.0, 14.0, 14.0),
            foreground,
        );
    }
}
