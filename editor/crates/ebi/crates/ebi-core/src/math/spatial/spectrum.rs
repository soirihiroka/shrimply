//! Analyze overlapping windows in time order so the mixer runs only once.
use super::*;
use crate::{
    audio::{Event, Mixer, RATE},
    math::audio::frame,
    plan::{MAX_PLAN_NODES, Node},
};
use rustfft::{FftPlanner, num_complex::Complex32};
use std::f32::consts::TAU;

pub(super) fn evaluate(
    _: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let times = a.list("times")?;
    if times.len() > MAX_POINTS {
        return Err("too many spectrum windows".into());
    }
    let size = a.usize_in("fft_size", 128, 32768, 2048)?;
    if !size.is_power_of_two() {
        return Err("FFT size must be a power of two".into());
    }
    let nyquist = f64::from(RATE) / 2.;
    let low = a.f64_in("low", 0., nyquist, 0.)?;
    let high = a.f64_in("high", low, nyquist, nyquist)?;
    let bin = size as f64 / f64::from(RATE);
    let first = (low * bin).ceil() as usize;
    let end = (high * bin).floor() as usize + 1;
    let coeff = match a.str_or("window", "hann")? {
        "hann" => [0.5, 0.5, 0.],
        "hamming" => [0.54, 0.46, 0.],
        "blackman" => [0.42, 0.5, 0.08],
        "rectangular" => [1., 0., 0.],
        _ => return Err("unknown FFT window".into()),
    };
    let weights = match a.str_or("channel", "mix")? {
        "mix" => [0.5, 0.5],
        "left" => [1., 0.],
        "right" => [0., 1.],
        _ => return Err("expected mix, left or right".into()),
    };
    let Value::Animation(sound) = a.req("sound")? else {
        return Err("expected audio".into());
    };
    let layout = sound
        .layout(None, MAX_PLAN_NODES)
        .map_err(|e| e.to_string())?;
    let duration = layout.duration.ok_or("sampling requires finite audio")?;
    let length = frame(duration)?;
    let mut events = Vec::new();
    for p in &layout.placements {
        match p.animation.node.as_ref() {
            Node::Sound { voice, .. } => events.push(Event::at(p, voice.clone())?),
            Node::Hold(Some(_)) | Node::Container(_) | Node::Repeat { count: Some(_), .. } => {}
            _ => return Err("expected notes, samples, rests or finite audio groups".into()),
        }
    }
    reserve(point_cost(times.len()))?;
    let mut centers = Vec::with_capacity(times.len());
    let mut out = vec![0.; times.len()];
    for (i, time) in times.iter().enumerate() {
        let t = time.number()?;
        if t.unit != Unit::Duration {
            return Err("expected sampling times in seconds".into());
        }
        let center = frame(t.value)?;
        if (0..length).contains(&center) {
            centers.push((center, i))
        }
    }
    centers.sort_unstable();
    if let Some(&(last, _)) = centers.last() {
        let frames = usize::try_from(last.saturating_add((size / 2) as i64).min(length))
            .map_err(|_| "audio position exceeds platform limits")?;
        let windows = || centers.chunk_by(|a, b| a.0 == b.0);
        let fft_cost = windows()
            .count()
            .saturating_mul(size)
            .saturating_mul(size.ilog2() as usize + 1);
        let mut work = frames.saturating_mul(4).saturating_add(fft_cost);
        for event in &events {
            let span = if event.cycle.is_some() {
                frames
            } else {
                usize::try_from(frame(event.duration)?)
                    .unwrap_or(usize::MAX)
                    .min(frames)
            };
            work = work.saturating_add(span);
        }
        reserve(NativeCost {
            work,
            bytes: size * 64,
            output_bytes: 0,
        })?;
        let mut mixer = Mixer::new(&events, duration)?;
        let mut samples = vec![[0.; 2]; size];
        let mut input = vec![Complex32::default(); size];
        let fft = FftPlanner::new().plan_fft_forward(size);
        let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        let window = (0..size)
            .map(|i| {
                let phase = TAU * i as f32 / size as f32;
                coeff[0] - coeff[1] * phase.cos() + coeff[2] * (2. * phase).cos()
            })
            .collect::<Vec<_>>();
        let norm = 1. / window.iter().sum::<f32>();
        let mut cursor = 0;
        for group in windows() {
            let center = group[0].0;
            let stop = center.saturating_add((size / 2) as i64);
            // Keep the last window including zero padding outside the clip.
            while cursor < stop {
                let take = (stop - cursor).min(size as i64) as usize;
                samples.rotate_left(take);
                let tail = &mut samples[size - take..];
                let used = mixer.render(tail)?;
                tail[used..].fill([0.; 2]);
                cursor += take as i64;
            }
            for ((v, [l, r]), w) in input.iter_mut().zip(&samples).zip(&window) {
                *v = Complex32::new((l * weights[0] + r * weights[1]) * w, 0.);
            }
            fft.process_with_scratch(&mut input, &mut scratch);
            let amplitude = input[first..end]
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let scale = if first + i == 0 || first + i == size / 2 {
                        norm
                    } else {
                        2. * norm
                    };
                    f64::from(v.norm() * scale)
                })
                .sum();
            for &(_, id) in group {
                out[id] = amplitude;
            }
        }
    }
    numbers(out, Unit::Number)
}
