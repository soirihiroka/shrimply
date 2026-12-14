use rayon::prelude::*;

use super::beat::BeatAnalysis;

pub(crate) fn detect_beats(samples: &[f32], sample_rate: u32) -> Option<BeatAnalysis> {
    use easyfft::prelude::DynRealFft;

    const FFT_SIZE: usize = 2_048;
    const HOP_SIZE: usize = 512;
    const MIN_BPM: usize = 40;
    const MAX_BPM: usize = 208;

    if sample_rate == 0 || samples.len() < FFT_SIZE * 2 {
        return None;
    }
    let window = std::array::from_fn::<f32, FFT_SIZE, _>(|i| {
        0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32).cos()
    });
    let max_bin = (8_000_u64 * FFT_SIZE as u64 / u64::from(sample_rate))
        .clamp(1, (FFT_SIZE / 2) as u64) as usize;
    let mut previous = vec![0.0_f32; max_bin + 1];
    let mut onset = Vec::with_capacity(samples.len() / HOP_SIZE);
    let mut frame = [0.0_f32; FFT_SIZE];
    for start in (0..=samples.len() - FFT_SIZE).step_by(HOP_SIZE) {
        for (dst, (&s, &w)) in frame
            .iter_mut()
            .zip(samples[start..start + FFT_SIZE].iter().zip(&window))
        {
            *dst = s * w;
        }
        let spectrum = frame.real_fft();
        let mut flux = 0.0_f32;
        for (i, bin) in spectrum.iter().take(max_bin + 1).enumerate() {
            let mag = bin.norm_sqr().ln_1p();
            flux += (mag - previous[i]).max(0.0);
            previous[i] = mag;
        }
        onset.push(flux / (max_bin + 1) as f32);
    }
    if onset.len() < 8 {
        return None;
    }

    let mut normalized: Vec<f32> = onset
        .par_iter()
        .enumerate()
        .map(|(i, &val)| {
            let slice = &onset[i.saturating_sub(8)..(i + 9).min(onset.len())];
            let mut buf = [0.0_f32; 17];
            buf[..slice.len()].copy_from_slice(slice);
            (val - median_in_place(&mut buf[..slice.len()])).max(0.0)
        })
        .collect();
    let peak = normalized.iter().copied().fold(0.0_f32, f32::max);
    if peak <= f32::EPSILON {
        return None;
    }
    for v in &mut normalized {
        *v /= peak;
    }

    let frames_per_min = u64::from(sample_rate) * 60;
    let min_lag = (frames_per_min / (MAX_BPM as u64 * HOP_SIZE as u64)).max(1) as usize;
    let max_lag = (frames_per_min / (MIN_BPM as u64 * HOP_SIZE as u64))
        .min(normalized.len().saturating_sub(1) as u64) as usize;
    if min_lag > max_lag {
        return None;
    }

    let mut corr_values: Vec<f32> = (min_lag..=max_lag)
        .into_par_iter()
        .map(|lag| {
            let bpm = frames_per_min as f32 / (lag * HOP_SIZE) as f32;
            autocorr(&normalized, lag) * (-0.5 * ((bpm / 120.0).log2() / 0.5).powi(2)).exp()
        })
        .collect();
    let best_idx = argmax(&corr_values)?;
    let period = min_lag + best_idx;
    let correlation_peak = corr_values[best_idx];
    if correlation_peak <= f32::EPSILON {
        return None;
    }
    let correlation_median = median_in_place(&mut corr_values);
    let log_ints: Vec<f32> = (0..=max_lag * 2)
        .map(|k| (k.max(1) as f32).log2())
        .collect();
    let period_curve = dynamic_period_curve(
        &normalized,
        sample_rate,
        HOP_SIZE,
        min_lag,
        max_lag,
        period,
        &log_ints[min_lag..=max_lag],
    );

    let mut cumulative = normalized.clone();
    let mut predecessor = vec![None; normalized.len()];
    for i in 0..normalized.len() {
        let expected = period_curve[i];
        let first = i.saturating_sub(expected.saturating_mul(2));
        let last = i.saturating_sub((expected / 2).max(1));
        if first >= last {
            continue;
        }
        let log_expected = log_ints[expected];
        if let Some((best, score)) = (first..=last)
            .map(|c| {
                let diff = log_ints[i - c] - log_expected;
                (c, cumulative[c] - 8.0 * diff * diff)
            })
            .max_by(|(_, l), (_, r)| l.total_cmp(r))
            && score > 0.0
        {
            cumulative[i] += score;
            predecessor[i] = Some(best);
        }
    }

    let mut cursor = argmax(&cumulative)?;
    let mut beat_indices = Vec::new();
    loop {
        beat_indices.push(cursor);
        let Some(prev) = predecessor[cursor] else {
            break;
        };
        cursor = prev;
    }
    beat_indices.reverse();
    let lead = beat_indices
        .iter()
        .position(|&i| normalized[i] >= 0.05)
        .unwrap_or(beat_indices.len());
    beat_indices.drain(..lead);
    while beat_indices.last().is_some_and(|&i| normalized[i] < 0.05) {
        beat_indices.pop();
    }
    if beat_indices.len() < 4 {
        return None;
    }

    let prominence = ((correlation_peak - correlation_median) / correlation_peak).clamp(0.0, 1.0);
    let onset_support =
        beat_indices.iter().map(|&i| normalized[i]).sum::<f32>() / beat_indices.len() as f32;
    let phase_scores = std::array::from_fn::<_, 4, _>(|phase| {
        let (sum, count) = beat_indices
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 == phase)
            .fold((0.0_f32, 0_u32), |(s, c), (_, &b)| {
                (s + normalized[b], c + 1)
            });
        sum / count.max(1) as f32
    });
    let mut phases = [0, 1, 2, 3];
    phases.sort_by(|&l, &r| phase_scores[r].total_cmp(&phase_scores[l]));
    let bar_phase =
        (phase_scores[phases[0]] >= phase_scores[phases[1]] * 1.1).then_some(phases[0] as u8);

    Some(BeatAnalysis {
        sample_rate,
        beat_frames: beat_indices
            .into_iter()
            .map(|i| (i * HOP_SIZE) as u64)
            .collect(),
        period_frames: (period * HOP_SIZE) as u64,
        bar_phase,
        confidence: (prominence + onset_support) * 0.5,
    })
}

