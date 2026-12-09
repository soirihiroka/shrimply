use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
};

use ika::gpu::{
    audio_scope::{AudioScope, FLOOR_DB, LOW_HZ, Plot},
    canvas::{Canvas, ImageSampling},
    waveform::Mode as RgbMode,
    wgpu::{Device, Queue, TextureView},
};
use panko::{Affine2, Color, Vec2};
use shrimply_audio_engine::spectrogram::{self, Window};
use shrimply_components_nori::{
    canvas::{FontId, Rect, TimelinePainter, ika_rect, vec2},
    tree::{ROW_HEIGHT, Row},
};
use shrimply_editor_state::player_state::Snapshot;
use shrimply_i18n::text;
use shrimply_project_document::{
    project::{AudioItem, ItemAddress, Project, VideoItemContent},
    time_format::playback_time,
};
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use shrimply_visual_core::ebi::inspection::{FrameSources, RenderedElement};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Audio,
    Ebi,
}

impl Context {
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "Spectrogram",
            Self::Ebi => "Ebi Element Tree",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Mode {
    Selection,
    Waveform,
    Parade,
    Spectrum,
    StereoWaveform,
}

impl Mode {
    pub const ALL: [Self; 5] = [
        Self::Selection,
        Self::Spectrum,
        Self::StereoWaveform,
        Self::Waveform,
        Self::Parade,
    ];

    pub fn from_tag(tag: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| *mode as i32 == tag)
    }

    pub fn label(self, context: Option<Context>) -> Option<&'static str> {
        match self {
            Self::Selection => context.map(Context::label),
            Self::Spectrum => (context == Some(Context::Audio)).then_some("Frequency Spectrum"),
            Self::StereoWaveform => (context == Some(Context::Audio)).then_some("Stereo Waveform"),
            Self::Waveform => Some("Waveform"),
            Self::Parade => Some("RGB Parade"),
        }
    }

    pub fn menu_label(self, context: Option<Context>) -> Option<std::borrow::Cow<'static, str>> {
        self.label(context).map(text)
    }

    pub fn rgb(self) -> Option<RgbMode> {
        match self {
            Self::Selection | Self::Spectrum | Self::StereoWaveform => None,
            Self::Waveform => Some(RgbMode::Waveform),
            Self::Parade => Some(RgbMode::Parade),
        }
    }

    fn audio(self) -> Option<Plot> {
        match self {
            Self::Selection => Some(Plot::Spectrogram),
            Self::Spectrum => Some(Plot::Spectrum),
            Self::StereoWaveform => Some(Plot::Waveform),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Viewport {
    pub size: [u32; 2],
    pub scale: f32,
    pub dark: bool,
}

impl Viewport {
    pub fn background(self) -> Color {
        if self.dark {
            Color::new(0.13, 0.13, 0.14, 1.0)
        } else {
            Color::new(0.96, 0.96, 0.97, 1.0)
        }
    }
}

pub struct Pane {
    focus: Option<ItemAddress>,
    context: Option<Context>,
    mode: Mode,
    rgb: Mode,
    audio: Audio,
    tree: Tree,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            focus: None,
            context: None,
            mode: Mode::Selection,
            rgb: Mode::Waveform,
            audio: Audio::default(),
            tree: Tree::default(),
        }
    }
}

impl Pane {
    pub fn menu(&self) -> (Option<Context>, Mode) {
        (
            self.context,
            if self.mode.label(self.context).is_some() {
                self.mode
            } else {
                self.rgb
            },
        )
    }

    pub fn select(&mut self, mode: Mode) {
        self.mode = mode;
        if mode.rgb().is_some() {
            self.rgb = mode;
        }
    }

    pub fn sync(
        &mut self,
        project: &Project,
        selection: &SharedSelectionState,
        player: Snapshot,
        sources: Option<&FrameSources>,
    ) -> bool {
        let focus = selection_state::focused_item_address(selection, project);
        let audio = focus
            .as_ref()
            .and_then(|address| project.audio_item(address));
        let context = if audio.is_some() {
            Some(Context::Audio)
        } else if focus
            .as_ref()
            .and_then(|address| project.video_item(address))
            .is_some_and(|item| matches!(&item.content, VideoItemContent::Ebi(_)))
        {
            Some(Context::Ebi)
        } else {
            None
        };
        let selection_changed = (self.focus.as_ref(), self.context) != (focus.as_ref(), context);
        if selection_changed {
            self.mode = Mode::Selection;
            self.tree = Tree::default();
        }
        self.focus = focus;
        self.context = context;
        let contextual = self.menu().1.rgb().is_none();
        let mut changed = selection_changed;
        if let Some(item) = audio.filter(|_| contextual) {
            let address = self.focus.as_ref().expect("focused audio clip");
            let position = project
                .timeline_time_to_sequence(&address.track(), player.position)
                .unwrap_or(item.start);
            changed |= self
                .audio
                .update(item, Window::near(item, position), player.revision);
        } else {
            self.audio.clear();
        }
        if contextual && context == Some(Context::Ebi) {
            let elements = sources
                .and_then(|sources| sources.element_tree(self.focus.as_ref()?))
                .cloned();
            if self.tree.elements != elements {
                self.tree.elements = elements;
                self.tree.rebuild();
                changed = true;
            }
        }
        changed
    }

