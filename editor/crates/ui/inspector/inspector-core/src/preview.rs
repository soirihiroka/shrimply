use crate::{InspectorTarget, info::metadata::Thumbnail};
use shrimply_project_document::project::{ItemKind, ItemRef, Project, Time};
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use {
    crate::InspectorController,
    shrimply_audio_engine::waveform,
    shrimply_editor_state::{player_state, preferences},
    shrimply_preview_render_core::CaptureTarget,
    shrimply_project_document::project::{AudioItem, history_revision},
    std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

pub const CATEGORY: &str = "preview";
#[cfg(not(target_arch = "wasm32"))]
const THUMBNAIL_MAX_EDGE: u32 = 480;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Preview {
    #[default]
    Loading,
    Image(Arc<Thumbnail>),
    Waveform {
        bars: Arc<[u8]>,
        range: [Time; 2],
    },
    Text(String),
    Empty,
    Failed(String),
}

#[cfg(not(target_arch = "wasm32"))]
struct Job {
    receiver: mpsc::Receiver<Result<Preview, String>>,
    cancelled: Arc<AtomicBool>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum PreviewOutput {
    #[default]
    Inline,
    File,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct State {
    output: PreviewOutput,
    target: Option<InspectorTarget>,
    revision: Option<u64>,
    job: Option<Job>,
    preview: Preview,
}

#[cfg(not(target_arch = "wasm32"))]
impl State {
    pub(crate) fn poll(&mut self, target: &InspectorTarget) -> bool {
        if *target == InspectorTarget::Project {
            return false;
        }
        if self.target.as_ref().is_some_and(|active| active != target) {
            *self = Self::default();
            return false;
        }
        let Some(job) = &self.job else { return false };
        self.preview = match job.receiver.try_recv() {
            Ok(Ok(preview)) => preview,
            Ok(Err(error)) => Preview::Failed(error),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Preview::Failed("Preview rendering stopped".into())
            }
        };
        self.job = None;
        true
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl InspectorController {
    pub fn set_preview_output(&self, target: &InspectorTarget, output: Option<PreviewOutput>) {
        let mut state = self.preview.borrow_mut();
        if let Some(output) = output
            && self.target() == *target
        {
            if state.target.as_ref() != Some(target) || state.output != output {
                *state = State {
                    output,
                    target: Some(target.clone()),
                    ..Default::default()
                };
            }
        } else if state.target.as_ref() == Some(target) {
            *state = State::default();
        }
    }

    pub fn inspector_preview(&self, target: &InspectorTarget) -> Preview {
        let mut state = self.preview.borrow_mut();
        if state.target.as_ref() != Some(target) {
            return Preview::Loading;
        }
        let revision = history_revision();
        if state.revision != Some(revision) {
            state.revision = Some(revision);
            state.job = None;
            let position = player_state::snapshot(&self.player_state).position;
            let project = self.project.borrow();
            match Source::select(&project, target, position) {
                Source::Ready(preview) => state.preview = preview,
                source => {
                    let maximum_decoders = preferences::snapshot(self.preferences())
                        .temporal_decoder_pool_size
                        as usize;
                    let (sender, receiver) = mpsc::channel();
                    let cancelled = Arc::new(AtomicBool::new(false));
                    let worker_cancelled = cancelled.clone();
                    let output = state.output;
                    match std::thread::Builder::new()
                        .name("inspector-preview".into())
                        .spawn(move || {
                            let _ = sender.send(source.render(
                                maximum_decoders,
                                worker_cancelled,
                                output,
                            ));
                        }) {
                        Ok(_) => {
                            state.preview = Preview::Loading;
                            state.job = Some(Job {
                                receiver,
                                cancelled,
                            });
                        }
                        Err(error) => state.preview = Preview::Failed(error.to_string()),
                    }
                }
            }
        }
        state.preview.clone()
    }
}

pub fn media_kind(target: &InspectorTarget) -> Option<ItemKind> {
    match target {
        InspectorTarget::Item(item) => Some(item.kind()),
        InspectorTarget::Track(track) => Some(track.kind()),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn capture_target(target: &InspectorTarget) -> Option<CaptureTarget> {
    if media_kind(target) != Some(ItemKind::Video) {
        return None;
    }
    match target {
        InspectorTarget::Item(item) => Some(CaptureTarget::Item(item.clone())),
        InspectorTarget::Track(track) => Some(CaptureTarget::Track(track.clone())),
        _ => None,
    }
}

pub fn waveform_columns(
    len: usize,
    width: f64,
) -> impl Iterator<Item = (f64, std::ops::Range<usize>)> {
    let columns = ((width / 4.) as usize).max(1).min(len);
    (0..columns).map(move |column| {
        let x = (column as f64 + 0.5) * width / columns as f64;
        (x, column * len / columns..(column + 1) * len / columns)
    })
}

pub fn waveform_bars(bars: &[u8], width: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
    waveform_columns(bars.len(), width).filter_map(move |(x, span)| {
        let peak = bars[span].iter().copied().max()?;
        Some((x, f64::from(peak) / f64::from(u8::MAX)))
    })
}

pub fn playback_range(
    project: &Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<[Time; 2]> {
    let (start, end) = match target {
        InspectorTarget::Track(track) if track.kind() == ItemKind::Video => project
            .projected_track_items(track)?
            .map(|(_, times)| times)
            .reduce(|(start, end), (next_start, next_end)| {
                (start.min(next_start), end.max(next_end))
            })?,
        InspectorTarget::Track(_) => preview_item(project, target, position)?.1,
        InspectorTarget::Item(address) => project.projected_item_times(address)?,
        _ => return None,
    };
    Some([start, end])
}

pub fn preview_item<'a>(
    project: &'a Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<(ItemRef<'a>, (Time, Time))> {
    match target {
        // A text selection can still be read even if it has zero duration.
        InspectorTarget::Item(address)
            if matches!(address.kind(), ItemKind::Comment | ItemKind::Caption) =>
        {
            let item = project.item(address)?;
            let times = item.times();
            Some((item, times))
        }
        InspectorTarget::Item(address) => project.projected_item(address),
        InspectorTarget::Track(track) => project
            .projected_track_items(track)?
            .min_by_key(|(_, (start, end))| (!(position >= *start && position < *end), *start)),
        _ => None,
    }
}

pub fn text(item: ItemRef<'_>) -> Option<&str> {
    let text = match item {
        ItemRef::Caption(item) => &item.text,
        ItemRef::Comment(item) => &item.text,
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

#[cfg(not(target_arch = "wasm32"))]
enum Source {
    Ready(Preview),
    Visual(Box<Project>, Time, CaptureTarget),
    Audio(Box<AudioItem>, u32, [Time; 2]),
}

#[cfg(not(target_arch = "wasm32"))]
impl Source {
    fn select(project: &Project, target: &InspectorTarget, position: Time) -> Self {
        let Some((item, (start, end))) = preview_item(project, target, position) else {
            return Self::Ready(Preview::Empty);
        };
        match item {
            ItemRef::Video(_) => {
                let position = if position >= start && position < end {
                    position
                } else {
                    start
                };
                let capture = capture_target(target).expect("video preview target");
                Self::Visual(Box::new(project.clone()), position, capture)
            }
            ItemRef::Audio(item) if waveform::supports(item) => Self::Audio(
                Box::new(item.clone()),
                waveform::chunks_per_second(project.fps),
                [start, end],
            ),
            item => Self::Ready(text(item).map_or(Preview::Empty, |s| Preview::Text(s.to_owned()))),
        }
    }

    fn render(
        self,
        maximum_decoders: usize,
        cancelled: Arc<AtomicBool>,
        output: PreviewOutput,
    ) -> Result<Preview, String> {
        match self {
            Self::Ready(_) => unreachable!("ready inspector preview"),
            Self::Visual(project, position, target) => {
                #[cfg(target_os = "macos")]
                let frame = shrimply_preview_render_metal::render_target_rgba(
                    &project,
                    position,
                    Some(target),
                    maximum_decoders,
                    &cancelled,
                )?;
                #[cfg(not(target_os = "macos"))]
                let frame = {
                    let mut compositor = shrimply_preview_render_vulkan::Compositor::new()?;
                    compositor.set_decoder_limit(maximum_decoders);
                    compositor.render_rgba(&project, position, Some(target), &cancelled)?
                };
                let size = [frame.width as u32, frame.height as u32];
                let raster = ika::image::Raster::from_rgba8(size, frame.pixels)?;
                let size = panko_geometry::fit_pixel_dimensions(size, THUMBNAIL_MAX_EDGE);
                let pixels = raster.resize_linear(size)?.rgba8()?;
                Thumbnail::new(size[0], size[1], &pixels).map(Preview::Image)
            }
            Self::Audio(item, density, range) => {
                let peaks =
                    waveform::load(&item, density, move || cancelled.load(Ordering::Acquire))?;
                const SIZE: [usize; 2] = [320, 96];
                let bars = math::waveform_bars(peaks, SIZE[0]);
                match output {
                    PreviewOutput::Inline => Ok(Preview::Waveform {
                        bars: bars.into(),
                        range,
                    }),
                    PreviewOutput::File => Thumbnail::new(
                        SIZE[0] as u32,
                        SIZE[1] as u32,
                        &math::waveform_rgba(&bars, SIZE),
                    )
                    .map(Preview::Image),
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod math {
    pub(super) fn waveform_bars(peaks: Vec<u8>, width: usize) -> Vec<u8> {
        let waveform = super::waveform::Waveform::new(peaks);
        let step = waveform.peaks.len() as f64 / width as f64;
        (0..width)
            .map(|column| waveform.range(column as f64 * step, (column + 1) as f64 * step) as u8)
            .collect()
    }

    pub(super) fn waveform_rgba(bars: &[u8], [width, height]: [usize; 2]) -> Vec<u8> {
        const ACCENT_BLUE: [u8; 4] = [53, 132, 228, 255];
        let mut pixels = vec![0; width * height * 4];
        for (column, peak) in bars.iter().enumerate() {
            let radius = (usize::from(*peak) * (height / 2 - 1) + 127) / usize::from(u8::MAX);
            for row in height / 2 - radius..=height / 2 + radius {
                let index = (row * width + column) * 4;
                pixels[index..index + 4].copy_from_slice(&ACCENT_BLUE);
            }
        }
        pixels
    }
}
