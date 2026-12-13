use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use shrimply_audio_engine::waveform;
use shrimply_editor_state::{player_state, preferences};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_preview_render_core::CaptureTarget;
use shrimply_project_document::project::{
    AudioItem, ItemAddress, ItemRef, Project, Time, history_revision,
};

use crate::{InspectorController, InspectorTarget, info::metadata::Thumbnail};

pub const CATEGORY: &str = "preview";
const THUMBNAIL_MAX_EDGE: u32 = 480;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Preview {
    #[default]
    Loading,
    Image(Arc<Thumbnail>),
    Waveform {
        image: Arc<Thumbnail>,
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
#[derive(Default)]
pub(crate) struct State {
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
    pub fn set_preview_visible(&self, target: &InspectorTarget, visible: bool) {
        let mut state = self.preview.borrow_mut();
        if visible && self.target() == *target {
            if state.target.as_ref() != Some(target) {
                *state = State {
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
                    match std::thread::Builder::new()
                        .name("inspector-preview".into())
                        .spawn(move || {
                            let _ = sender.send(source.render(maximum_decoders, worker_cancelled));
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

pub fn media_kind(
    target: &InspectorTarget,
) -> Option<shrimply_project_document::project::ItemKind> {
    match target {
        InspectorTarget::Item(item) => Some(item.kind()),
        InspectorTarget::Track(track) => Some(track.kind()),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn capture_target(target: &InspectorTarget) -> Option<CaptureTarget> {
    use shrimply_project_document::project::ItemKind;
    if media_kind(target) != Some(ItemKind::Video) {
        return None;
    }
    match target {
        InspectorTarget::Item(item) => Some(CaptureTarget::Item(item.clone())),
        InspectorTarget::Track(track) => Some(CaptureTarget::Track(track.clone())),
        _ => None,
    }
}

pub fn waveform_bars(bars: &[u8], width: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
    let columns = ((width / 4.0) as usize).clamp(1, bars.len().max(1));
    (0..columns).filter_map(move |column| {
        let start = column * bars.len() / columns;
        let end = (column + 1) * bars.len() / columns;
        let peak = bars[start..end].iter().copied().max()?;
        let x = (column as f64 + 0.5) * width / columns as f64;
        Some((x, f64::from(peak) / f64::from(u8::MAX)))
    })
}

pub fn playback_range(
    project: &Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<[Time; 2]> {
    if let InspectorTarget::Track(track) = target
        && media_kind(target) == Some(shrimply_project_document::project::ItemKind::Video)
    {
        return project
            .track(track)?
            .items()
            .filter_map(|item| project.projected_item_times(&track.item(item.id())))
            .filter(|(start, end)| start < end)
            .map(|(start, end)| [start, end])
            .reduce(|[start, end], [next_start, next_end]| {
                [start.min(next_start), end.max(next_end)]
            });
    }
    let address = preview_address(project, target, position)?;
    let (start, end) = project.projected_item_times(&address)?;
    (start < end).then_some([start, end])
}

pub fn preview_address(
    project: &Project,
    target: &InspectorTarget,
    position: Time,
) -> Option<ItemAddress> {
    match target {
        InspectorTarget::Item(address) => Some(address.clone()),
        InspectorTarget::Track(track) => project
            .track(track)?
            .items()
            .map(|item| track.item(item.id()))
            .filter_map(|address| Some((project.projected_item_times(&address)?, address)))
            .min_by_key(|((start, end), _)| (!(position >= *start && position < *end), *start))
            .map(|(_, address)| address),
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
        let Some(address) = preview_address(project, target, position) else {
            return Self::Ready(Preview::Empty);
        };
        match project.item(&address) {
            Some(ItemRef::Video(_)) => {
                let Some((start, end)) = project.projected_item_times(&address) else {
                    return Self::Ready(Preview::Empty);
                };
                let position = if position >= start && position < end {
                    position
                } else {
                    start
                };
                let capture = match target {
                    InspectorTarget::Track(track) => CaptureTarget::Track(track.clone()),
                    _ => CaptureTarget::Item(address),
                };
                Self::Visual(Box::new(project.clone()), position, capture)
            }
            Some(ItemRef::Audio(item)) if waveform::supports(item) => {
                let Some((start, end)) = project.projected_item_times(&address) else {
                    return Self::Ready(Preview::Empty);
                };
                Self::Audio(
                    Box::new(item.clone()),
                    waveform::chunks_per_second(project.fps),
                    [start, end],
                )
            }
            Some(item) => {
                Self::Ready(text(item).map_or(Preview::Empty, |s| Preview::Text(s.to_owned())))
            }
            _ => Self::Ready(Preview::Empty),
        }
    }

    fn render(
        self,
        maximum_decoders: usize,
        cancelled: Arc<AtomicBool>,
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
                let pixels = math::waveform_rgba(&bars, SIZE);
                Ok(Preview::Waveform {
                    image: Thumbnail::new(SIZE[0] as u32, SIZE[1] as u32, &pixels)?,
                    bars: bars.into(),
                    range,
                })
            }
        }
    }
}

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