    pub fn suspend(&mut self) {
        self.audio.clear();
    }

    pub fn pending(&self) -> bool {
        self.audio.running.is_some()
            && self.context == Some(Context::Audio)
            && self.menu().1.rgb().is_none()
    }

    pub fn scroll(&mut self, delta: f32, height: f32) -> bool {
        if self.menu() != (Some(Context::Ebi), Mode::Selection) {
            return false;
        }
        self.tree.scroll(delta, height)
    }

    pub fn toggle(&mut self, y: f32, height: f32) -> bool {
        if self.menu() != (Some(Context::Ebi), Mode::Selection) {
            return false;
        }
        let offset = self.tree.offset.min(self.tree.limit(height));
        let index = ((y + offset) / ROW_HEIGHT) as usize;
        let Some((element, true)) = self.tree.row(index) else {
            return false;
        };
        let id = element.id.clone();
        if !self.tree.collapsed.remove(&id) {
            self.tree.collapsed.insert(id);
        }
        self.tree.rebuild();
        self.tree.scroll(0.0, height);
        true
    }

    pub fn canvas(
        &self,
        viewport: Viewport,
        gpu_audio: &mut Option<AudioScope>,
        device: &Device,
        queue: &Queue,
    ) -> Result<Canvas, String> {
        let canvas = Canvas::new(viewport.size);
        let scale = viewport.scale.max(1.0);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        let [width, height] = viewport.size.map(|side| side as f32 / scale);
        let foreground = if viewport.dark {
            Color::WHITE
        } else {
            Color::BLACK
        };
        let painter = TimelinePainter::new(&canvas);
        let bounds = Rect::from_xywh(0.0, 0.0, width, height);
        match self.context {
            Some(Context::Ebi) => self.tree.draw(&painter, bounds, foreground),
            Some(Context::Audio) => {
                let mode = self.menu().1;
                let texture = self
                    .audio
                    .plot
                    .as_ref()
                    .and_then(|result| result.as_ref().ok()?.as_ref())
                    .zip(mode.audio())
                    .map(|(input, plot)| {
                        gpu_audio
                            .get_or_insert_with(|| AudioScope::new(device))
                            .update(
                                device,
                                queue,
                                input.id,
                                &input.samples,
                                spectrogram::SAMPLE_RATE,
                                plot,
                            )
                    })
                    .transpose()?;
                self.audio.draw(&painter, bounds, foreground, mode, texture);
            }
            None => {}
        }
        drop(painter);
        Ok(canvas)
    }
}

#[derive(Default)]
struct Tree {
    elements: Option<Arc<[RenderedElement]>>,
    visible: Vec<usize>,
    collapsed: HashSet<String>,
    offset: f32,
}

impl Tree {
    fn rebuild(&mut self) {
        self.visible.clear();
        let mut hidden_below = usize::MAX;
        for (index, element) in self
            .elements
            .as_deref()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if element.depth <= hidden_below {
                self.visible.push(index);
                hidden_below = if self.collapsed.contains(&element.id) {
                    element.depth
                } else {
                    usize::MAX
                };
            }
        }
    }

    fn row(&self, index: usize) -> Option<(&RenderedElement, bool)> {
        let elements = self.elements.as_deref()?;
        let index = *self.visible.get(index)?;
        let element = &elements[index];
        Some((
            element,
            elements
                .get(index + 1)
                .is_some_and(|next| next.depth > element.depth),
        ))
    }

    fn limit(&self, height: f32) -> f32 {
        (self.visible.len() as f32 * ROW_HEIGHT - height).max(0.0)
    }

    fn scroll(&mut self, delta: f32, height: f32) -> bool {
        let limit = self.limit(height);
        let offset = (self.offset.min(limit) + delta).clamp(0.0, limit);
        if self.offset == offset {
            return false;
        }
        self.offset = offset;
        true
    }

    fn draw(&self, painter: &TimelinePainter<'_>, bounds: Rect, color: Color) {
        if self.visible.is_empty() {
            painter.system_text_ellipsized(
                bounds,
                text("No visible Ebi elements"),
                FontId::proportional(12.0),
                color,
            );
            return;
        }
        let offset = self.offset.min(self.limit(bounds.height()));
        let first = (offset / ROW_HEIGHT) as usize;
        let stop = (first + (bounds.height() / ROW_HEIGHT) as usize + 2).min(self.visible.len());
        for index in first..stop {
            let (element, expandable) = self.row(index).expect("visible tree row");
            let label = element.kind.map(|kind| format!("<{kind}>  {}", element.id));
            Row {
                label: label.as_deref().unwrap_or(&element.id),
                depth: element.depth,
                expanded: expandable.then(|| !self.collapsed.contains(&element.id)),
            }
            .draw(
                painter,
                Rect::from_xywh(
                    0.0,
                    index as f32 * ROW_HEIGHT - offset,
                    bounds.width(),
                    ROW_HEIGHT,
                ),
                color,
                false,
            );
        }
    }
}

