use ika::gpu::{
    audio_scope::{AudioScope, FLOOR_DB, LOW_HZ, Plot, Request as AudioRequest},
    canvas::{Canvas, ImageSampling},
    waveform::Mode as RgbMode,
    wgpu::{Device, Queue, TextureView},
};
use panko::{Affine2, Color, Vec2};
use panko_core::{Time, time_from_frame, time_ratio_f64};
use shrimply_audio_engine::spectrogram::{self, Window};
use shrimply_components_nori::{
    VirtualList,
    canvas::{FontId, Painter, Rect, ika_rect, vec2},
    tree::{ROW_HEIGHT, RowPart, VisibleRow, flatten_visible},
};
use shrimply_editor_state::player_state::Snapshot;
use shrimply_i18n::text;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::AudioTrack;
use shrimply_project_document::{
    project::{AudioItem, AudioSource, ItemAddress, Project, VideoItemContent},
    time_format::playback_time,
};
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual_core::ebi::inspection::FrameSources;
use shrimply_visual_core::ebi::inspection::{ElementTree, FrameSource, RenderedElement};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{atomic::AtomicBool, mpsc};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Audio,
    Ebi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Mode {
    Selection,
    Spectrogram,
    Waveform,
    Parade,
    Spectrum,
    StereoWaveform,
    Console,
    Vectorscope,
    Histogram,
    Cie,
}

impl Mode {
    pub const ALL: [Self; 10] = [
        Self::Selection,
        Self::Console,
        Self::Spectrogram,
        Self::Spectrum,
        Self::StereoWaveform,
        Self::Waveform,
        Self::Parade,
        Self::Vectorscope,
        Self::Histogram,
        Self::Cie,
    ];

