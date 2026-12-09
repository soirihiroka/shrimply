use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use shrimply_audio_engine::waveform;
use shrimply_editor_state::{player_state, preferences};
use shrimply_preview_render_core::CaptureTarget;
use shrimply_project_document::project::{AudioItem, ItemRef, Project, Time, history_revision};

use crate::{InspectorController, InspectorTarget, info::metadata::Thumbnail};

pub const CATEGORY: &str = "preview";
const THUMBNAIL_MAX_EDGE: u32 = 480;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Preview {
    #[default]
    Loading,
    Image(Arc<Thumbnail>),
    Text(String),
    Empty,
    Failed(String),
}

struct Job {
    receiver: mpsc::Receiver<Result<Arc<Thumbnail>, String>>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub(crate) struct State {
    target: Option<InspectorTarget>,
    revision: Option<u64>,
    job: Option<Job>,
    preview: Preview,
}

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
            Ok(Ok(image)) => Preview::Image(image),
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

enum Source {
    Ready(Preview),
    Visual(Box<Project>, Time, CaptureTarget),
    Audio(Box<AudioItem>, u32),
}

impl Source {
    fn select(project: &Project, target: &InspectorTarget, position: Time) -> Self {
        let range = |address| project.projected_item_times(address);
        let address = match target {
            InspectorTarget::Item(address) => address.clone(),
            InspectorTarget::Track(track) => {
                let Some(items) = project.track(track) else {
                    return Self::Ready(Preview::Empty);
                };
                let Some((address, _)) = items
                    .items()
                    .map(|item| track.item(item.id()))
                    .filter_map(|address| {
                        let times = range(&address)?;
                        Some((address, times))
                    })
                    .min_by_key(|(_, (start, end))| {
                        (!(position >= *start && position < *end), *start)
                    })
                else {
                    return Self::Ready(Preview::Empty);
                };
                address
            }
            _ => return Self::Ready(Preview::Empty),
        };
        match project.item(&address) {
            Some(ItemRef::Video(_)) => {
                let Some((start, end)) = range(&address) else {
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
            Some(ItemRef::Audio(item)) if waveform::supports(item) => Self::Audio(
                Box::new(item.clone()),
                waveform::chunks_per_second(project.fps),
            ),
            Some(ItemRef::Caption(item)) if !item.text.is_empty() => {
                Self::Ready(Preview::Text(item.text.clone()))
            }
            Some(ItemRef::Comment(item)) if !item.text.is_empty() => {
                Self::Ready(Preview::Text(item.text.clone()))
            }
            _ => Self::Ready(Preview::Empty),
        }
    }

    fn render(
        self,
        maximum_decoders: usize,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Arc<Thumbnail>, String> {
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
                Thumbnail::new(size[0], size[1], &pixels)
            }
            Self::Audio(item, density) => {
                let peaks =
                    waveform::load(&item, density, move || cancelled.load(Ordering::Acquire))?;
                const SIZE: [usize; 2] = [320, 96];
                let pixels = math::waveform_rgba(peaks, SIZE);
                Thumbnail::new(SIZE[0] as u32, SIZE[1] as u32, &pixels)
            }
        }
    }
}

mod math {
    pub(super) fn waveform_rgba(peaks: Vec<u8>, [width, height]: [usize; 2]) -> Vec<u8> {
        const ACCENT_BLUE: [u8; 4] = [53, 132, 228, 255];
        let mut pixels = vec![0; width * height * 4];
        let waveform = super::waveform::Waveform::new(peaks);
        let step = waveform.peaks.len() as f64 / width as f64;
        for column in 0..width {
            let peak = waveform.range(column as f64 * step, (column + 1) as f64 * step);
            let radius = (peak * (height / 2 - 1) as f64 / f64::from(u8::MAX)).round() as usize;
            for row in height / 2 - radius..=height / 2 + radius {
                let index = (row * width + column) * 4;
                pixels[index..index + 4].copy_from_slice(&ACCENT_BLUE);
            }
        }
        pixels
    }
}
