use rayon::prelude::*;

use super::beat::BeatAnalysis;

pub(crate) fn detect_beats(samples: &[f32], sample_rate: u32) -> Option<BeatAnalysis> {
    use easyfft::dyn_size::realfft::DynRealFft;

    const FFT_SIZE: usize = 2_048;
    const HOP_SIZE: usize = 512;
    const MIN_BPM: usize = 40;
    const MAX_BPM: usize = 208;

    if sample_rate == 0 || samples.len() < FFT_SIZE * 2 {
        return None;
    }
    let window: Vec<f32> = (0..FFT_SIZE)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32).cos())
        .collect();
    let max_bin = (8_000_u64 * FFT_SIZE as u64 / u64::from(sample_rate))
        .clamp(1, (FFT_SIZE / 2) as u64) as usize;
    let mut previous = vec![0.0_f32; max_bin + 1];
    let mut onset = Vec::with_capacity(samples.len() / HOP_SIZE);
    let mut frame = vec![0.0_f32; FFT_SIZE];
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
            autocorr(&normalized, lag) * log_gauss(bpm / 120.0, 0.5)
        })
        .collect();
    let best_idx = argmax(&corr_values)?;
    let period = min_lag + best_idx;
    let correlation_peak = corr_values[best_idx];
    if correlation_peak <= f32::EPSILON {
        return None;
    }
    let correlation_median = median_in_place(&mut corr_values);
    let period_curve =
        dynamic_period_curve(&normalized, sample_rate, HOP_SIZE, min_lag, max_lag, period);

    let mut cumulative = normalized.clone();
    let mut predecessor = vec![None; normalized.len()];
    for i in 0..normalized.len() {
        let expected = period_curve[i];
        let first = i.saturating_sub(expected.saturating_mul(2));
        let last = i.saturating_sub((expected / 2).max(1));
        if first >= last {
            continue;
        }
        if let Some((best, score)) = (first..=last)
            .map(|c| {
                let ratio = (i - c) as f32 / expected as f32;
                (c, cumulative[c] - 8.0 * ratio.log2().powi(2))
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
) -> Vec<usize> {
    let fps = (sample_rate as usize / hop_size).max(1);
    let half_window = fps.saturating_mul(8) / 2;
    let mut anchors: Vec<usize> = (0..onset.len()).step_by(fps).collect();
    if anchors.last().copied() != Some(onset.len() - 1) {
        anchors.push(onset.len() - 1);
    }
    let lag_count = max_lag + 1 - min_lag;
    if anchors.len() < 2 || lag_count == 0 {
        return vec![global_period; onset.len()];
    }

    let scores: Vec<Vec<f32>> = anchors
        .par_iter()
        .map(|&anchor| {
            let window = &onset[anchor.saturating_sub(half_window)
                ..anchor.saturating_add(half_window).min(onset.len())];
            let mut row: Vec<f32> = (min_lag..=max_lag)
                .map(|lag| autocorr(window, lag))
                .collect();
            let peak = row.iter().copied().fold(0.0_f32, f32::max);
            for (i, score) in row.iter_mut().enumerate() {
                if peak > f32::EPSILON {
                    *score /= peak;
                }
                *score += 0.2 * log_gauss((min_lag + i) as f32 / global_period as f32, 0.75);
            }
            row
        })
        .collect();

    let mut cumulative = scores[0].clone();
    let mut predecessors = vec![vec![0_u16; lag_count]; anchors.len()];
    for anchor in 1..anchors.len() {
        let (next, pred): (Vec<_>, Vec<_>) = (0..lag_count)
            .into_par_iter()
            .map(|i| {
                let lag = (min_lag + i) as f32;
                let (prev, score) = (0..lag_count)
                    .map(|p| {
                        let ratio = lag / (min_lag + p) as f32;
                        (p, cumulative[p] - 2.0 * ratio.log2().powi(2))
                    })
                    .max_by(|(_, l), (_, r)| l.total_cmp(r))
                    .expect("tempo lag candidates non-empty");
                (scores[anchor][i] + score, prev as u16)
            })
            .unzip();
        predecessors[anchor] = pred;
        cumulative = next;
    }

    let mut lag_idx = argmax(&cumulative).unwrap_or_default();
    let mut anchor_periods = vec![global_period; anchors.len()];
    for anchor in (0..anchors.len()).rev() {
        anchor_periods[anchor] = min_lag + lag_idx;
        if anchor > 0 {
            lag_idx = usize::from(predecessors[anchor][lag_idx]);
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

fn log_gauss(ratio: f32, sigma: f32) -> f32 {
    (-0.5 * (ratio.log2() / sigma).powi(2)).exp()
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
    let mid = values.len() / 2;
    values.select_nth_unstable_by(mid, f32::total_cmp);
    if values.len().is_multiple_of(2) {
        let left = values[..mid]
            .iter()
            .copied()
            .max_by(f32::total_cmp)
            .unwrap_or(values[mid]);
        (left + values[mid]) * 0.5
    } else {
        values[mid]
    }
}
