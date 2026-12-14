use hashbrown::HashMap;
use panko_core::Time;
use shrimply_audio_engine::streaming::mix_project_range;
use shrimply_project_document::project::Project;

pub const SAMPLE_RATE: u32 = 16_000;

pub struct PreparedTranscriptionChunk {
    pub start: Time,
    pub end: Time,
    pub samples: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct TranscribedSegment {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

pub fn prepare_transcription_chunks(
    project: &Project,
    ranges: &[(Time, Time)],
) -> Result<Vec<PreparedTranscriptionChunk>, String> {
    if ranges.is_empty() || ranges.iter().any(|(start, end)| end <= start) {
        return Err("Selected audio has no duration".to_string());
    }

    let mut sessions = HashMap::new();
    let mut chunks = Vec::new();
    for &(start, end) in ranges {
        let start_frame = start.as_sample_frame(SAMPLE_RATE);
        let frame_count = end.as_sample_frame(SAMPLE_RATE).saturating_sub(start_frame) as usize;
        let mut samples = mix_project_range(
            project,
            &mut sessions,
            start_frame,
            frame_count,
            SAMPLE_RATE,
        );
        let mono_len = samples.len() / 2;
        let mut has_signal = false;
        for i in 0..mono_len {
            let s = (samples[i * 2] + samples[i * 2 + 1]) * 0.5;
            let clean = if s.is_finite() { s } else { 0.0 };
            has_signal |= clean.abs() > f32::EPSILON;
            samples[i] = clean;
        }
        if has_signal {
            samples.truncate(mono_len);
            samples.shrink_to_fit();
            chunks.push(PreparedTranscriptionChunk {
                start,
                end,
                samples,
            });
        }
    }
    if chunks.is_empty() {
        return Err("Selected audio decoded to silence".to_string());
    }
    Ok(chunks)
}

pub fn sanitize_transcribed_segments(
    segments: &mut Vec<TranscribedSegment>,
    frame_step: Time,
) -> usize {
    for segment in segments.iter_mut() {
        segment.start = segment.start.snapped(frame_step);
        segment.end = segment.end.snapped(frame_step);
    }
    segments.retain(|segment| !segment.text.trim().is_empty() && segment.end > segment.start);
    segments.sort_by_key(|segment| (segment.start, segment.end));

    let mut overlap_count = 0;
    let mut resolved: Vec<TranscribedSegment> = Vec::with_capacity(segments.len());
    let mut pending = std::mem::take(segments);
    pending.reverse();
    while let Some(mut segment) = pending.pop() {
        while resolved
            .last()
            .is_some_and(|prev| prev.start > segment.start)
        {
            pending.push(resolved.pop().unwrap());
        }
        if let Some(prev) = resolved.last_mut()
            && prev.end > segment.start
        {
            let boundary = panko_media::time_midpoint(segment.start, prev.end.min(segment.end))
                .snapped(frame_step);
            prev.end = boundary;
            segment.start = boundary;
            overlap_count += 1;
            if prev.end <= prev.start {
                resolved.pop();
            }
        }
        if segment.end > segment.start {
            resolved.push(segment);
        }
    }
    *segments = resolved;
    overlap_count
}
