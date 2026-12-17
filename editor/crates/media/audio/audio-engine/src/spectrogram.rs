use std::sync::Arc;

use shrimply_project_document::project::{AudioItem, Time};

pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start: Time,
    pub end: Time,
}

impl Window {
    /// Convert the projected frame interval to the clip's local audio time.
    pub fn in_clip(item: &AudioItem, [start, end]: [Time; 2]) -> Self {
        let duration = item.end.saturating_sub(item.start);
        Self {
            start: start.min(end).saturating_sub(item.start).min(duration),
            end: start.max(end).saturating_sub(item.start).min(duration),
        }
    }
}

pub type Samples = Result<Option<Arc<[[f32; 2]]>>, String>;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::{Arc, mpsc};

    use shrimply_asset::AssetSnapshot;
    use shrimply_project_document::project::AudioItem;

    use super::{SAMPLE_RATE, Samples, Window};
    use crate::streaming::OfflineAudioRenderer;

    fn render_window(
        item: &AudioItem,
        renderer: &mut OfflineAudioRenderer,
        source: Option<&AssetSnapshot>,
        window: Window,
        previous: &mut Option<(u64, Arc<[[f32; 2]]>)>,
    ) -> Samples {
        let [start, end] = [window.start, window.end]
            .map(|t| item.start.saturating_add(t).as_sample_frame(SAMPLE_RATE));
        let count = usize::try_from(end.saturating_sub(start)).map_err(|e| e.to_string())?;
        let mut samples = Vec::with_capacity(count);
        if let Some((old_start, old_samples)) = previous.as_ref()
            && let Some(offset) = start
                .checked_sub(*old_start)
                .and_then(|o| usize::try_from(o).ok())
            && let Some(overlap) = old_samples.get(offset..)
        {
            samples.extend_from_slice(&overlap[..overlap.len().min(count)]);
        }
        let next = start + samples.len() as u64;
        if next < end {
            let tail = renderer.render_frames(item, next, count - samples.len())?;
            samples.extend_from_slice(tail.as_chunks().0);
        }
        if let Some(source) = source {
            source.ensure_current()?;
        }
        let samples: Arc<[[f32; 2]]> = samples.into();
        *previous = Some((start, samples.clone()));
        Ok((!samples.is_empty()).then_some(samples))
    }

    /// Serve the moving window from one decoder and one modifier session per selected clip.
    pub fn render_windows(
        item: &AudioItem,
        windows: mpsc::Receiver<Window>,
        output: mpsc::Sender<(Window, Samples)>,
        cancelled: impl Fn() -> bool + Clone + Send + 'static,
    ) {
        let mut sampler =
            (|| -> Result<Option<(OfflineAudioRenderer, Option<AssetSnapshot>)>, String> {
                if !crate::waveform::supports_source(item) {
                    return Ok(None);
                }
                let source = item
                    .uses_file_asset()
                    .then(|| item.file.snapshot())
                    .transpose()?;
                let renderer =
                    OfflineAudioRenderer::new_with_interrupt(item, SAMPLE_RATE, cancelled.clone())?;
                Ok(Some((renderer, source)))
            })();
        let mut previous: Option<(u64, Arc<[[f32; 2]]>)> = None;
        while let Ok(first) = windows.recv() {
            let window = windows.try_iter().last().unwrap_or(first);
            if cancelled() {
                break;
            }
            let result = match &mut sampler {
                Ok(Some((renderer, source))) if window.start < window.end => {
                    render_window(item, renderer, source.as_ref(), window, &mut previous)
                }
                Ok(_) => Ok(None),
                Err(error) => Err(error.clone()),
            };
            if output.send((window, result)).is_err() {
                break;
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::render_windows;