    pub fn label(self, context: Option<Context>) -> Option<&'static str> {
        match self {
            Self::Selection => (context == Some(Context::Ebi)).then_some("Ebi Element Tree"),
            Self::Spectrogram => Some("Spectrogram"),
            Self::Spectrum => Some("Frequency Spectrum"),
            Self::StereoWaveform => Some("Stereo Waveform"),
            Self::Waveform => Some("Waveform"),
            Self::Parade => Some("RGB Parade"),
            Self::Vectorscope => Some("Vectorscope"),
            Self::Histogram => Some("Histogram"),
            Self::Cie => Some("CIE Chromaticity"),
            Self::Console => Some("Console"),
        }
    }

    pub fn menu_label(self, context: Option<Context>) -> Option<std::borrow::Cow<'static, str>> {
        self.label(context).map(text)
    }

    pub fn rgb(self) -> Option<RgbMode> {
        match self {
            Self::Waveform => Some(RgbMode::Waveform),
            Self::Parade => Some(RgbMode::Parade),
            Self::Vectorscope => Some(RgbMode::Vectorscope),
            Self::Histogram => Some(RgbMode::Histogram),
            Self::Cie => Some(RgbMode::Cie),
            _ => None,
        }
    }

    pub fn is_audio(self) -> bool {
        self.audio().is_some()
    }

    fn audio(self) -> Option<Plot> {
        match self {
            Self::Spectrogram => Some(Plot::Spectrogram),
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
    pub background: Color,
    pub foreground: Color,
    pub accent: Color,
}

pub struct Pane {
    focus: Option<ItemAddress>,
    context: Option<Context>,
    mode: Mode,
    rgb: Mode,
    audio: Audio,
    pub tree: Tree,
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
    pub fn is_console(&self) -> bool {
        self.mode == Mode::Console
    }

    pub fn is_ebi(&self) -> bool {
        self.menu() == (Some(Context::Ebi), Mode::Selection)
    }

    pub fn menu(&self) -> (Option<Context>, Mode) {
        let active = if self.mode.label(self.context).is_some() {
            self.mode
        } else if self.context == Some(Context::Audio) {
            Mode::Spectrogram
        } else {
            self.rgb
        };
        (self.context, active)
    }

    pub fn select(&mut self, mode: Mode) {
        self.mode = mode;
        if mode.rgb().is_some() {
            self.rgb = mode;
        }
        if !self.is_ebi() {
            self.tree.detach();
        }
    }

    pub fn sync(
        &mut self,
        project: &Project,
        selection: &SharedSelectionState,
        player: Snapshot,
        #[cfg(not(target_arch = "wasm32"))] sources: Option<&FrameSources>,
        #[cfg(target_arch = "wasm32")] elements: impl FnOnce(
            &ItemAddress,
        )
            -> Option<(Arc<FrameSource>, ElementTree)>,
        #[cfg(target_arch = "wasm32")] samples: impl FnOnce(
            Option<&AudioItem>,
            Window,
        ) -> spectrogram::Samples,
    ) -> bool {
        let focus = selection_state::focused_item_address(selection, project);
        let audio = focus.as_ref().and_then(|a| project.audio_item(a));
        let context = audio.map(|_| Context::Audio).or_else(|| {
            focus
                .as_ref()
                .and_then(|a| project.video_item(a))
                .is_some_and(|i| matches!(&i.content, VideoItemContent::Ebi(_)))
                .then_some(Context::Ebi)
        });
        let selection_changed = (self.focus.as_ref(), self.context) != (focus.as_ref(), context);
        if selection_changed {
            if !self.is_console() {
                match context {
                    Some(Context::Ebi) => self.mode = Mode::Selection,
                    Some(Context::Audio) if !self.mode.is_audio() => {
                        self.mode = Mode::Spectrogram;
                    }
                    _ => {}
                }
            }
            self.tree = Tree::default();
        }
        self.focus = focus;
        self.context = context;
        let audio_mode = self.menu().1.is_audio();
        let mut changed = selection_changed;
        if audio_mode {
            let frame = player.position.as_frame(player.frame_rate);
            let (window, position, source_key) = if let Some(item) = audio {
                let track = self.focus.as_ref().expect("focused audio clip").track();
                let position = project
                    .timeline_time_to_sequence(&track, player.position)
                    .unwrap_or(item.start);
                let interval = [frame.saturating_sub(1), frame.saturating_add(2)].map(|f| {
                    time_from_frame(f, player.frame_rate)
                        .and_then(|t| project.timeline_time_to_sequence(&track, t))
                        .unwrap_or(position)
                });
                let window = Window::in_clip(item, interval);
                let window = if matches!(item.source, AudioSource::FoldedSequence(_)) {
                    Window {
                        start: item.start.saturating_add(window.start),
                        end: item.start.saturating_add(window.end),
                    }
                } else {
                    window
                };
                let display_position = if matches!(item.source, AudioSource::FoldedSequence(_)) {
                    position.clamp(item.start, item.end)
                } else {
                    position.saturating_sub(item.start)
                };
                (window, display_position, Some(item.id))
            } else {
                let interval = [frame.saturating_sub(1), frame.saturating_add(2)]
                    .map(|f| time_from_frame(f, player.frame_rate).unwrap_or(player.position));
                (
                    Window::in_project(project, interval),
                    player.position.min(project.duration()),
                    None,
                )
            };
            changed |= self.audio.update(
                #[cfg(not(target_arch = "wasm32"))]
                project,
                audio,
                source_key,
                window,
                position,
                player.revision,
                #[cfg(target_arch = "wasm32")]
                samples,
            );
        } else {
            self.audio.clear();
        }
        if self.is_ebi() {
            #[cfg(target_arch = "wasm32")]
            let source = self.focus.as_ref().and_then(elements);
            #[cfg(not(target_arch = "wasm32"))]
            let source = self.focus.as_ref().and_then(|address| {
                let sources = sources?;
                Some((
                    sources.get(address)?.clone(),
                    sources.element_tree(address)?.clone(),
                ))
            });
            self.tree.update(source);
        }
        changed
    }

    pub fn suspend(&mut self) {
        self.audio.clear();
        self.tree.detach();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn pending(&self) -> bool {
        self.audio.pending() && self.menu().1.is_audio()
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
        let [width, height] = viewport.size.map(|s| s as f32 / scale);
        let painter = Painter::new(&canvas);
        let bounds = Rect::from_xywh(0.0, 0.0, width, height);
        let mode = self.menu().1;
        if let Some(plot) = mode.audio() {
            let layout = self.audio.layout(bounds, mode, scale);
            let texture = layout.as_ref().and_then(|layout| {
                let input = self.audio.plot.as_ref()?.1.as_ref().ok()?.as_ref()?;
                Some(
                    gpu_audio
                        .get_or_insert_with(|| AudioScope::new(device))
                        .update(
                            device,
                            queue,
                            AudioRequest {
                                id: input.id,
                                samples: &input.samples,
                                rate: spectrogram::SAMPLE_RATE,
                                plot,
                                size: layout.size,
                                scale,
                            },
                        ),
                )
            });
            let texture = texture.transpose()?;
            self.audio
                .draw(&painter, bounds, viewport, mode, layout, texture);
        }
        Ok(canvas)
    }
}

