use std::borrow::Cow;

use lyon_path::{Event, Path, iterator::PathIterator as _, math::point};
use panko::Vec2;

#[derive(Clone, Copy, Debug)]
pub struct ResolvedShakyPath {
    pub amplitude: f32,
    pub step_size: f32,
    pub seed: u32,
}

pub fn shake<'a>(
    path: &'a Path,
    effects: &[ResolvedShakyPath],
    work: &mut usize,
) -> Result<Cow<'a, Path>, String> {
    let mut result = Cow::Borrowed(path);
    for effect in effects {
        if !effect.amplitude.is_finite()
            || !effect.step_size.is_finite()
            || effect.step_size <= 0.
            || effect.amplitude < 0.
        {
            return Err("invalid shaky path effect".into());
        }
        if effect.amplitude > 0. {
            result = Cow::Owned(displace(&result, *effect, work)?);
        }
    }
    Ok(result)
}

fn displace(path: &Path, effect: ResolvedShakyPath, work: &mut usize) -> Result<Path, String> {
    let mut output = Path::builder();
    let mut contour = Vec::new();
    let mut distances = Vec::new();
    let mut seed = effect.seed;
    for event in path.iter().flattened(0.25) {
        match event {
            Event::Begin { at } => contour.push(Vec2::new(at.x, at.y)),
            Event::Line { to, .. } => contour.push(Vec2::new(to.x, to.y)),
            Event::End { close, .. } => {
                if close {
                    contour.push(contour[0]);
                }
                distances.clear();
                let mut length = 0.;
                distances.push(length);
                for vertices in contour.windows(2) {
                    length += vertices[0].distance(vertices[1]);
                    distances.push(length);
                }
                let pieces = (length / effect.step_size).round().max(1.) as usize;
                let count = pieces
                    .checked_add(usize::from(!close))
                    .ok_or("shaky path subdivision overflow")?;
                *work = work
                    .checked_sub(count)
                    .ok_or("shaky path exceeds work budget")?;
                let segment_geom = |seg: usize| {
                    let start = contour[seg];
                    let span = contour[(seg + 1).min(contour.len() - 1)] - start;
                    let inv = span.length().recip();
                    let (inv_len, normal) = if inv.is_finite() {
                        (inv, span.perp() * inv)
                    } else {
                        (0., Vec2::ZERO)
                    };
                    (start, span, inv_len, normal)
                };
                let mut segment = 0;
                let mut geom = segment_geom(0);
                let step = length / pieces as f32;
                for index in 0..count {
                    let at = index as f32 * step;
                    let prev_segment = segment;
                    while segment + 2 < distances.len() && distances[segment + 1] < at {
                        segment += 1;
                    }
                    if segment != prev_segment {
                        geom = segment_geom(segment);
                    }
                    let (start, span, inv_len, normal) = geom;
                    let parameter = (at - distances[segment]) * inv_len;
                    seed = panko_core::motion_noise::next_seed(seed);
                    let random = (f64::from(seed) / f64::from(1_u32 << 31) - 1.) as f32;
                    let sample = start + span * parameter + normal * (effect.amplitude * random);
                    if index == 0 {
                        output.begin(point(sample.x, sample.y));
                    } else {
                        output.line_to(point(sample.x, sample.y));
                    }
                }
                output.end(close);
                contour.clear();
            }
            _ => unreachable!("flattened paths have only lines"),
        }
    }
    Ok(output.build())
}
