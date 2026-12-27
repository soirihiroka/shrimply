use anyhow::{Result, ensure};
use num_rational::Ratio;

pub const RATE: usize = 22050;
pub const HOP: usize = 256;
pub type Time = Ratio<i128>;
pub fn round(x: Time) -> usize {
    let whole = x.to_integer();
    let twice = 2 * (x.numer() % x.denom());
    (whole + i128::from(twice > *x.denom() || twice == *x.denom() && whole % 2 == 1)) as usize
}
pub fn durations(seconds: Time, silence: Time, segments: &[Vec<usize>]) -> Result<Vec<usize>> {
    let speech = seconds - silence * (segments.len() as i128 - 1);
    ensure!(
        speech > Time::from_integer(0),
        "duration too short for pauses"
    );
    let frames = round(speech * RATE as i128 / HOP as i128);
    let sum = segments.iter().map(Vec::len).sum::<usize>();
    let (mut prev, mut end) = (0, 0);
    segments
        .iter()
        .map(|s| {
            end += s.len();
            let boundary = round(Time::new((frames * end) as i128, sum as i128));
            ensure!(boundary > prev, "duration too short for a segment");
            Ok(boundary - std::mem::replace(&mut prev, boundary))
        })
        .collect()
}
pub fn warp(audio: &[f32], units: usize, natural: usize, target: usize) -> Vec<usize> {
    let n = units as i128;
    let edge = |i: usize| round(Time::new(i as i128 * audio.len() as i128, n));
    let levels = (0..units)
        .map(|i| {
            let src = &audio[edge(i)..edge(i + 1)];
            10. * (src.iter().map(|s| s * s).sum::<f32>() / src.len() as f32)
                .max(1e-14)
                .log10()
        })
        .collect::<Vec<_>>();
    let threshold = (levels.iter().copied().fold(f32::NEG_INFINITY, f32::max) - 35.).max(-45.);
    let minimum = round(Time::new(2 * RATE as i128 * n, 25 * audio.len() as i128)).max(1);
    let mut runs = Vec::new();
    let mut start = 0;
    for (i, level) in levels.into_iter().chain([f32::INFINITY]).enumerate() {
        if level >= threshold {
            if i - start >= minimum {
                runs.push(start..i)
            }
            start = i + 1;
        }
    }
    let initial = natural as f32 / units as f32;
    let mut lengths = vec![initial; units];
    if target > natural {
        let delta = (target - natural) as f32
            / (units + 3 * runs.iter().map(|r| r.len()).sum::<usize>()) as f32;
        lengths.fill(initial + delta);
        for run in runs {
            lengths[run].fill(initial + 4. * delta);
        }
    } else {
        let capacity = |len: usize| (initial * len as f32 - 2.).max(0.);
        let total = runs.iter().map(|r| capacity(r.len())).sum::<f32>();
        if total > 0. {
            for run in runs {
                let amount = capacity(run.len()) * ((natural - target) as f32 / total).min(1.)
                    / run.len() as f32;
                lengths[run].fill(initial - amount);
            }
        }
    }
    let scale = target as f32 / lengths.iter().sum::<f32>();
    let (mut index, mut end) = (0, lengths[0] * scale);
    (0..target)
        .map(|t| {
            while index + 1 < units && end < t as f32 + 0.5 {
                index += 1;
                end += lengths[index] * scale;
            }
            index
        })
        .collect()
}