#[derive(Default)]
pub struct Tree {
    pub source: Option<Arc<FrameSource>>,
    frame: Option<ElementTree>,
    pub elements: Arc<[RenderedElement]>,
    pub visible: Vec<VisibleRow>,
    expanded: HashMap<Box<str>, bool>,
    pub selected: Option<usize>,
    pub selected_part: RowPart,
    pub hover: Option<usize>,
    pub picking: bool,
    pub list: VirtualList,
    pub properties: VirtualList,
}

impl Tree {
    pub fn detach(&mut self) {
        self.list.detach();
        self.properties.detach();
        self.picking = false;
        self.hover = None;
        self.frame = None;
    }

    fn update(&mut self, sample: Option<(Arc<FrameSource>, ElementTree)>) {
        let (source, frame) = sample.unzip();
        let elements = frame
            .as_ref()
            .map(|f| f.recording.element_tree())
            .unwrap_or_default();
        self.source = source;
        self.frame = frame;
        if !Arc::ptr_eq(&self.elements, &elements) {
            let changed = self.elements.len() != elements.len()
                || self
                    .elements
                    .iter()
                    .zip(elements.iter())
                    .any(|(a, b)| a.id != b.id || a.depth != b.depth);
            if changed {
                self.selected = self
                    .selected
                    .and_then(|i| elements.iter().position(|e| e.id == self.elements[i].id));
                if self.selected.is_none() {
                    self.properties.reset();
                }
                self.hover = None;
            }
            self.elements = elements;
            if changed {
                self.rebuild();
                if self.selected.is_none() {
                    self.selected = self.visible.first().map(|row| row.index);
                    self.selected_part = RowPart::Open;
                }
            }
        }
    }

    fn is_expanded(
        elements: &[RenderedElement],
        expanded: &HashMap<Box<str>, bool>,
        index: usize,
    ) -> Option<bool> {
        let element = elements.get(index)?;
        (elements.get(index + 1)?.depth > element.depth).then(|| {
            expanded
                .get(element.id.as_str())
                .copied()
                .unwrap_or(element.depth == 0)
        })
    }

    pub fn expanded(&self, index: usize) -> Option<bool> {
        Self::is_expanded(&self.elements, &self.expanded, index)
    }

    fn rebuild(&mut self) {
        let elements = &self.elements;
        let expanded = &self.expanded;
        flatten_visible(
            elements.len(),
            |i| elements[i].depth,
            |i| Self::is_expanded(elements, expanded, i),
            true,
            &mut self.visible,
        );
        if self.selected_part == RowPart::Close
            && !self
                .visible
                .iter()
                .any(|row| Some(row.index) == self.selected && row.part == RowPart::Close)
        {
            self.selected_part = RowPart::Open;
        }
    }

    pub fn toggle(&mut self, index: usize) {
        if let Some(open) = self.expanded(index) {
            self.expanded
                .insert(self.elements[index].id.as_str().into(), !open);
            self.rebuild();
            if self
                .selected
                .is_some_and(|i| !self.visible.iter().any(|row| row.index == i))
            {
                self.select(index);
            }
        }
    }

    pub fn select(&mut self, index: usize) {
        self.select_part(index, RowPart::Open);
    }

    pub fn select_part(&mut self, index: usize, part: RowPart) {
        let Some(element) = self.elements.get(index) else {
            return;
        };
        if !self.visible.iter().any(|row| row.index == index) {
            let mut depth = element.depth;
            for ancestor in self.elements[..index].iter().rev() {
                if ancestor.depth < depth {
                    self.expanded.insert(ancestor.id.as_str().into(), true);
                    depth = ancestor.depth;
                    if depth == 0 {
                        break;
                    }
                }
            }
            self.rebuild();
        }
        self.picking = false;
        self.hover = None;
        if self.selected != Some(index) {
            self.selected = Some(index);
            self.properties.reset();
        }
        let target_row = self
            .visible
            .iter()
            .position(|row| row.index == index && row.part == part)
            .or_else(|| {
                self.visible
                    .iter()
                    .position(|row| row.index == index && row.part == RowPart::Open)
            });
        self.selected_part = target_row
            .map(|r| self.visible[r].part)
            .unwrap_or(RowPart::Open);
        if let Some(row) = target_row {
            let y = row as f32 * ROW_HEIGHT;
            let height = self.list.bounds().map_or(0., |r| r.height());
            self.list
                .set_extent(self.visible.len() as f32 * ROW_HEIGHT, height);
            self.list.reveal(y..y + ROW_HEIGHT);
        }
    }

