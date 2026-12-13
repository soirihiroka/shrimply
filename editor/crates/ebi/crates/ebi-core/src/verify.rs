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
    fn from_rect([left, top, right, bottom]: [f64; 4]) -> Self {
        Self::new([left, top], [right, bottom])
    }
    pub fn union(self, other: Self) -> Self {
        Self::new(
            std::array::from_fn(|axis| self.min.values[axis].min(other.min.values[axis])),
            std::array::from_fn(|axis| self.max.values[axis].max(other.max.values[axis])),
        )
    }
    fn intersection(self, other: Self) -> Self {
        Self::new(
            std::array::from_fn(|axis| self.min.values[axis].max(other.min.values[axis])),
            std::array::from_fn(|axis| self.max.values[axis].min(other.max.values[axis])),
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
    Some(match relation {
        Relation::Above => calc("+", a.max.values[1], gap).ok()? <= b.min.values[1],
        Relation::Below => a.min.values[1] >= calc("+", b.max.values[1], gap).ok()?,
        Relation::LeftOf => calc("+", a.max.values[0], gap).ok()? <= b.min.values[0],
        Relation::RightOf => a.min.values[0] >= calc("+", b.max.values[0], gap).ok()?,
        Relation::Contains => inside(b, a),
        Relation::InsideCanvas => inside(a, b),
        Relation::Overlaps => {
            a.min.values[0] < b.max.values[0]
                && a.max.values[0] > b.min.values[0]
                && a.min.values[1] < b.max.values[1]
                && a.max.values[1] > b.min.values[1]
        }
        Relation::Disjoint => {
            a.max.values[0] <= b.min.values[0]
                || b.max.values[0] <= a.min.values[0]
                || a.max.values[1] <= b.min.values[1]
                || b.max.values[1] <= a.min.values[1]
        }
        Relation::Touches => {
            !test(Relation::Overlaps, a, b, gap)?
                && (a.max.values[0] == b.min.values[0]
                    || b.max.values[0] == a.min.values[0]
                    || a.max.values[1] == b.min.values[1]
                    || b.max.values[1] == a.min.values[1])
                && a.min.values[0] <= b.max.values[0]
                && a.max.values[0] >= b.min.values[0]
                && a.min.values[1] <= b.max.values[1]
                && a.max.values[1] >= b.min.values[1]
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
    let result = |evidence, message: String, time| Verification {
        evidence,
        message,
        time,
    };
    let mut sample = |element: &Element, time: Fraction| -> Result<Bounds, String> {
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
            time,
            &mut native,
        )?;
        let (width, height) = animation.logical_size();
        crate::layout::resolve(&mut sampled, to_f64(width)?, to_f64(height)?)?;
        bounds(&sampled)
    };
    let target = predicate
        .right
        .as_ref()
        .map(|v| format!("'{}'", v.id))
        .unwrap_or_else(|| "the canvas".into());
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
                let (width, height) = animation.logical_size();
                Bounds::new([0., 0.], [to_f64(width)?, to_f64(height)?])
            }
        };
        Ok((a, b))
    };
    if !predicate.continuous {
        return match at(time) {
            Ok((a, b)) => match test(predicate.relation, a, b, gap) {
                None => result(
                    Evidence::Unknown,
                    format!("{describe}; relationship arithmetic overflow"),
                    Some(time),
                ),
                Some(ok) => result(
                    if ok {
                        Evidence::Proved
                    } else {
                        Evidence::Refuted
                    },
                    format!(
                        "{describe}; found left={a:?}, right={b:?} at {time}s. Adjust positions, sizes, or assertion timing."
                    ),
                    Some(time),
                ),
            },
            Err(e) => result(
                Evidence::Unknown,
                format!("{describe}; cannot verify: {e}"),
                Some(time),
            ),
        };
    }
    let targets = || std::iter::once(&predicate.left).chain(predicate.right.iter());
    if animation.reactive.has_bindings()
        || !animation.list_views.is_empty()
        || targets().any(|element| {
            animation
                .code_views
                .get(&element.id)
                .is_some_and(|state| !state.events.is_empty())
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
        let mut ids = Vec::new();
        element.ids(&mut ids);
        if ids.iter().any(|id| {
            animation.tracks.get(id).is_some_and(|v| {
                v.contains_key(&Property::Rotation)
                    || v.contains_key(&Property::Scale)
                    || v.contains_key(&Property::StretchX)
                    || v.get(&Property::Position).is_some_and(|tracks| {
                        tracks.iter().any(|track| {
                            track.curve.is_some()
                                || matches!(
                                    track.easing,
                                    crate::Easing::Overshoot
                                        | crate::Easing::SpringBouncy
                                        | crate::Easing::Interpolation(_)
                                )
                        })
                    })
            })
        }) {
            return result(
                Evidence::Unknown,
                format!(
                    "{describe}; continuous proof supports bounded translations with fixed scale/rotation. Use explicit frame checks for this motion."
                ),
                None,
            );
        }
    }
    let mut times = vec![Fraction::from(0), animation.duration];
    for element in targets() {
        if let Some(tracks) = animation
            .tracks
            .get(&element.id)
            .and_then(|v| v.get(&Property::Position))
        {
            for track in tracks {
                times.extend([track.start, track.end]);
            }
        }
    }
    times.sort();
    times.dedup();
    let mut samples = vec![];
    for t in times {
        match at(t) {
            Ok((a, b)) => match test(predicate.relation, a, b, gap) {
                None => {
                    return result(
                        Evidence::Unknown,
                        format!("{describe}; relationship arithmetic overflow"),
                        Some(t),
                    );
                }
                Some(false) => {
                    return result(
                        Evidence::Refuted,
                        format!("{describe}; counterexample at {t}s: left={a:?}, right={b:?}"),
                        Some(t),
                    );
                }
                Some(true) => samples.push((a, b)),
            },
            Err(e) => return result(Evidence::Unknown, format!("{describe}; {e}"), Some(t)),
        }
    }
    for pair in samples.windows(2) {
        let ((a, b), (c, d)) = (pair[0], pair[1]);
        let proved = match predicate.relation {
            Relation::InsideCanvas => Some(inside(a.union(c), b.intersection(d))),
            Relation::Contains => Some(inside(b.union(d), a.intersection(c))),
            Relation::Overlaps => {
                test(Relation::Overlaps, a.intersection(c), b.intersection(d), gap)
            }
            Relation::Touches => Some(a == c && b == d),
            relation => test(relation, a.union(c), b.union(d), gap),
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
    if element.horizontal.scale != Fraction::from(1) {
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
            Geometry::Box { .. } | Geometry::Path { .. }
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
            let hw = calc("/", to_f64(*width)?, 2.0)?;
            let hh = calc("/", to_f64(*height)?, 2.0)?;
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
            let dimension = |number: Option<crate::Number>| -> Result<f64, String> {
                let number = number
                    .filter(|n| n.unit == crate::Unit::Length)
                    .ok_or("Box bounds require resolved layout dimensions")?;
                to_f64(number.value)
            };
            let initial = Bounds::new(
                [0., 0.],
                [
                    dimension(element.layout.width)?,
                    dimension(element.layout.height)?,
                ],
            );
            children
                .iter()
                .try_fold(initial, |acc, child| Ok::<_, String>(acc.union(bounds(child)?)))?
        }
        Geometry::Code { pending: true, .. } => {
            return Err("code layout is unresolved; native layout must resolve the sampled source/styles before computing visual bounds".into());
        }
        Geometry::Code { children, .. } => Bounds::enclosing(
            children
                .iter()
                .map(bounds)
                .collect::<Result<Vec<_>, _>>()?,
        )
        .ok_or("empty group")?,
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
        .map(|stroke| to_f64(stroke.width))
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
    inner.min.values[0] >= outer.min.values[0]
        && inner.min.values[1] >= outer.min.values[1]
        && inner.max.values[0] <= outer.max.values[0]
        && inner.max.values[1] <= outer.max.values[1]
}
