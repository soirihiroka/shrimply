use ika::gpu::waveform::Mode as RgbMode;
use ika::gpu::{
    audio_scope::{AudioScope, FLOOR_DB, LOW_HZ, Plot},
    canvas::{Canvas, ImageSampling},
    wgpu::{Device, Queue, TextureView},
};
#[cfg(not(target_arch = "wasm32"))]
use panko::Mat3;
use panko::{Affine2, Color, Vec2};
use panko_core::{Time, time_from_frame, time_ratio_f64};
use shrimply_audio_engine::spectrogram::{self, Window};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_components_nori::{VirtualList, canvas::Stroke, tree::Row};
use shrimply_components_nori::{
    canvas::{FontId, Rect, TimelinePainter, ika_rect, vec2},
    tree::ROW_HEIGHT,
};
use shrimply_editor_state::player_state::Snapshot;
use shrimply_i18n::text;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::VideoItemContent;
use shrimply_project_document::{
    project::{AudioItem, ItemAddress, Project},
    time_format::playback_time,
};
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual_core::ebi::inspection::{FrameSource, FrameSources, RenderedElement};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    collections::HashSet,
    sync::{atomic::AtomicBool, mpsc},
};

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

#[derive(Clone, Copy, PartialEq)]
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
    #[cfg(not(target_arch = "wasm32"))]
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
            #[cfg(not(target_arch = "wasm32"))]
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
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.tree.hover = None;
            }
        }
    }
}

impl Pane {
    pub fn sync(
        &mut self,
        project: &Project,
        selection: &SharedSelectionState,
        player: Snapshot,
        #[cfg(not(target_arch = "wasm32"))] sources: Option<&FrameSources>,
        #[cfg(target_arch = "wasm32")] samples: impl FnOnce(&AudioItem, Window) -> spectrogram::Samples,
    ) -> bool {
        let focus = selection_state::focused_item_address(selection, project);
        let audio = focus
            .as_ref()
            .and_then(|address| project.audio_item(address));
        let context = audio.map(|_| Context::Audio);
        #[cfg(not(target_arch = "wasm32"))]
        let context = context.or_else(|| {
            focus
                .as_ref()
                .and_then(|address| project.video_item(address))
                .is_some_and(|item| matches!(&item.content, VideoItemContent::Ebi(_)))
                .then_some(Context::Ebi)
        });
        let selection_changed = (self.focus.as_ref(), self.context) != (focus.as_ref(), context);
        if selection_changed {
            self.mode = Mode::Selection;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.tree = Tree::default();
            }
        }
        self.focus = focus;
        self.context = context;
        let contextual = self.menu().1.rgb().is_none();
        let mut changed = selection_changed;
        if let Some(item) = audio.filter(|_| contextual) {
            let address = self.focus.as_ref().expect("focused audio clip");
            let track = address.track();
            let frame = player.position.as_frame(player.frame_rate);
            let position = project
                .timeline_time_to_sequence(&track, player.position)
                .unwrap_or(item.start);
            let interval = [frame.saturating_sub(1), frame.saturating_add(2)].map(|frame| {
                time_from_frame(frame, player.frame_rate)
                    .and_then(|time| project.timeline_time_to_sequence(&track, time))
                    .unwrap_or(position)
            });
            changed |= self.audio.update(
                item,
                Window::in_clip(item, interval),
                position.saturating_sub(item.start),
                player.revision,
                #[cfg(target_arch = "wasm32")]
                samples,
            );
        } else {
            self.audio.clear();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if contextual && context == Some(Context::Ebi) {
            let source = self.focus.as_ref().and_then(|address| {
                let sources = sources?;
                Some((
                    sources.get(address)?.clone(),
                    sources.element_tree(address)?.elements.clone(),
                ))
            });
            let (source, elements) = source.unzip();
            changed |= match (&self.tree.source, &source) {
                (Some(previous), Some(next)) => !previous.same_description(next),
                (None, None) => false,
                _ => true,
            };
            self.tree.source = source;
            let rebuild = match (&self.tree.elements, &elements) {
                (Some(previous), Some(next)) => {
                    !Arc::ptr_eq(previous, next)
                        && (previous.len() != next.len()
                            || previous.iter().zip(next.iter()).any(|(old, new)| {
                                old.id != new.id || old.depth != new.depth || old.kind != new.kind
                            }))
                }
                (None, None) => false,
                _ => true,
            };
            self.tree.elements = elements;
            if rebuild {
                self.tree.rebuild();
                changed = true;
            }
        }
        changed
    }

