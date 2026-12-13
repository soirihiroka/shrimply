use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;

use shrimply_project_document::project::{AudioItem, Time};

#[cfg(not(target_arch = "wasm32"))]
use crate::streaming::OfflineAudioRenderer;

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

/// Serve the moving window from one decoder and one modifier session per selected clip.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_windows(
    item: &AudioItem,
    windows: mpsc::Receiver<Window>,
    output: mpsc::Sender<(Window, Samples)>,
    cancelled: impl Fn() -> bool + Clone + Send + 'static,
) {
    let open = || {
        if !crate::waveform::supports(item) {
            return Ok(None);
        }
        let source = item
            .uses_file_asset()
            .then(|| item.file.snapshot())
            .transpose()?;
        let renderer =
            OfflineAudioRenderer::new_with_interrupt(item, SAMPLE_RATE, cancelled.clone())?;
        Ok::<_, String>(Some((renderer, source)))
    };
    let mut sampler = open();
    let mut previous: Option<(u64, Arc<[[f32; 2]]>)> = None;
    while let Ok(first) = windows.recv() {
        let window = windows.try_iter().last().unwrap_or(first);
        if cancelled() {
            break;
        }
        let result = match &mut sampler {
            Ok(Some((renderer, source))) if window.start < window.end => (|| {
                let [start, end] = [window.start, window.end]
                    .map(|time| item.start.saturating_add(time).as_sample_frame(SAMPLE_RATE));
                let mut samples = previous
                    .as_ref()
                    .and_then(|(old_start, old_samples)| {
                        let offset = usize::try_from(start.checked_sub(*old_start)?).ok()?;
                        let count = usize::try_from(end - start).ok()?;
                        let overlap = old_samples.get(offset..)?;
                        Some(overlap[..overlap.len().min(count)].to_vec())
                    })
                    .unwrap_or_default();
                let next = start + samples.len() as u64;
                if next < end {
                    let count = usize::try_from(end - next).map_err(|error| error.to_string())?;
                    let tail = renderer.render_frames(item, next, count)?;
                    samples.extend_from_slice(tail.as_chunks().0);
                }
                if let Some(source) = source {
                    source.ensure_current()?;
                }
                let samples: Arc<[[f32; 2]]> = samples.into();
                previous = Some((start, samples.clone()));
                Ok((!samples.is_empty()).then_some(samples))
            })(),
            Ok(_) => Ok(None),
            Err(error) => Err(error.clone()),
        };
        if output.send((window, result)).is_err() {
            break;
        }
    }
}
