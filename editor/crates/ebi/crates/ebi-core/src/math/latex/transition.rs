//! Keep unchanged formula fragments together while their layout changes.
use crate::{
    Element, Fraction, Geometry, Number, Paint, TextSegment, Unit,
    cache::{WeakPairCache, WeakPairEntry},
    math,
    verify::Bounds,
};
use imbl::Vector;
use std::{collections::BTreeMap, ops::Range, sync::Arc};

/// Each explicit pair has a private matching group. Index zero is the automatic group.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Matches {
    old: Box<[usize]>,
    new: Box<[usize]>,
    shifts: Box<[[f64; 2]]>,
}

impl Matches {
    pub fn new(
        from: &Element,
        to: &Element,
        ranges: Vec<[Range<usize>; 2]>,
    ) -> Result<Self, String> {
        let count = ranges.len();
        let (left, right) = ranges.into_iter().map(|[a, b]| (a, b)).unzip();
        let old = super::fragment_groups(from, left)?;
        let new = super::fragment_groups(to, right)?;
        let centers = |frame: &Element, groups: &[usize]| {
            let mut parts = vec![Vec::new(); count];
            for (shape, &group) in frame
                .geometry
                .children()
                .ok_or("expected Tex outlines")?
                .iter()
                .zip(groups)
            {
                if group != 0 {
                    parts[group - 1].push(shape);
                }
            }
            parts
                .into_iter()
                .map(|part| center(part.into_iter()).ok_or("Tex match has no visible outline"))
                .collect::<Result<Vec<_>, _>>()
        };
        let shifts = centers(from, &old)?
            .into_iter()
            .zip(centers(to, &new)?)
            .map(|(a, b)| [b[0] - a[0], b[1] - a[1]])
            .collect();
        Ok(Self { old, new, shifts })
    }

    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(self.old.as_ref())
            + size_of_val(self.new.as_ref())
            + size_of_val(self.shifts.as_ref())
    }
}

fn identity(shape: &Element) -> &str {
    let key = shape.id.rsplit('/').nth(2).unwrap_or(&shape.id);
    if let Some(rule) = key.strip_prefix("line-") {
        return if rule.ends_with("-true") {
            "dashed"
        } else {
            "rule"
        };
    }
    if key.starts_with("rect-") {
        return "rect";
    }
    if let Some((glyph, _)) = key.rsplit_once('-')
        && let Some((font, ch)) = glyph.rsplit_once('-')
    {
        let delimiter = font.starts_with("Size")
            || ch
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .is_some_and(|c| "()[]{}|‖⟨⟩⌈⌉⌊⌋".contains(c));
        return if delimiter { ch } else { glyph };
    }
    key
}

fn pairs(old: &[(usize, &str)], new: &[(usize, &str)]) -> Vec<Option<usize>> {
    if old == new {
        return (0..new.len()).map(Some).collect();
    }
    let mut matches = vec![None; new.len()];
    let mut candidates = BTreeMap::<_, Vec<_>>::new();
    for (index, key) in new.iter().enumerate() {
        candidates.entry(*key).or_default().push(index);
    }
    let mut claimed = vec![false; old.len()];
    let mut comparisons = 1_000_000usize;
    let mut runs = vec![(0, 0); new.len() + 1];
    loop {
        runs.fill((0, 0));
        let mut best = (0, 0, 0);
        for (i, key) in old.iter().enumerate() {
            if claimed[i] {
                continue;
            }
            if let Some(indices) = candidates.get(key) {
                for &j in indices.iter().rev() {
                    if comparisons == 0 {
                        return matches;
                    }
                    comparisons -= 1;
                    if matches[j].is_some() {
                        continue;
                    }
                    let len = if runs[j].0 == i { runs[j].1 + 1 } else { 1 };
                    runs[j + 1] = (i + 1, len);
                    if len > best.0 || len == best.0 && (i, j) < (best.1, best.2) {
                        best = (len, i, j);
                    }
                }
            }
        }
        let (length, old_end, new_end) = best;
        if length == 0 {
            return matches;
        }
        for offset in 0..length {
            claimed[old_end - offset] = true;
            matches[new_end - offset] = Some(old_end - offset);
        }
    }
}