    pub fn pick(&mut self, point: Vec2, commit: bool) -> Result<(), String> {
        self.hover = None;
        let Some(frame) = &self.frame else {
            return Ok(());
        };
        let local = frame.transform.inverse().transform_point2(point);
        if local.is_finite()
            && let Some(hit) = frame.recording.pick(local.to_array(), 2.)?
            && let Some(index) = self.elements.iter().position(|e| e.id == hit.id)
        {
            if commit {
                self.select(index);
            } else {
                self.hover = Some(index);
            }
        }
        Ok(())
    }

    pub fn highlight(&self) -> Option<[Vec2; 4]> {
        let frame = self.frame.as_ref()?;
        let index = self.hover.or(self.selected.filter(|_| !self.picking))?;
        Some(
            self.elements
                .get(index)?
                .quad
                .map(|p| frame.transform.transform_point2(Vec2::from_array(p))),
        )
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

struct AudioLayout {
    rect: Rect,
    size: [u32; 2],
    window: Window,
    high: String,
    low: String,
    start: String,
    end: String,
}

#[derive(Default)]
struct Audio {
    key: Option<(Option<uuid::Uuid>, u64)>,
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
        self.running.is_some() && self.requested != self.plot.as_ref().map(|(w, _)| *w)
    }

    fn set_plot(&mut self, window: Window, samples: spectrogram::Samples) {
        static NEXT_INPUT: AtomicU64 = AtomicU64::new(0);
        let samples = samples.map(|s| {
            s.map(|samples| AudioInput {
                id: NEXT_INPUT.fetch_add(1, Ordering::Relaxed),
                samples,
            })
        });
        self.plot = Some((window, samples));
    }

    #[cfg(target_arch = "wasm32")]
    fn update(
        &mut self,
        item: Option<&AudioItem>,
        source_key: Option<uuid::Uuid>,
        window: Window,
        position: Time,
        revision: u64,
        samples: impl FnOnce(Option<&AudioItem>, Window) -> spectrogram::Samples,
    ) -> bool {
        let key = (source_key, revision);
        let moved = self.position != position;
        self.position = position;
        if self.key == Some(key)
            && self
                .plot
                .as_ref()
                .is_some_and(|(last, res)| *last == window && matches!(res, Ok(Some(_))))
        {
            return moved;
        }
        self.key = Some(key);
        self.set_plot(window, samples(item, window));
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn update(
        &mut self,
        project: &Project,
        item: Option<&AudioItem>,
        source_key: Option<uuid::Uuid>,
        window: Window,
        position: Time,
        revision: u64,
    ) -> bool {
        let key = (source_key, revision);
        let mut changed = false;
        if self.key != Some(key) {
            self.clear();
            self.key = Some(key);
            changed = true;
            let source = match item {
                Some(item) if matches!(item.source, AudioSource::FoldedSequence(_)) => {
                    let mut isolated = shrimply_audio_engine::mixer::audio_snapshot(project);
                    isolated.audio_tracks = vec![AudioTrack {
                        items: vec![item.clone()].into(),
                        ..Default::default()
                    }];
                    Some(spectrogram::Source::Master(Box::new(isolated)))
                }
                Some(item) => Some(spectrogram::Source::Clip(Box::new(item.clone()))),
                None => {
                    let has_audio = project
                        .audio_tracks
                        .iter()
                        .any(|track| track.enabled && track.items.iter().any(|item| item.enabled));
                    has_audio.then(|| {
                        spectrogram::Source::Master(Box::new(
                            shrimply_audio_engine::mixer::audio_snapshot(project),
                        ))
                    })
                }
            };
            if let Some(source) = source {
                let (request, windows) = mpsc::sync_channel(1);
                let (send, result) = mpsc::channel();
                let cancel = Arc::new(AtomicBool::new(false));
                let stop = cancel.clone();
                match std::thread::Builder::new()
                    .name("clip-spectrogram".into())
                    .spawn(move || {
                        spectrogram::render_windows(source, windows, send, move || {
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
            } else {
                self.plot = Some((window, Ok(None)));
            }
        }
        changed |= self.position != position && self.plot.is_some();
        self.position = position;
        if let Some(work) = &self.running {
            if self.requested != Some(window) && work.request.try_send(window).is_ok() {
                self.requested = Some(window);
            }
            if let Some((window, samples)) = work.result.try_iter().last() {
                if matches!(&samples, Err(error) if error == spectrogram::LOADING_ERROR) {
                    self.requested = None;
                } else {
                    self.set_plot(window, samples);
                    changed = true;
                }
            }
        }
        changed
    }

    fn layout(&self, bounds: Rect, mode: Mode, scale: f32) -> Option<AudioLayout> {
        let (window, _) = self.plot.as_ref()?;
        let font = FontId::proportional(12.0);
        let high_freq = format!("{} kHz", spectrogram::SAMPLE_RATE / 2000);
        let low_freq = format!("{LOW_HZ} Hz");
        let (high, low, start, end) = match mode {
            Mode::Spectrum => (
                "0 dB".to_owned(),
                format!("{FLOOR_DB} dB"),
                low_freq,
                high_freq,
            ),
            Mode::StereoWaveform => (
                text("Left").into_owned(),
                text("Right").into_owned(),
                playback_time(window.start),
                playback_time(window.end),
            ),
            _ => (
                high_freq,
                low_freq,
                playback_time(window.start),
                playback_time(window.end),
            ),
        };
        let width = bounds.width() - font.width(&high).max(font.width(&low)) - 22.0;
        let height = bounds.height() - ROW_HEIGHT - 8.0;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let min = (vec2(8.0, 8.0) * scale).round();
        let max = (vec2(8.0 + width, 8.0 + height) * scale).round();
        let size = [
            (max.x - min.x).max(0.0) as u32,
            (max.y - min.y).max(0.0) as u32,
        ];
        if size.contains(&0) {
            return None;
        }
        Some(AudioLayout {
            rect: Rect::from_min_max(min / scale, max / scale),
            size,
            window: *window,
            high,
            low,
            start,
            end,
        })
    }

    fn draw(
        &self,
        painter: &Painter<'_>,
        bounds: Rect,
        viewport: Viewport,
        mode: Mode,
        layout: Option<AudioLayout>,
        image: Option<&TextureView>,
    ) {
        let color = viewport.foreground;
        let accent = viewport.accent;
        let font = FontId::proportional(12.0);
        let (Some(layout), Some(image)) = (layout, image) else {
            let message = match self.plot.as_ref() {
                Some((_, Ok(Some(_)))) => return,
                Some((_, Ok(None))) => text("No preview available"),
                Some((_, Err(error))) => std::borrow::Cow::Borrowed(error.as_str()),
                None => text("Preparing audio…"),
            };
            painter.text_ellipsized(bounds, message, font, color);
            return;
        };
        let rect = layout.rect;
        painter.canvas().image_view_premultiplied(
            ika_rect(rect),
            image,
            1.0,
            ImageSampling::Linear,
        );
        if mode != Mode::Spectrum
            && (layout.window.start..=layout.window.end).contains(&self.position)
        {
            let fraction = time_ratio_f64(
                self.position.saturating_sub(layout.window.start),
                layout.window.end.saturating_sub(layout.window.start),
            );
            let x = rect.left() + rect.width() * fraction as f32;
            shrimply_preview_provider_nori::draw_control_line(
                painter.canvas(),
                vec2(x, rect.top()),
                vec2(x, rect.bottom()),
                accent,
            );
        }
        let y = if mode == Mode::StereoWaveform {
            [
                rect.top() + rect.height() * 0.25,
                rect.top() + rect.height() * 0.75,
            ]
        } else {
            [rect.top(), rect.bottom() - 12.0]
        };
        painter.text_at(vec2(rect.right() + 6.0, y[0]), layout.high, font, color);
        painter.text_at(vec2(rect.right() + 6.0, y[1]), layout.low, font, color);
        painter.text_at(
            vec2(rect.left(), rect.bottom() + 4.0),
            layout.start,
            font,
            color,
        );
        painter.text_at(
            vec2(
                (rect.right() - font.width(&layout.end)).max(rect.left()),
                rect.bottom() + 4.0,
            ),
            layout.end,
            font,
            color,
        );
    }
}