type AudioResult = Result<Option<Vec<[f32; 2]>>, String>;

struct AudioInput {
    id: u64,
    samples: Vec<[f32; 2]>,
}

struct AudioWork {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<AudioResult>,
}

#[derive(Default)]
struct Audio {
    key: Option<(uuid::Uuid, u64, Window)>,
    running: Option<AudioWork>,
    plot: Option<Result<Option<AudioInput>, String>>,
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Audio {
    fn clear(&mut self) {
        if let Some(work) = self.running.as_ref() {
            work.cancel.store(true, Ordering::Relaxed);
        }
        self.key = None;
        self.plot = None;
    }

    fn update(&mut self, item: &AudioItem, window: Window, revision: u64) -> bool {
        let key = (item.id, revision, window);
        let mut changed = false;
        if let Some(work) = self.running.as_ref() {
            match work.result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    if self.key != Some(key) && self.key.is_some() {
                        self.clear();
                        changed = true;
                    }
                    return changed;
                }
                completed => {
                    if self.key == Some(key) && !work.cancel.load(Ordering::Relaxed) {
                        self.plot = Some(
                            completed
                                .unwrap_or_else(|_| Err("Spectrogram worker stopped".into()))
                                .map(|samples| {
                                    samples.map(|samples| {
                                        static NEXT_INPUT: AtomicU64 = AtomicU64::new(0);
                                        AudioInput {
                                            id: NEXT_INPUT.fetch_add(1, Ordering::Relaxed),
                                            samples,
                                        }
                                    })
                                }),
                        );
                        changed = true;
                    } else {
                        self.key = None;
                    }
                    self.running = None;
                }
            }
        }
        if self.key == Some(key) {
            return changed;
        }
        self.key = Some(key);
        self.plot = None;
        let (send, result) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let item = item.clone();
        match std::thread::Builder::new()
            .name("clip-spectrogram".into())
            .spawn(move || {
                let _ = send.send(window.render(&item, move || stop.load(Ordering::Relaxed)));
            }) {
            Ok(_) => self.running = Some(AudioWork { cancel, result }),
            Err(error) => self.plot = Some(Err(error.to_string())),
        }
        true
    }

    fn draw(
        &self,
        painter: &TimelinePainter<'_>,
        bounds: Rect,
        color: Color,
        mode: Mode,
        image: Option<&TextureView>,
    ) {
        let font = FontId::proportional(12.0);
        let (Some((_, _, window)), Some(image)) = (self.key, image) else {
            let message = match self.plot.as_ref() {
                Some(Ok(None)) => text("No preview available"),
                Some(Err(error)) => std::borrow::Cow::Borrowed(error.as_str()),
                _ => text("Preparing audio…"),
            };
            painter.system_text_ellipsized(bounds, message, font, color);
            return;
        };
        let high_frequency = format!("{} kHz", spectrogram::SAMPLE_RATE / 2000);
        let low_frequency = format!("{LOW_HZ} Hz");
        let (high, low, start, end) = match mode {
            Mode::Spectrum => (
                "0 dB".to_owned(),
                format!("{FLOOR_DB} dB"),
                low_frequency,
                high_frequency,
            ),
            Mode::StereoWaveform => (
                text("Left").into_owned(),
                text("Right").into_owned(),
                playback_time(window.start),
                playback_time(window.end),
            ),
            _ => (
                high_frequency,
                low_frequency,
                playback_time(window.start),
                playback_time(window.end),
            ),
        };
        let width = bounds.width() - font.width(&high).max(font.width(&low)) - 22.0;
        let height = bounds.height() - ROW_HEIGHT - 8.0;
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        painter.canvas().image_view_premultiplied(
            ika_rect(Rect::from_xywh(8.0, 8.0, width, height)),
            image,
            1.0,
            ImageSampling::Linear,
        );
        let y = if mode == Mode::StereoWaveform {
            [height * 0.25, height * 0.75]
        } else {
            [8.0, height - 4.0]
        };
        painter.system_text(vec2(width + 14.0, y[0]), high, font, color);
        painter.system_text(vec2(width + 14.0, y[1]), low, font, color);
        painter.system_text(vec2(8.0, height + 12.0), start, font, color);
        painter.system_text(
            vec2((width + 8.0 - font.width(&end)).max(8.0), height + 12.0),
            end,
            font,
            color,
        );
    }
}
