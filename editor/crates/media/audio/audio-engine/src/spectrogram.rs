use shrimply_project_document::project::{AudioItem, Time};

use crate::streaming::OfflineAudioRenderer;

pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start: Time,
    pub end: Time,
}

impl Window {
    /// Clip-relative window. Overlapping windows keep the plot steady during playback.
    pub fn near(item: &AudioItem, sequence_position: Time) -> Self {
        const SPAN: i64 = 6;
        const STEP: u64 = 3;
        let duration = item.end.saturating_sub(item.start).max(Time::ZERO);
        let span = duration.min(Time::from_seconds(SPAN));
        let position = sequence_position.saturating_sub(item.start).min(duration);
        let chunk = position.as_sample_frame(1) / STEP * STEP;
        let start =
            Time::from_seconds(chunk.saturating_sub(1) as i64).min(duration.saturating_sub(span));
        Self {
            start,
            end: start.saturating_add(span),
        }
    }

    pub fn render(
        self,
        item: &AudioItem,
        cancelled: impl Fn() -> bool + Clone + Send + 'static,
    ) -> Result<Option<Vec<[f32; 2]>>, String> {
        if cancelled() || self.start >= self.end || !crate::waveform::supports(item) {
            return Ok(None);
        }
        let source = if item.uses_file_asset() {
            Some(item.file.snapshot()?)
        } else {
            None
        };
        let mut renderer =
            OfflineAudioRenderer::new_with_interrupt(item, SAMPLE_RATE, cancelled.clone())?;
        let samples = renderer.render(item, self.start, self.end.saturating_sub(self.start))?;
        if let Some(source) = source {
            source.ensure_current()?;
        }
        Ok((!samples.is_empty() && !cancelled()).then(|| samples.as_chunks().0.to_vec()))
    }
}
