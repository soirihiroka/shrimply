use crate::{InspectorTarget, info::metadata::Thumbnail};
use shrimply_audio_engine::waveform;
use shrimply_project_document::project::{AudioItem, ItemKind, ItemRef, Project, Time};
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use {
    crate::InspectorController,
    shrimply_editor_state::{player_state, preferences},
    shrimply_preview_render_core::CaptureTarget,
    shrimply_project_document::project::history_revision,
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

/// The timeline range is clipped by each parent sequence. The two source
/// offsets preserve playback direction, including reversed sequence hosts.
#[derive(Clone, Copy, PartialEq)]
pub struct WaveformClip {
    pub id: uuid::Uuid,
    pub range: [Time; 2],
    offsets: [Time; 2],
    density: u32,
}

impl WaveformClip {
    pub fn resolve(
        project: &Project,
        target: &InspectorTarget,
        item: &AudioItem,
        range: [Time; 2],
    ) -> Option<Self> {
        if !waveform::supports(item) {
            return None;
        }
        let path = match target {
            InspectorTarget::Item(address) => address.sequence_path(),
            InspectorTarget::Track(track) => track.sequence_path(),
            _ => return None,
        };
        let [start, end] = range.map(|time| {
            project
                .timeline_time_to_sequence_path(ItemKind::Audio, path, time)
                .map(|time| time.saturating_sub(item.start))
        });
        Some(Self {
            id: item.id,
            range,
            offsets: [start?, end?],
            density: waveform::chunks_per_second(project.fps),
        })
    }

    pub fn columns(
        self,
        len: usize,
        width: f64,
    ) -> impl Iterator<Item = (f64, std::ops::Range<usize>)> {
        let (span, reverse) = math::waveform_span(self, len);
        math::columns(span, width, reverse)
    }
}

pub fn waveform_bars(bars: &[u8], width: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
    math::columns(0..bars.len(), width, false).map(move |(x, span)| {
        let peak = bars[span].iter().copied().max().unwrap_or_default();
        (x, f64::from(peak) / f64::from(u8::MAX))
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
    Audio(Box<AudioItem>, WaveformClip),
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
            ItemRef::Audio(item) => WaveformClip::resolve(project, target, item, [start, end])
                .map_or(Self::Ready(Preview::Empty), |clip| {
                    Self::Audio(Box::new(item.clone()), clip)
                }),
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
            Self::Audio(item, clip) => {
                let peaks = waveform::load(&item, clip.density, move || {
                    cancelled.load(Ordering::Acquire)
                })?;
                const SIZE: [usize; 2] = [320, 96];
                let bars = math::waveform_bars(clip, &peaks, SIZE[0]);
                match output {
                    PreviewOutput::Inline => Ok(Preview::Waveform {
                        bars: bars.into(),
                        range: clip.range,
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

mod math {
    use super::WaveformClip;
    use std::ops::Range;

    pub(super) fn waveform_span(clip: WaveformClip, len: usize) -> (Range<usize>, bool) {
        let [a, b] = clip.offsets;
        let span = panko_core::frame_range(a.min(b), a.max(b), clip.density.into())
            .expect("positive waveform density");
        let bounded = |edge: u64| edge.min(len as u64) as usize;
        (bounded(span.start)..bounded(span.end), a > b)
    }

    fn bins(span: Range<usize>, count: usize, reverse: bool) -> impl Iterator<Item = Range<usize>> {
        let edge =
            move |i: usize| span.start + ((i as u64 * span.len() as u64) / count as u64) as usize;
        (0..count).map(move |i| {
            let column = if reverse { count - 1 - i } else { i };
            let start = edge(column);
            start..edge(column + 1).max(start + 1)
        })
    }

    pub(super) fn columns(
        span: Range<usize>,
        width: f64,
        reverse: bool,
    ) -> impl Iterator<Item = (f64, Range<usize>)> {
        let count = ((width / 4.) as usize).max(1).min(span.len());
        bins(span, count, reverse)
            .enumerate()
            .map(move |(i, span)| ((i as f64 + 0.5) * width / count as f64, span))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn waveform_bars(clip: WaveformClip, peaks: &[u8], width: usize) -> Vec<u8> {
        let (span, reverse) = waveform_span(clip, peaks.len());
        if span.is_empty() {
            return vec![0; width];
        }
        bins(span, width, reverse)
            .map(|span| peaks[span].iter().copied().max().unwrap_or_default())
            .collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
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
