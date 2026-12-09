use std::sync::mpsc;

use shrimply_project_document::project::{AudioItem, Time};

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

pub type Samples = Result<Option<Vec<[f32; 2]>>, String>;

/// Serve the moving window from one decoder and one modifier session per selected clip.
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
    while let Ok(first) = windows.recv() {
        let window = windows.try_iter().last().unwrap_or(first);
        if cancelled() {
            break;
        }
        let result = match &mut sampler {
            Ok(Some((renderer, source))) if window.start < window.end => (|| {
                let samples =
                    renderer.render(item, window.start, window.end.saturating_sub(window.start))?;
                if let Some(source) = source {
                    source.ensure_current()?;
                }
                Ok((!samples.is_empty()).then(|| samples.as_chunks().0.to_vec()))
            })(),
            Ok(_) => Ok(None),
            Err(error) => Err(error.clone()),
        };
        if output.send((window, result)).is_err() {
            break;
        }
    }
}