fn dynamic_period_curve(
    onset: &[f32],
    sample_rate: u32,
    hop_size: usize,
    min_lag: usize,
    max_lag: usize,
    global_period: usize,
    log_lags: &[f32],
) -> Vec<usize> {
    let fps = (sample_rate as usize / hop_size).max(1);
    let half_window = fps.saturating_mul(8) / 2;
    let mut anchors: Vec<usize> = (0..onset.len()).step_by(fps).collect();
    if anchors.last().copied() != Some(onset.len() - 1) {
        anchors.push(onset.len() - 1);
    }
    let lag_count = log_lags.len();
    if anchors.len() < 2 || lag_count == 0 {
        return vec![global_period; onset.len()];
    }

    let log_global = log_lags[global_period - min_lag];
    let prior: Vec<f32> = log_lags
        .iter()
        .map(|&log_lag| 0.2 * (-0.5 * ((log_lag - log_global) / 0.75).powi(2)).exp())
        .collect();
    let mut scores = vec![0.0_f32; anchors.len() * lag_count];
    scores
        .par_chunks_mut(lag_count)
        .zip(&anchors)
        .for_each(|(row, &anchor)| {
            let window = &onset[anchor.saturating_sub(half_window)
                ..anchor.saturating_add(half_window).min(onset.len())];
            let mut peak = 0.0_f32;
            for (slot, lag) in row.iter_mut().zip(min_lag..=max_lag) {
                let v = autocorr(window, lag);
                *slot = v;
                peak = peak.max(v);
            }
            for (score, &bonus) in row.iter_mut().zip(&prior) {
                if peak > f32::EPSILON {
                    *score /= peak;
                }
                *score += bonus;
            }
        });

    let mut cumulative = scores[..lag_count].to_vec();
    let mut next = vec![0.0_f32; lag_count];
    let mut predecessors = vec![0_u16; anchors.len() * lag_count];
    for anchor in 1..anchors.len() {
        let score_row = &scores[anchor * lag_count..(anchor + 1) * lag_count];
        let pred_row = &mut predecessors[anchor * lag_count..(anchor + 1) * lag_count];
        for i in 0..lag_count {
            let log_lag = log_lags[i];
            let (mut best_p, mut best_score) = (0_usize, f32::NEG_INFINITY);
            for p in 0..lag_count {
                let diff = log_lag - log_lags[p];
                let score = cumulative[p] - 2.0 * diff * diff;
                if score > best_score {
                    best_score = score;
                    best_p = p;
                }
            }
            next[i] = score_row[i] + best_score;
            pred_row[i] = best_p as u16;
        }
        std::mem::swap(&mut cumulative, &mut next);
    }

    let mut lag_idx = argmax(&cumulative).unwrap_or_default();
    let mut anchor_periods = vec![global_period; anchors.len()];
    for anchor in (0..anchors.len()).rev() {
        anchor_periods[anchor] = min_lag + lag_idx;
        if anchor > 0 {
            lag_idx = usize::from(predecessors[anchor * lag_count + lag_idx]);
        }
    }

    let mut curve = vec![global_period; onset.len()];
    for a in 0..anchors.len() - 1 {
        let (start, end) = (anchors[a], anchors[a + 1]);
        let (left, right) = (anchor_periods[a] as f32, anchor_periods[a + 1] as f32);
        let span = (end - start).max(1) as f32;
        for (offset, period) in curve[start..=end].iter_mut().enumerate() {
            *period = (left + (right - left) * (offset as f32 / span))
                .round()
                .max(1.0) as usize;
        }
    }
    curve
}

fn autocorr(slice: &[f32], lag: usize) -> f32 {
    if lag >= slice.len() {
        return 0.0;
    }
    slice[lag..]
        .iter()
        .zip(&slice[..slice.len() - lag])
        .map(|(a, b)| a * b)
        .sum::<f32>()
        / (slice.len() - lag) as f32
}

fn argmax(values: &[f32]) -> Option<usize> {
    values
        .iter()
        .enumerate()
        .max_by(|(_, l), (_, r)| l.total_cmp(r))
        .map(|(i, _)| i)
}

fn median_in_place(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let len = values.len();
    let mid = len / 2;
    let (left, &mut mid_val, _) = values.select_nth_unstable_by(mid, f32::total_cmp);
    if len.is_multiple_of(2) {
        let prev = left
            .iter()
            .copied()
            .max_by(f32::total_cmp)
            .unwrap_or(mid_val);
        (prev + mid_val) * 0.5
    } else {
        mid_val
    }
}