    pub fn suspend(&mut self) {
        self.audio.clear();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.tree.hover = None;
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl Pane {
    pub fn hover(&mut self, y: Option<f32>, height: f32) -> bool {
        if self.menu() != (Some(Context::Ebi), Mode::Selection) {
            return false;
        }
        let before = self.tree.hovered_row(height);
        self.tree.hover = y;
        before != self.tree.hovered_row(height)
    }

    pub fn highlight(&self, sources: Option<&FrameSources>, height: f32) -> Option<[[f32; 2]; 4]> {
        if self.menu() != (Some(Context::Ebi), Mode::Selection) {
            return None;
        }
        let frame = sources?.element_tree(self.focus.as_ref()?)?;
        if !Arc::ptr_eq(&frame.elements, self.tree.elements.as_ref()?) {
            return None;
        }
        let (element, _) = self.tree.row(self.tree.hovered_row(height)?)?;
        Some(element.quad.map(|point| {
            frame
                .transform
                .transform_point2(Vec2::from_array(point))
                .to_array()
        }))
    }

    pub fn pending(&self) -> bool {
        self.audio.pending()
            && self.context == Some(Context::Audio)
            && self.menu().1.rgb().is_none()
    }

    pub fn element_list(&mut self) -> Option<&mut VirtualList> {
        (self.menu() == (Some(Context::Ebi), Mode::Selection)).then_some(&mut self.tree.list)
    }

    pub fn measure_elements(&mut self, height: f32) -> Option<&mut VirtualList> {
        let extent = self.tree.visible.len() as f32 * ROW_HEIGHT;
        let list = self.element_list()?;
        list.set_extent(extent, height);
        Some(list)
    }

    pub fn scroll(&mut self, delta: f32, height: f32) -> bool {
        self.measure_elements(height)
            .is_some_and(|list| list.scroll(delta, false))
    }

    pub fn toggle(&mut self, y: f32, height: f32) -> bool {
        if self.menu() != (Some(Context::Ebi), Mode::Selection) {
            return false;
        }
        let Some((element, true)) = self
            .tree
            .row_at(y, height)
            .and_then(|row| self.tree.row(row))
        else {
            return false;
        };
        let id = element.id.clone();
        if !self.tree.collapsed.remove(&id) {
            self.tree.collapsed.insert(id);
        }
        self.tree.rebuild();
        self.measure_elements(height);
        true
    }
}
impl Pane {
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
            #[cfg(not(target_arch = "wasm32"))]
            Some(Context::Ebi) => self.tree.draw(&painter, bounds, foreground),
            Some(Context::Audio) => {
                let mode = self.menu().1;
                let texture = self
                    .audio
                    .plot
                    .as_ref()
                    .and_then(|(_, result)| result.as_ref().ok()?.as_ref())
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
            #[cfg(target_arch = "wasm32")]
            Some(Context::Ebi) => unreachable!(),
            None => {}
        }
        drop(painter);
        Ok(canvas)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn draw_highlight(canvas: &Canvas, quad: Option<[[f32; 2]; 4]>, canvas_to_screen: Mat3) {
    let Some(quad) = quad else { return };
    let points = quad.map(|point| canvas_to_screen.transform_point2(Vec2::from_array(point)));
    if points.iter().any(|point| !point.is_finite()) {
        return;
    }
    let accent = shrimply_preview_provider_nori::selection_color();
    let painter = TimelinePainter::new(canvas);
    let [r, g, b, _] = accent.to_array();
    painter.convex_polygon(&points, Color::new(r, g, b, 0.22), Stroke::none());
    shrimply_preview_provider_nori::draw_control_polyline(canvas, &points, true, accent);
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Tree {
    elements: Option<Arc<[RenderedElement]>>,
    source: Option<Arc<FrameSource>>,
    hover: Option<f32>,
    visible: Vec<usize>,
    collapsed: HashSet<String>,
    list: VirtualList,
}

#[cfg(not(target_arch = "wasm32"))]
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

    fn offset(&self, height: f32) -> f32 {
        self.list.offset().min(VirtualList::max_offset(
            self.visible.len(),
            ROW_HEIGHT,
            height,
        ))
    }

    fn row_at(&self, y: f32, height: f32) -> Option<usize> {
        if !(0.0..height).contains(&y) {
            return None;
        }
        let index = ((y + self.offset(height)) / ROW_HEIGHT) as usize;
        (index < self.visible.len()).then_some(index)
    }

    fn hovered_row(&self, height: f32) -> Option<usize> {
        self.row_at(self.hover?, height)
    }

    fn draw(&self, painter: &TimelinePainter<'_>, bounds: Rect, color: Color) {
        let rows = VirtualList::cells_at(
            bounds,
            self.visible.len(),
            ROW_HEIGHT,
            0.,
            self.offset(bounds.height()),
        );
        if self.visible.is_empty() {
            painter.system_text_ellipsized(
                bounds,
                text("No visible Ebi elements"),
                FontId::proportional(12.0),
                color,
            );
            return;
        }
        for (index, rect) in rows {
            let (element, expandable) = self.row(index).expect("visible tree row");
            let kind = element.kind.unwrap_or("Group");
            let utilities = self
                .source
                .as_ref()
                .and_then(|source| source.element_utilities(&element.id));
            let label = if let Some(utilities) = utilities {
                format!("<{kind} class=\"{utilities}\">")
            } else {
                format!("<{kind}>")
            };
            Row {
                label: &label,
                depth: element.depth,
                expanded: expandable.then(|| !self.collapsed.contains(&element.id)),
            }
            .draw(
                painter,
                rect,
                color,
                self.hovered_row(bounds.height()) == Some(index),
            );
        }
    }
}

struct AudioInput {
    id: u64,
    samples: Arc<[[f32; 2]]>,
}

#[cfg(not(target_arch = "wasm32"))]
struct AudioWork {
    cancel: Arc<AtomicBool>,
    request: mpsc::SyncSender<Window>,
    result: mpsc::Receiver<(Window, spectrogram::Samples)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for AudioWork {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Audio {
    key: Option<(uuid::Uuid, u64)>,
    #[cfg(not(target_arch = "wasm32"))]
    running: Option<AudioWork>,
    #[cfg(not(target_arch = "wasm32"))]
    requested: Option<Window>,
    plot: Option<(Window, Result<Option<AudioInput>, String>)>,
    position: Time,
}

impl Audio {
    fn clear(&mut self) {
        *self = Self::default();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pending(&self) -> bool {
        self.running.is_some() && self.requested != self.plot.as_ref().map(|(window, _)| *window)
    }

    fn set_plot(&mut self, window: Window, samples: spectrogram::Samples) {
        let samples = samples.map(|samples| {
            samples.map(|samples| {
                static NEXT_INPUT: AtomicU64 = AtomicU64::new(0);
                AudioInput {
                    id: NEXT_INPUT.fetch_add(1, Ordering::Relaxed),
                    samples,
                }
            })
        });
        self.plot = Some((window, samples));
    }

    #[cfg(target_arch = "wasm32")]
    fn update(
        &mut self,
        item: &AudioItem,
        window: Window,
        position: Time,
        revision: u64,
        samples: impl FnOnce(&AudioItem, Window) -> spectrogram::Samples,
    ) -> bool {
        let key = (item.id, revision);
        let moved = self.position != position;
        self.position = position;
        if self.key == Some(key) && self.plot.as_ref().is_some_and(|(last, _)| *last == window) {
            return moved;
        }
        self.key = Some(key);
        self.set_plot(window, samples(item, window));
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn update(&mut self, item: &AudioItem, window: Window, position: Time, revision: u64) -> bool {
        let key = (item.id, revision);
        let mut changed = false;
        if self.key != Some(key) {
            self.clear();
            self.key = Some(key);
            changed = true;
            let (request, windows) = mpsc::sync_channel(1);
            let (send, result) = mpsc::channel();
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = cancel.clone();
            let item = item.clone();
            match std::thread::Builder::new()
                .name("clip-spectrogram".into())
                .spawn(move || {
                    spectrogram::render_windows(&item, windows, send, move || {
                        stop.load(Ordering::Relaxed)
                    })
                }) {
                Ok(_) => {
                    self.running = Some(AudioWork {
                        cancel,
                        request,
                        result,
                    })
                }
                Err(error) => self.plot = Some((window, Err(error.to_string()))),
            }
        }
        changed |= self.position != position && self.plot.is_some();
        self.position = position;
        if let Some(work) = &self.running {
            if self.requested != Some(window) && work.request.try_send(window).is_ok() {
                self.requested = Some(window);
            }
            if let Some((window, samples)) = work.result.try_iter().last() {
                self.set_plot(window, samples);
                changed = true;
            }
        }
        changed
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
        let (Some((window, _)), Some(image)) = (&self.plot, image) else {
            let message = match self.plot.as_ref() {
                Some((_, Ok(None))) => text("No preview available"),
                Some((_, Err(error))) => std::borrow::Cow::Borrowed(error.as_str()),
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
        if mode != Mode::Spectrum && (window.start..=window.end).contains(&self.position) {
            let fraction = time_ratio_f64(
                self.position.saturating_sub(window.start),
                window.end.saturating_sub(window.start),
            );
            let x = 8.0 + width * fraction as f32;
            shrimply_preview_provider_nori::draw_control_line(
                painter.canvas(),
                vec2(x, 8.0),
                vec2(x, height + 8.0),
                shrimply_preview_provider_nori::selection_color(),
            );
        }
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