fn correspondence(
    from: &Arc<Geometry>,
    to: &Arc<Geometry>,
    old: &Vector<Element>,
    new: &Vector<Element>,
    matches: Option<&Matches>,
) -> Arc<WeakPairEntry<Geometry, Geometry, Vec<Option<usize>>>> {
    static CACHE: WeakPairCache<Geometry, Geometry, Vec<Option<usize>>> =
        WeakPairCache::new(2 * 1024 * 1024, 128);
    CACHE
        .get_or_try_insert(from, to, || {
            let (old, new): (Vec<_>, Vec<_>) = (
                old.iter()
                    .enumerate()
                    .map(|(i, s)| (matches.map_or(0, |m| m.old[i]), identity(s)))
                    .collect(),
                new.iter()
                    .enumerate()
                    .map(|(i, s)| (matches.map_or(0, |m| m.new[i]), identity(s)))
                    .collect(),
            );
            let matched = pairs(&old, &new);
            let bytes = std::mem::size_of::<Vec<Option<usize>>>()
                + std::mem::size_of_val(matched.as_slice());
            Ok::<_, std::convert::Infallible>((matched, bytes))
        })
        .unwrap()
}

fn mix(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    std::array::from_fn(|ax| a[ax] + (b[ax] - a[ax]) * t)
}

fn map_segment(seg: TextSegment, mut f: impl FnMut([f64; 2]) -> [f64; 2]) -> TextSegment {
    match seg {
        TextSegment::Move(p) => TextSegment::Move(f(p)),
        TextSegment::Line(p) => TextSegment::Line(f(p)),
        TextSegment::Curve(a, b, c) => TextSegment::Curve(f(a), f(b), f(c)),
        TextSegment::Close => TextSegment::Close,
    }
}

fn center<'a>(shapes: impl Iterator<Item = &'a Element>) -> Option<[f64; 2]> {
    let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for shape in shapes {
        let Geometry::Outline { bounds, .. } = shape.geometry.as_ref() else {
            continue;
        };
        for ax in 0..2 {
            let pos = shape.position.values[ax];
            min[ax] = min[ax].min(pos + bounds.min.values[ax]);
            max[ax] = max[ax].max(pos + bounds.max.values[ax]);
        }
    }
    min[0].is_finite().then(|| mix(min, max, 0.5))
}

fn fade(shape: &mut Element, anchor: Option<[f64; 2]>, amount: Fraction, progress: f64) {
    shape.position.values = mix(
        anchor.unwrap_or(shape.position.values),
        shape.position.values,
        progress,
    );
    shape.scale = amount;
    shape.opacity = amount;
}

fn outline(from: &Arc<Geometry>, to: &Arc<Geometry>, progress: f64) -> Arc<Geometry> {
    if from == to {
        return to.clone();
    }
    let (
        Geometry::Outline {
            outline: a,
            bounds: before,
        },
        Geometry::Outline {
            outline: b,
            bounds: after,
        },
    ) = (from.as_ref(), to.as_ref())
    else {
        return to.clone();
    };
    let size = mix(before.max.values, after.max.values, progress);
    let blend = |p, q| mix(p, q, progress);
    let points = (a.len() == b.len())
        .then(|| {
            a.iter()
                .zip(b.iter())
                .map(|pair| {
                    Some(match pair {
                        (TextSegment::Move(p), TextSegment::Move(q)) => {
                            TextSegment::Move(blend(*p, *q))
                        }
                        (TextSegment::Line(p), TextSegment::Line(q)) => {
                            TextSegment::Line(blend(*p, *q))
                        }
                        (TextSegment::Curve(p0, p1, p2), TextSegment::Curve(q0, q1, q2)) => {
                            TextSegment::Curve(blend(*p0, *q0), blend(*p1, *q1), blend(*p2, *q2))
                        }
                        (TextSegment::Close, TextSegment::Close) => TextSegment::Close,
                        _ => return None,
                    })
                })
                .collect::<Option<Vec<_>>>()
        })
        .flatten()
        .unwrap_or_else(|| {
            let (pts, extent) = if progress < 0.5 {
                (a, before.max.values)
            } else {
                (b, after.max.values)
            };
            let scale = |p: [f64; 2]| {
                std::array::from_fn(|ax| {
                    if extent[ax] == 0. {
                        p[ax]
                    } else {
                        p[ax] * size[ax] / extent[ax]
                    }
                })
            };
            pts.iter()
                .cloned()
                .map(|seg| map_segment(seg, scale))
                .collect()
        });
    Arc::new(Geometry::Outline {
        outline: Arc::new(points),
        bounds: Bounds {
            min: before.min,
            max: crate::Vec2::length(size[0], size[1]),
        },
    })
}

