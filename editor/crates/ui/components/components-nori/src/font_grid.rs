use hashbrown::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::thread;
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
    canvas::{Align2, FontId, TimelinePainter, ika_rect},
    spinner,
};
use nori::button;

pub const CELL_HEIGHT: f32 = 224.0;
const OUTER_PADDING: f32 = 16.0;
const CELL_GAP: f32 = 8.0;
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
            #[cfg(target_arch = "wasm32")]
load: impl AsyncFn(K)->Result<FontSpecimen,String>+'static,
        #[cfg(not(target_arch = "wasm32"))]
        load: impl Fn(&K) -> Result<FontSpecimen, String> + Send + Sync + 'static,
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
                let worker=async move {
                while let Ok(job)=jobs.recv().await {
                    let wanted = visible
                            .lock()
                            .unwrap_or_else(|_| panic!("visible font lock died"))
                            .get(&job.key)
                            .is_some_and(|generation| *generation == job.generation);
                        let specimen = if wanted {
                            #[cfg(target_arch = "wasm32")]
let result=load(job.key.clone()).await;
                        #[cfg(not(target_arch = "wasm32"))]
let result=load(&job.key);
                        result
                        } else {
                            Err("font left the viewport".to_string())
                        };
                        let _ = results.try_send(LoadResult {
                            key: job.key,
                            generation: job.generation,
                            specimen,
                        });
                    }
                };
                #[cfg(not(target_arch = "wasm32"))]
thread::spawn(move || pollster::block_on(worker));
                #[cfg(target_arch = "wasm32")]
wasm_bindgen_futures::spawn_local(worker);
            }
            Self {
                jobs,
                results,
                visible,
                current_visible: HashSet::new(),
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
            let next = range.clone().map(&mut key_at).collect::<HashSet<_>>();
            if next != self.current_visible {
                self.generation = self.generation.wrapping_add(1);
                self.current_visible = next;
                self.pending
                    .retain(|key, _| self.current_visible.contains(key));
                let mut visible = self
                    .visible
                    .lock()
                    .unwrap_or_else(|_| panic!("visible font lock died"));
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
                if self.generation == result.generation
                    && self.current_visible.contains(&result.key)
                {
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
pub struct Specimen<'a> {
    pub label: &'a str,
    pub glyphs: Option<&'a FontSpecimen>,
    pub selected: bool,
    pub google: bool,
    pub button: &'a mut button::Button,
}

pub fn columns(width: f32) -> usize {
    (((width - OUTER_PADDING * 2.0 + CELL_GAP) / (MIN_CELL_WIDTH + CELL_GAP)).floor() as usize)
        .max(1)
}

pub fn content_height(width: f32, item_count: usize) -> f32 {
    let rows = item_count.div_ceil(columns(width));
    OUTER_PADDING * 2.0 + rows as f32 * CELL_HEIGHT
}

pub fn visible_range(
    width: f32,
    scroll: f32,
    viewport_height: f32,
    item_count: usize,
) -> Range<usize> {
    let columns = columns(width);
    let first_row = ((scroll - OUTER_PADDING).max(0.0) / CELL_HEIGHT).floor() as usize;
    let last_row =
        ((scroll + viewport_height - OUTER_PADDING).max(0.0) / CELL_HEIGHT).ceil() as usize;
    first_row.saturating_mul(columns).min(item_count)
        ..last_row.saturating_mul(columns).min(item_count)
}

pub fn cell_bounds(width: f32, scroll: f32, index: usize) -> Rect {
    let columns = columns(width);
    let usable_width = (width - OUTER_PADDING * 2.0).max(1.0);
    let cell_width = (usable_width - CELL_GAP * (columns - 1) as f32) / columns as f32;
    let column = index % columns;
    let row = index / columns;
    Rect::from_xywh(
        OUTER_PADDING + column as f32 * (cell_width + CELL_GAP),
        OUTER_PADDING + row as f32 * CELL_HEIGHT - scroll,
        cell_width,
        CELL_HEIGHT - CELL_GAP,
    )
}

pub fn hit_test(width: f32, scroll: f32, point: Vec2, item_count: usize) -> Option<usize> {
    let columns = columns(width);
    let usable_width = (width - OUTER_PADDING * 2.0).max(1.0);
    let cell_width = (usable_width - CELL_GAP * (columns - 1) as f32) / columns as f32;
    let x = point.x - OUTER_PADDING;
    let y = point.y + scroll - OUTER_PADDING;
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let column = (x / (cell_width + CELL_GAP)).floor() as usize;
    let row = (y / CELL_HEIGHT).floor() as usize;
    if column >= columns {
        return None;
    }
    let index = row.checked_mul(columns)?.checked_add(column)?;
    (index < item_count && cell_bounds(width, scroll, index).contains(point)).then_some(index)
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

pub fn draw_specimen(
    painter: &TimelinePainter<'_>,
    bounds: Rect,
    specimen: Specimen<'_>,
    foreground: Color,
    elapsed: Duration,
) -> bool {
    let canvas = painter.canvas();
    let draw = specimen.button.draw(
        button::Config::new(bounds, foreground)
            .style(button::Style::Flat)
            .radius(button::Radius::Fixed(12.0))
            .padding(button::Padding::None)
            .checked(specimen.selected),
    );
    draw.paint(canvas);
    draw_content(
        painter,
        bounds,
        specimen.label,
        specimen.glyphs,
        specimen.google,
        foreground,
        elapsed,
    );
    draw.animating
}

pub fn draw_content(
    painter: &TimelinePainter<'_>,
    bounds: Rect,
    name: &str,
    glyphs: Option<&FontSpecimen>,
    google: bool,
    foreground: Color,
    elapsed: Duration,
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
        spinner::draw(
            canvas,
            Rect::from_min_size(specimen_area.center() - size / 2.0, size),
            foreground,
            elapsed,
        );
    }

    let label = Rect::from_xywh(
        bounds.min.x + 8.0,
        bounds.max.y - 38.0,
        (bounds.width() - if google { 34.0 } else { 16.0 }).max(0.0),
        28.0,
    );
    let font = FontId::proportional(LABEL_SIZE);
    if font.width(name) > label.width() {
        painter.system_text_ellipsized(label, name, font, foreground);
    } else {
        painter.text(
            label.center(),
            Align2::CENTER_CENTER,
            name,
            font,
            foreground,
        );
    }
    if google {
        ika::icons::draw(
            canvas,
            "cloud-symbolic",
            draw::rect([
                bounds.max.x - 22.0,
                bounds.max.y - 31.0,
                bounds.max.x - 8.0,
                bounds.max.y - 17.0,
            ]),
            foreground,
        )
        .expect("bundled Google Fonts cloud icon");
    }
}
