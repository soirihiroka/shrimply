//! Conservative geometric proofs. Unknown is never reported as proved.
use crate::{
    Animation, Element, Fraction, Geometry, Property, Vec2,
    math::{float_arithmetic as calc, to_f64, transform},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub min: Vec2,
    pub max: Vec2,
}

impl Bounds {
    fn new(min: [f64; 2], max: [f64; 2]) -> Self {
        Self {
            min: Vec2::length(min[0], min[1]),
            max: Vec2::length(max[0], max[1]),
        }
    }
    fn from_rect([l, t, r, b]: [f64; 4]) -> Self {
        Self::new([l, t], [r, b])
    }
    pub fn union(self, other: Self) -> Self {
        Self::new(
            std::array::from_fn(|i| self.min.values[i].min(other.min.values[i])),
            std::array::from_fn(|i| self.max.values[i].max(other.max.values[i])),
        )
    }
    fn intersection(self, other: Self) -> Self {
        Self::new(
            std::array::from_fn(|i| self.min.values[i].max(other.min.values[i])),
            std::array::from_fn(|i| self.max.values[i].min(other.max.values[i])),
        )
    }
    fn enclosing(items: impl IntoIterator<Item = Self>) -> Option<Self> {
        items.into_iter().reduce(Self::union)
    }
    fn expand(self, outset: f64) -> Result<Self, String> {
        Ok(Self::new(
            [
                calc("-", self.min.values[0], outset)?,
                calc("-", self.min.values[1], outset)?,
            ],
            [
                calc("+", self.max.values[0], outset)?,
                calc("+", self.max.values[1], outset)?,
            ],
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Evidence {
    Proved,
    Refuted,
    Unknown,
    Sampled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verification {
    pub evidence: Evidence,
    pub message: String,
    pub time: Option<Fraction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Relation {
    Above,
    Below,
    LeftOf,
    RightOf,
    Overlaps,
    Disjoint,
    Contains,
    Touches,
    InsideCanvas,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Predicate {
    pub left: Element,
    pub right: Option<Element>,
    pub relation: Relation,
    pub gap: Fraction,
    pub continuous: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Contract {
    pub predicate: Arc<Predicate>,
    pub time: Fraction,
    pub required: bool,
    pub module: String,
    pub span: crate::Span,
    pub message: Option<String>,
}

fn test(relation: Relation, a: Bounds, b: Bounds, gap: f64) -> Option<bool> {
    let overlaps =
        (0..2).all(|i| a.min.values[i] < b.max.values[i] && a.max.values[i] > b.min.values[i]);
    Some(match relation {
        Relation::Above => calc("+", a.max.values[1], gap).ok()? <= b.min.values[1],
        Relation::Below => a.min.values[1] >= calc("+", b.max.values[1], gap).ok()?,
        Relation::LeftOf => calc("+", a.max.values[0], gap).ok()? <= b.min.values[0],
        Relation::RightOf => a.min.values[0] >= calc("+", b.max.values[0], gap).ok()?,
        Relation::Contains => inside(b, a),
        Relation::InsideCanvas => inside(a, b),
        Relation::Overlaps => overlaps,
        Relation::Disjoint => {
            (0..2).any(|i| a.max.values[i] <= b.min.values[i] || b.max.values[i] <= a.min.values[i])
        }
        Relation::Touches => {
            !overlaps
                && (0..2).any(|i| {
                    a.max.values[i] == b.min.values[i] || b.max.values[i] == a.min.values[i]
                })
                && (0..2).all(|i| {
                    a.min.values[i] <= b.max.values[i] && a.max.values[i] >= b.min.values[i]
                })
        }
    })
}

/// These predicates explicitly concern axis-aligned layout bounds, not pixel visibility.
pub fn evaluate(animation: &Animation, predicate: &Predicate, time: Fraction) -> Verification {
    evaluate_with(animation, predicate, time, |_, _| Ok(()))
}

pub fn evaluate_with(
    animation: &Animation,
    predicate: &Predicate,
    time: Fraction,
    mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
) -> Verification {
    let result = |evidence, message, time| Verification {
        evidence,
        message,
        time,
    };
    let mut sample = |element: &Element, t: Fraction| -> Result<Bounds, String> {
        if animation.list_views.owner(&element.id).is_some() {
            return Err("list-child assertions require composed layout evidence; assert on the containing Box instead".into());
        }
        if animation
            .layers
            .iter()
            .any(|v| v.element.find(&element.id).is_some() && v.element.id != element.id)
        {
            return Err("nested-object assertions require composed transform evidence".into());
        }
        let mut sampled = animation.sample_element_with(
            animation.find(&element.id).unwrap_or(element),
            t,
            &mut native,
        )?;
        let (w, h) = animation.logical_size();
        crate::layout::resolve(&mut sampled, to_f64(w)?, to_f64(h)?)?;
        bounds(&sampled)
    };
    let target = predicate
        .right
        .as_ref()
        .map_or_else(|| "the canvas".into(), |v| format!("'{}'", v.id));
    let describe = format!(
        "'{}' must be {:?} {target} (layout bounds, gap {}pt)",
        predicate.left.id, predicate.relation, predicate.gap
    );
    let gap = to_f64(predicate.gap).unwrap_or(f64::NAN);
    let mut at = |t| -> Result<(Bounds, Bounds), String> {
        let a = sample(&predicate.left, t)?;
        let b = match &predicate.right {
            Some(right) => sample(right, t)?,
            None => {
                let (w, h) = animation.logical_size();
                Bounds::new([0., 0.], [to_f64(w)?, to_f64(h)?])
            }
        };
        Ok((a, b))
    };
    let mut check_at = |t: Fraction, single: bool| -> Result<(Bounds, Bounds), Verification> {
        let (a, b) = at(t).map_err(|e| {
            let msg = if single {
                format!("{describe}; cannot verify: {e}")
            } else {
                format!("{describe}; {e}")
            };
            result(Evidence::Unknown, msg, Some(t))
        })?;
        match test(predicate.relation, a, b, gap) {
            None => Err(result(
                Evidence::Unknown,
                format!("{describe}; relationship arithmetic overflow"),
                Some(t),
            )),
            Some(true) => Ok((a, b)),
            Some(false) => Err(result(
                Evidence::Refuted,
                if single {
                    format!(
                        "{describe}; found left={a:?}, right={b:?} at {t}s. Adjust positions, sizes, or assertion timing."
                    )
                } else {
                    format!("{describe}; counterexample at {t}s: left={a:?}, right={b:?}")
                },
                Some(t),
            )),
        }
    };
    if !predicate.continuous {
        return match check_at(time, true) {
            Ok((a, b)) => result(
                Evidence::Proved,
                format!(
                    "{describe}; found left={a:?}, right={b:?} at {time}s. Adjust positions, sizes, or assertion timing."
                ),
                Some(time),
            ),
            Err(v) => v,
        };
    }
    let targets = || std::iter::once(&predicate.left).chain(predicate.right.iter());
    if animation.reactive.has_bindings()
        || !animation.list_views.is_empty()
        || targets().any(|el| {
            animation
                .code_views
                .get(&el.id)
                .is_some_and(|s| !s.events.is_empty())
        })
    {
        return result(
            Evidence::Unknown,
            format!(
                "{describe}; continuous proof of retained reactive properties is not supported; use explicit frame checks"
            ),
            None,
        );
    }
    for element in targets() {
        let mut unsupported = false;
        element.visit_ids(&mut |id| {
            unsupported |= animation
                .find(id)
                .is_some_and(|el| el.layout.trace.is_some())
                || animation.tracks.get(id).is_some_and(|v| {
                    v.contains_key(&Property::Rotation)
                        || v.contains_key(&Property::Scale)
                        || v.contains_key(&Property::StretchX)
                        || v.get(&Property::Position).is_some_and(|ts| {
                            ts.iter().any(|t| {
                                t.curve.is_some()
                                    || matches!(
                                        t.easing,
                                        crate::Easing::Overshoot
                                            | crate::Easing::SpringBouncy
                                            | crate::Easing::Interpolation(_)
                                    )
                            })
                        })
                });
        });
        if unsupported {
            return result(
                Evidence::Unknown,
                format!(
                    "{describe}; continuous proof supports bounded translations with fixed scale/rotation. Use explicit frame checks for this motion."
                ),
                None,
            );
        }
    }
    let mut times = vec![0.into(), animation.duration];
    for el in targets() {
        if let Some(ts) = animation
            .tracks
            .get(&el.id)
            .and_then(|v| v.get(&Property::Position))
        {
            times.extend(ts.iter().flat_map(|t| [t.start, t.end]));
        }
    }
    times.sort();
    times.dedup();
    let mut samples = Vec::new();
    for t in times {
        match check_at(t, false) {
            Ok(pair) => samples.push(pair),
            Err(v) => return v,
        }
    }
    for pair in samples.windows(2) {
        let ((a, b), (c, d)) = (pair[0], pair[1]);
        let proved = match predicate.relation {
            Relation::InsideCanvas => Some(inside(a.union(c), b.intersection(d))),
            Relation::Contains => Some(inside(b.union(d), a.intersection(c))),
            Relation::Overlaps => test(
                Relation::Overlaps,
                a.intersection(c),
                b.intersection(d),
                gap,
            ),
            Relation::Touches => Some(a == c && b == d),
            rel => test(rel, a.union(c), b.union(d), gap),
        };
        if proved != Some(true) {
            return result(
                Evidence::Unknown,
                format!(
                    "{describe}; endpoint checks passed but conservative continuous envelopes overlap. This is not a proof of failure."
                ),
                None,
            );
        }
    }
    result(
        Evidence::Proved,
        format!(
            "{describe}; proved over [0, {}]s using monotonic translation envelopes",
            animation.duration
        ),
        None,
    )
}

pub fn bounds(element: &Element) -> Result<Bounds, String> {
    if element.horizontal.scale != 1.into() {
        return Err("horizontal stretch bounds require renderer evidence".into());
    }
    bounds_at(
        element,
        element.position,
        element.rotation,
        to_f64(element.scale)?,
    )
}

pub(crate) fn bounds_at(
    element: &Element,
    position: Vec2,
    rotation: Fraction,
    scale: f64,
) -> Result<Bounds, String> {
    if rotation != 0.into()
        && !matches!(
            element.geometry.as_ref(),
            Geometry::Box { .. } | Geometry::Path { .. } | Geometry::Outline { .. }
        )
    {
        return Err("rotated bounds require renderer evidence".into());
    }
    let local = match element.geometry.as_ref() {
        Geometry::Circle { radius } => {
            let r = to_f64(*radius)?;
            Bounds::new([-r, -r], [r, r])
        }
        Geometry::Media { width, height, .. } => {
            let (hw, hh) = (
                calc("/", to_f64(*width)?, 2.0)?,
                calc("/", to_f64(*height)?, 2.0)?,
            );
            Bounds::new([-hw, -hh], [hw, hh])
        }
        Geometry::Line { end, .. } => {
            Bounds::new([0., 0.], [0., 0.]).union(Bounds::new(end.values, end.values))
        }
        Geometry::Polygon { points } | Geometry::Polyline { points, .. } => {
            Bounds::enclosing(points.iter().map(|p| Bounds::new(p.values, p.values)))
                .ok_or("empty path")?
        }
        Geometry::Box { .. } | Geometry::Code { .. } if element.layout.clips() => {
            Bounds::from_rect(crate::scrolling::viewport(element)?)
        }
        Geometry::Box { children, .. } => {
            let dim = |n: Option<crate::Number>| -> Result<f64, String> {
                to_f64(
                    n.filter(|n| n.unit == crate::Unit::Length)
                        .ok_or("Box bounds require resolved layout dimensions")?
                        .value,
                )
            };
            let size = [dim(element.layout.width)?, dim(element.layout.height)?];
            let mut init = Bounds::new([0., 0.], size);
            if let Some(crate::math::projection::Plot::Plane(plane)) =
                element.layout.plot.as_deref()
                && let Some(bounds) = plane.discs.as_ref().and_then(|batch| batch.bounds)
            {
                init = init.union(Bounds::from_rect(std::array::from_fn(|i| {
                    size[i % 2] * 0.5 + f64::from(bounds[i])
                })));
            }
            children
                .iter()
                .try_fold(init, |acc, c| Ok::<_, String>(acc.union(bounds(c)?)))?
        }
        Geometry::Code { pending: true, .. } => {
            return Err("code layout is unresolved; native layout must resolve the sampled source/styles before computing visual bounds".into());
        }
        Geometry::Code { children, .. } => {
            Bounds::enclosing(children.iter().map(bounds).collect::<Result<Vec<_>, _>>()?)
                .ok_or("empty group")?
        }
        Geometry::Outline { bounds, .. } | Geometry::Path { bounds, .. } => *bounds,
        Geometry::Text {
            bounds, pending, ..
        } => {
            if *pending {
                return Err("text shaping is unresolved; native layout must resolve the sampled text/font before computing visual bounds".into());
            }
            *bounds
        }
    };
    let border = element
        .stroke
        .as_ref()
        .map(|s| to_f64(s.width))
        .transpose()?
        .unwrap_or(0.);
    let path_width = element
        .geometry
        .stroke_width()
        .map(to_f64)
        .transpose()?
        .unwrap_or(0.);
    if border < 0. || path_width < 0. {
        return Err("stroke width must be nonnegative".into());
    }
    let outset = element.layout.stroke_style.outset(
        border.max(path_width),
        !matches!(element.geometry.as_ref(), Geometry::Line { .. }),
    );
    let local = local.expand(outset)?;
    Ok(Bounds::from_rect(transform::bounds(
        transform::element_at(element, position.values, rotation, scale)?,
        [
            local.min.values[0],
            local.min.values[1],
            local.max.values[0],
            local.max.values[1],
        ],
    )?))
}

pub fn inside(inner: Bounds, outer: Bounds) -> bool {
    (0..2).all(|i| {
        inner.min.values[i] >= outer.min.values[i] && inner.max.values[i] <= outer.max.values[i]
    })
}
