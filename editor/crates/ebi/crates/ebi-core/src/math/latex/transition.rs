//! Keep unchanged formula fragments together while their layout changes.
use crate::{
    Element, Fraction, Geometry, Number, Paint, TextSegment, Unit, cache::SharedCache, math,
    verify::Bounds,
};
use imbl::Vector;
use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
};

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

fn pairs(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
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

struct Correspondence {
    from: Weak<Geometry>,
    to: Weak<Geometry>,
    pairs: Vec<Option<usize>>,
}

fn correspondence(
    from: &Arc<Geometry>,
    to: &Arc<Geometry>,
    old: &Vector<Element>,
    new: &Vector<Element>,
) -> Arc<Correspondence> {
    static CACHE: SharedCache<(usize, usize), Correspondence> =
        SharedCache::new(2 * 1024 * 1024, 128);
    let key = (Arc::as_ptr(from) as usize, Arc::as_ptr(to) as usize);
    let (before, after) = (Arc::downgrade(from), Arc::downgrade(to));
    if let Some(plan) = CACHE.get(&key)
        && Weak::ptr_eq(&plan.from, &before)
        && Weak::ptr_eq(&plan.to, &after)
    {
        return plan;
    }
    let (old, new): (Vec<_>, Vec<_>) = (
        old.iter().map(identity).collect(),
        new.iter().map(identity).collect(),
    );
    let plan = Arc::new(Correspondence {
        from: before,
        to: after,
        pairs: pairs(&old, &new),
    });
    let bytes =
        std::mem::size_of::<Correspondence>() + std::mem::size_of_val(plan.pairs.as_slice());
    CACHE.lock().insert(key, plan.clone(), bytes);
    plan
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
    let plan = correspondence(&from.geometry, &to.geometry, old, new);
    let mut used = vec![false; old.len()];
    for &i in plan.pairs.iter().flatten() {
        used[i] = true;
    }
    let mut children = Vector::new();
    let t = math::to_f64(progress)?;
    let change = progress * Fraction::from(2) - one;
    let outgoing = || old.iter().zip(&used).filter_map(|(s, u)| (!u).then_some(s));
    let incoming = new
        .iter()
        .zip(&plan.pairs)
        .filter_map(|(s, p)| p.is_none().then_some(s));
    let (from_center, to_center) = (center(outgoing()), center(incoming));
    let visibility = math::to_f64(change)?.abs();
    for (next, prev) in new.iter().zip(&plan.pairs) {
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
        } else if change > 0.into() {
            fade(&mut shape, from_center.or(to_center), change, visibility);
        } else {
            continue;
        }
        children.push_back(shape);
    }
    if change < 0.into() {
        for before in outgoing() {
            let mut out = before.clone();
            fade(&mut out, to_center.or(from_center), -change, visibility);
            out.id.push_str("/@outgoing");
            children.push_back(out);
        }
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