pub(crate) fn sample(
    from: &Element,
    to: &Element,
    progress: Fraction,
) -> Result<Arc<Element>, String> {
    if progress == 0.into() {
        return Ok(Arc::new(from.clone()));
    }
    let one = Fraction::from(1);
    if progress == one {
        return Ok(Arc::new(to.clone()));
    }
    let old = from
        .geometry
        .children()
        .ok_or("invalid Tex transition source")?;
    let new = to
        .geometry
        .children()
        .ok_or("invalid Tex transition destination")?;
    let matches = to.layout.latex.as_ref().and_then(|f| f.matches.as_deref());
    if let Some(m) = matches
        && (m.old.len() != old.len() || m.new.len() != new.len())
    {
        return Err("Tex matches require the original formula outlines".into());
    }
    let plan = correspondence(&from.geometry, &to.geometry, old, new, matches);
    let mut used = vec![false; old.len()];
    for &i in plan.2.iter().flatten() {
        used[i] = true;
    }
    let mut children = Vector::new();
    let t = math::to_f64(progress)?;
    let change = progress * Fraction::from(2) - one;
    let outgoing = || {
        old.iter()
            .zip(&used)
            .enumerate()
            .filter_map(|(i, (s, u))| (!u).then_some((s, matches.map_or(0, |m| m.old[i]))))
    };
    let incoming = || {
        new.iter()
            .zip(&plan.2)
            .enumerate()
            .map(|(i, (s, p))| (s, p, matches.map_or(0, |m| m.new[i])))
    };
    let from_center = center(outgoing().filter_map(|(s, g)| (g == 0).then_some(s)));
    let to_center = center(incoming().filter_map(|(s, p, g)| (p.is_none() && g == 0).then_some(s)));
    let visibility = math::to_f64(change)?.abs();
    // Renamed glyphs crossfade along the same trajectory as their partner.
    let shift = |shape: &mut Element,
                 group: usize,
                 amount: Fraction,
                 distance: f64|
     -> Result<(), String> {
        let delta = matches
            .and_then(|m| m.shifts.get(group - 1))
            .ok_or("invalid Tex match group")?;
        for (pos, d) in shape.position.values.iter_mut().zip(delta) {
            *pos += d * distance;
        }
        shape.opacity = amount;
        Ok(())
    };
    for (next, prev, group) in incoming() {
        let mut shape = next.clone();
        if let Some(prev) = prev {
            let before = &old[*prev];
            shape.position.values = mix(before.position.values, next.position.values, t);
            shape.geometry = outline(&before.geometry, &next.geometry, t);
            if let (Paint::Solid(old), Paint::Solid(new)) = (&before.fill, &next.fill)
                && old != new
            {
                shape.fill = math::paint::color_lerp(old, new, progress)?.into();
            }
        } else if group != 0 {
            shift(&mut shape, group, progress, t - 1.)?;
        } else if change > 0.into() {
            fade(&mut shape, from_center.or(to_center), change, visibility);
        } else {
            continue;
        }
        children.push_back(shape);
    }
    for (before, group) in outgoing() {
        if group == 0 && change >= 0.into() {
            continue;
        }
        let mut out = before.clone();
        if group != 0 {
            shift(&mut out, group, one - progress, t)?;
        } else {
            fade(&mut out, to_center.or(from_center), -change, visibility);
        }
        out.id.push_str("/@outgoing");
        children.push_back(out);
    }
    let mut frame = to.clone();
    for (dim, old_dim) in [
        (&mut frame.layout.width, from.layout.width),
        (&mut frame.layout.height, from.layout.height),
    ] {
        let (Some(old_dim), Some(new_dim)) = (old_dim, *dim) else {
            return Err("Tex content has no intrinsic size".into());
        };
        *dim = Some(Number {
            value: math::visual_lerp(old_dim.value, new_dim.value, progress)?,
            unit: Unit::Length,
        });
    }
    *Arc::make_mut(&mut frame.geometry)
        .children_mut()
        .expect("Tex content Box") = children;
    Ok(Arc::new(frame))
}
