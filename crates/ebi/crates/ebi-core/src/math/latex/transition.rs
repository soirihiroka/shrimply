//! Keep unchanged formula fragments together while their layout changes.
use crate::{
    Element, Fraction, Geometry, Number, Paint, TextSegment, Unit, cache::Cache, math,
    verify::Bounds,
};
use imbl::Vector;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock, Weak},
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
    // Glyph IDs end in a decimal character code and the scale's hexadecimal
    // bits. Size font variants draw the same logical delimiter at other sizes.
    if let Some((glyph, _)) = key.rsplit_once('-')
        && let Some((font, character)) = glyph.rsplit_once('-')
    {
        return if font.starts_with("Size")
            || character
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .is_some_and(|ch| "()[]{}|‖⟨⟩⌈⌉⌊⌋".contains(ch))
        {
            character
        } else {
            glyph
        };
    }
    key
}

fn pairs(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    if old == new {
        return (0..new.len()).map(Some).collect();
    }
    let mut matches = vec![None; new.len()];
    const MAX_COMPARISONS: usize = 1_000_000;
    let mut candidates = BTreeMap::<_, Vec<_>>::new();
    for (index, key) in new.iter().enumerate() {
        candidates.entry(*key).or_default().push(index);
    }
    let mut claimed = vec![false; old.len()];
    let mut comparisons = MAX_COMPARISONS;
    let mut runs = vec![(0, 0); new.len() + 1];
    // Manim's TransformMatchingStrings claims the longest remaining contiguous
    // matching block before looking at individual shapes.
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
                    let length = if runs[j].0 == i { runs[j].1 + 1 } else { 1 };
                    runs[j + 1] = (i + 1, length);
                    if length > best.0 || length == best.0 && (i, j) < (best.1, best.2) {
                        best = (length, i, j);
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
    type Plans = Cache<(usize, usize), Correspondence>;
    static CACHE: OnceLock<Mutex<Plans>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(2 * 1024 * 1024, 128)));
    let key = (Arc::as_ptr(from) as usize, Arc::as_ptr(to) as usize);
    let before = Arc::downgrade(from);
    let after = Arc::downgrade(to);
    if let Some(plan) = cache.lock().expect("Tex transition cache").get(&key)
        && Weak::ptr_eq(&plan.from, &before)
        && Weak::ptr_eq(&plan.to, &after)
    {
        return plan;
    }
    let old = old.iter().map(identity).collect::<Vec<_>>();
    let new = new.iter().map(identity).collect::<Vec<_>>();
    let plan = Arc::new(Correspondence {
        from: before,
        to: after,
        pairs: pairs(&old, &new),
    });
    let bytes =
        std::mem::size_of::<Correspondence>() + std::mem::size_of_val(plan.pairs.as_slice());
    cache
        .lock()
        .expect("Tex transition cache")
        .insert(key, plan.clone(), bytes);
    plan
}

fn mix(a: [f64; 2], b: [f64; 2], progress: f64) -> [f64; 2] {
    std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * progress)
}

fn center<'a>(shapes: impl Iterator<Item = &'a Element>) -> Option<[f64; 2]> {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for shape in shapes {
        let Geometry::Outline { bounds, .. } = shape.geometry.as_ref() else {
            continue;
        };
        for axis in 0..2 {
            let position = shape.position.values[axis];
            min[axis] = min[axis].min(position + bounds.min.values[axis]);
            max[axis] = max[axis].max(position + bounds.max.values[axis]);
        }
    }
    min[0].is_finite().then(|| mix(min, max, 0.5))
}

fn fade(shape: &mut Element, anchor: Option<[f64; 2]>, amount: Fraction, progress: f64) {
    let anchor = anchor.unwrap_or(shape.position.values);
    shape.position.values = mix(anchor, shape.position.values, progress);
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
    let blend = |a, b| mix(a, b, progress);
    let points = (a.len() == b.len())
        .then(|| {
            a.iter()
                .zip(b.iter())
                .map(|(a, b)| {
                    Some(match (a, b) {
                        (TextSegment::Move(a), TextSegment::Move(b)) => {
                            TextSegment::Move(blend(*a, *b))
                        }
                        (TextSegment::Line(a), TextSegment::Line(b)) => {
                            TextSegment::Line(blend(*a, *b))
                        }
                        (TextSegment::Curve(a, b, c), TextSegment::Curve(x, y, z)) => {
                            TextSegment::Curve(blend(*a, *x), blend(*b, *y), blend(*c, *z))
                        }
                        (TextSegment::Close, TextSegment::Close) => TextSegment::Close,
                        _ => return None,
                    })
                })
                .collect::<Option<Vec<_>>>()
        })
        .flatten()
        .unwrap_or_else(|| {
            // Delimiter fonts can change contour topology at a size threshold.
            // Keep a single silhouette at the interpolated dimensions throughout.
            let (points, extent) = if progress < 0.5 {
                (a, before.max.values)
            } else {
                (b, after.max.values)
            };
            let scale = |p: [f64; 2]| {
                std::array::from_fn(|axis| {
                    if extent[axis] == 0. {
                        p[axis]
                    } else {
                        p[axis] * size[axis] / extent[axis]
                    }
                })
            };
            points
                .iter()
                .map(|point| match *point {
                    TextSegment::Move(p) => TextSegment::Move(scale(p)),
                    TextSegment::Line(p) => TextSegment::Line(scale(p)),
                    TextSegment::Curve(a, b, c) => TextSegment::Curve(scale(a), scale(b), scale(c)),
                    TextSegment::Close => TextSegment::Close,
                })
                .collect()
        });
    Arc::new(Geometry::Outline {
        outline: Arc::new(points),
        bounds: Bounds {
            min: before.min,
            max: crate::Vec2 {
                values: size,
                unit: Unit::Length,
            },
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
    for index in plan.pairs.iter().flatten() {
        used[*index] = true;
    }
    let mut children = Vector::new();
    let t = math::to_f64(progress)?;
    let change = progress * Fraction::from(2) - one;
    let outgoing = || {
        old.iter()
            .zip(&used)
            .filter_map(|(shape, used)| (!used).then_some(shape))
    };
    let incoming = new
        .iter()
        .zip(&plan.pairs)
        .filter_map(|(shape, pair)| pair.is_none().then_some(shape));
    // Manim-style point fades stay near the changed fragment in a larger equation.
    let from_center = center(outgoing());
    let to_center = center(incoming);
    let visibility = math::to_f64(change)?.abs();
    for (next, previous) in new.iter().zip(&plan.pairs) {
        let mut shape = next.clone();
        if let Some(previous) = previous {
            let before = &old[*previous];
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
            let mut outgoing = before.clone();
            // Complete the old ink's motion before introducing the replacement.
            fade(
                &mut outgoing,
                to_center.or(from_center),
                -change,
                visibility,
            );
            outgoing.id.push_str("/@outgoing");
            children.push_back(outgoing);
        }
    }
    let mut frame = to.clone();
    for (dimension, old) in [
        (&mut frame.layout.width, from.layout.width),
        (&mut frame.layout.height, from.layout.height),
    ] {
        let (Some(old), Some(new)) = (old, *dimension) else {
            return Err("Tex content has no intrinsic size".into());
        };
        *dimension = Some(Number {
            value: math::visual_lerp(old.value, new.value, progress)?,
            unit: Unit::Length,
        });
    }
    *Arc::make_mut(&mut frame.geometry)
        .children_mut()
        .expect("Tex content Box") = children;
    Ok(Arc::new(frame))
}
