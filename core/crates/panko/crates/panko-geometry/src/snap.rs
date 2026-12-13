use std::ops::BitOr;

use panko::{Mat3, Vec2};

use crate::Rect;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapAxis {
    X,
    Y,
}

impl SnapAxis {
    fn perp(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }

    fn component(self, v: Vec2) -> f32 {
        match self {
            Self::X => v.x,
            Self::Y => v.y,
        }
    }

    fn range(self, rect: Rect) -> (f32, f32) {
        (self.component(rect.min), self.component(rect.max))
    }

    fn center(self, rect: Rect) -> f32 {
        let (min, max) = self.range(rect);
        midpoint(min, max)
    }

    fn values(self, rect: Rect) -> [f32; 3] {
        let (min, max) = self.range(rect);
        [min, midpoint(min, max), max]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AxisFeature {
    Minimum,
    Center,
    Maximum,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AxisFeatures(u8);

impl AxisFeatures {
    pub const NONE: Self = Self(0);
    pub const MINIMUM: Self = Self(1 << AxisFeature::Minimum as u8);
    pub const CENTER: Self = Self(1 << AxisFeature::Center as u8);
    pub const MAXIMUM: Self = Self(1 << AxisFeature::Maximum as u8);
    pub const ALL: Self = Self(Self::MINIMUM.0 | Self::CENTER.0 | Self::MAXIMUM.0);

    pub const fn contains(self, feature: AxisFeature) -> bool {
        self.0 & (1 << feature as u8) != 0
    }
}

impl BitOr for AxisFeatures {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisGap {
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisSnapKind {
    Align,
    EqualGap {
        first: AxisGap,
        second: AxisGap,
        cross: f32,
    },
    Mirror {
        center: f32,
        peer: f32,
        cross: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisTarget {
    pub value: f32,
    pub priority: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisSnap {
    pub delta: f32,
    pub source: f32,
    pub target: f32,
    pub feature: AxisFeature,
    pub kind: AxisSnapKind,
    pub priority: u8,
}

#[derive(Clone, Copy, Default)]
pub struct Snap2d {
    pub x: Option<AxisSnap>,
    pub y: Option<AxisSnap>,
}

impl Snap2d {
    pub fn delta(self) -> Vec2 {
        Vec2::new(
            self.x.map_or(0.0, |snap| snap.delta),
            self.y.map_or(0.0, |snap| snap.delta),
        )
    }
}

pub fn transformed_rect_lines(matrix: Mat3, bounds: Rect) -> ([f32; 3], [f32; 3]) {
    let bounds = transformed_rect(matrix, bounds);
    (SnapAxis::X.values(bounds), SnapAxis::Y.values(bounds))
}

pub fn transformed_rect(matrix: Mat3, bounds: Rect) -> Rect {
    let corners = [
        bounds.min,
        Vec2::new(bounds.max.x, bounds.min.y),
        bounds.max,
        Vec2::new(bounds.min.x, bounds.max.y),
    ]
    .map(|point| matrix.transform_point2(point));
    let (min, max) = corners[1..]
        .iter()
        .fold((corners[0], corners[0]), |(min, max), &c| {
            (min.min(c), max.max(c))
        });
    Rect::from_min_max(min, max)
}

pub fn nearest_rect_axis_snap(
    source: Rect,
    peers: &[Rect],
    explicit: &[AxisTarget],
    canvas_size: Vec2,
    axis: SnapAxis,
    allowed_features: AxisFeatures,
    radius: f32,
) -> Option<AxisSnap> {
    const RECT_PRIORITY: u8 = 2;
    const GAP_PRIORITY: u8 = 3;
    const MIRROR_PRIORITY: u8 = 4;

    if !rect_is_valid(source) || !radius.is_finite() || radius < 0.0 {
        return None;
    }

    let mut nearest = None;
    let source_values = axis.values(source);
    let (source_min, source_max) = axis.range(source);
    let source_center = source_values[1];

    for target in explicit.iter().filter(|target| target.value.is_finite()) {
        consider_align(
            &mut nearest,
            source_values,
            target.value,
            target.priority,
            allowed_features,
            radius,
        );
    }

    let eligible: Vec<_> = peers
        .iter()
        .copied()
        .filter(|&peer| rect_is_valid(peer) && intervals_near(source, peer, axis.perp(), radius))
        .collect();
    let extent = axis.component(canvas_size);
    for &peer in &eligible {
        for target in axis.values(peer) {
            consider_align(
                &mut nearest,
                source_values,
                target,
                RECT_PRIORITY,
                allowed_features,
                radius,
            );
        }
        if allowed_features.contains(AxisFeature::Center) && extent.is_finite() {
            let peer_center = axis.center(peer);
            let target = extent - peer_center;
            add_axis_snap(
                &mut nearest,
                AxisSnap {
                    delta: target - source_center,
                    source: source_center,
                    target,
                    feature: AxisFeature::Center,
                    kind: AxisSnapKind::Mirror {
                        center: extent * 0.5,
                        peer: peer_center,
                        cross: relationship_cross(source, &[peer], axis),
                    },
                    priority: MIRROR_PRIORITY,
                },
                radius,
            );
        }
    }

    let mut ordered = eligible;
    ordered.sort_by(|left, right| axis.range(*left).0.total_cmp(&axis.range(*right).0));
    for (before_index, &before) in ordered.iter().enumerate() {
        let (before_min, before_max) = axis.range(before);
        for (after_index, &after) in ordered.iter().enumerate().skip(before_index + 1) {
            if !intervals_near(before, after, axis.perp(), radius) {
                continue;
            }
            let (after_min, after_max) = axis.range(after);
            let gap = after_min - before_max;
            if !gap.is_finite() || gap <= 0.0 {
                continue;
            }
            let cross = relationship_cross(source, &[before, after], axis);
            let excluded = [before_index, after_index];
            if !gap_is_empty(&ordered, excluded, before_max, after_min, cross, axis) {
                continue;
            }
            let shared_gap = AxisGap {
                start: before_max,
                end: after_min,
            };
            for (feature, src, target, first, second, check_start, check_end) in [
                (
                    AxisFeature::Minimum,
                    source_min,
                    after_max + gap,
                    shared_gap,
                    AxisGap {
                        start: after_max,
                        end: after_max + gap,
                    },
                    after_max,
                    after_max + gap,
                ),
                (
                    AxisFeature::Maximum,
                    source_max,
                    before_min - gap,
                    AxisGap {
                        start: before_min - gap,
                        end: before_min,
                    },
                    shared_gap,
                    before_min - gap,
                    before_min,
                ),
            ] {
                if allowed_features.contains(feature)
                    && gap_is_empty(&ordered, excluded, check_start, check_end, cross, axis)
                {
                    add_axis_snap(
                        &mut nearest,
                        AxisSnap {
                            delta: target - src,
                            source: src,
                            target,
                            feature,
                            kind: AxisSnapKind::EqualGap {
                                first,
                                second,
                                cross,
                            },
                            priority: GAP_PRIORITY,
                        },
                        radius,
                    );
                }
            }

            let source_size = source_max - source_min;
            if allowed_features.contains(AxisFeature::Center)
                && source_size.is_finite()
                && gap >= source_size
            {
                let target = midpoint(before_max, after_min);
                let delta = target - source_center;
                add_axis_snap(
                    &mut nearest,
                    AxisSnap {
                        delta,
                        source: source_center,
                        target,
                        feature: AxisFeature::Center,
                        kind: AxisSnapKind::EqualGap {
                            first: AxisGap {
                                start: before_max,
                                end: source_min + delta,
                            },
                            second: AxisGap {
                                start: source_max + delta,
                                end: after_min,
                            },
                            cross,
                        },
                        priority: GAP_PRIORITY,
                    },
                    radius,
                );
            }
        }
    }
    nearest
}

pub fn nearest_2d_snap(
    x_sources: [f32; 3],
    y_sources: [f32; 3],
    x_targets: impl IntoIterator<Item = f32>,
    y_targets: impl IntoIterator<Item = f32>,
    radius: f32,
) -> Snap2d {
    let snap_axis = |sources: [f32; 3], targets: &mut dyn Iterator<Item = f32>| {
        if !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let mut nearest = None;
        for target in targets.filter(|target| target.is_finite()) {
            consider_align(&mut nearest, sources, target, 0, AxisFeatures::ALL, radius);
        }
        nearest
    };
    Snap2d {
        x: snap_axis(x_sources, &mut x_targets.into_iter()),
        y: snap_axis(y_sources, &mut y_targets.into_iter()),
    }
}

fn consider_align(
    nearest: &mut Option<AxisSnap>,
    sources: [f32; 3],
    target: f32,
    priority: u8,
    allowed: AxisFeatures,
    radius: f32,
) {
    for (feature, source) in [
        (AxisFeature::Minimum, sources[0]),
        (AxisFeature::Center, sources[1]),
        (AxisFeature::Maximum, sources[2]),
    ] {
        if allowed.contains(feature) {
            add_axis_snap(
                nearest,
                AxisSnap {
                    delta: target - source,
                    source,
                    target,
                    feature,
                    kind: AxisSnapKind::Align,
                    priority,
                },
                radius,
            );
        }
    }
}

fn add_axis_snap(nearest: &mut Option<AxisSnap>, candidate: AxisSnap, radius: f32) {
    let kind_finite = match candidate.kind {
        AxisSnapKind::Align => true,
        AxisSnapKind::EqualGap {
            first,
            second,
            cross,
        } => [first.start, first.end, second.start, second.end, cross]
            .into_iter()
            .all(f32::is_finite),
        AxisSnapKind::Mirror {
            center,
            peer,
            cross,
        } => [center, peer, cross].into_iter().all(f32::is_finite),
    };
    if !radius.is_finite()
        || radius < 0.0
        || !candidate.delta.is_finite()
        || !candidate.source.is_finite()
        || !candidate.target.is_finite()
        || !kind_finite
        || candidate.delta.abs() > radius
    {
        return;
    }
    let replace = nearest.is_none_or(|current| {
        candidate.delta.abs() < current.delta.abs()
            || (candidate.delta.abs() == current.delta.abs()
                && candidate.priority < current.priority)
    });
    if replace {
        *nearest = Some(candidate);
    }
}

fn rect_is_valid(rect: Rect) -> bool {
    rect.min.is_finite() && rect.max.is_finite() && rect.min.cmple(rect.max).all()
}

fn midpoint(left: f32, right: f32) -> f32 {
    left * 0.5 + right * 0.5
}

fn intervals_near(left: Rect, right: Rect, axis: SnapAxis, tolerance: f32) -> bool {
    let ((lmin, lmax), (rmin, rmax)) = (axis.range(left), axis.range(right));
    lmin <= rmax + tolerance && rmin <= lmax + tolerance
}

fn gap_is_empty(
    peers: &[Rect],
    excluded: [usize; 2],
    start: f32,
    end: f32,
    cross: f32,
    axis: SnapAxis,
) -> bool {
    if !start.is_finite() || !end.is_finite() || !cross.is_finite() || start >= end {
        return false;
    }
    let cross_axis = axis.perp();
    peers.iter().enumerate().all(|(index, &peer)| {
        let (pmin, pmax) = axis.range(peer);
        let (cmin, cmax) = cross_axis.range(peer);
        excluded.contains(&index) || pmax <= start || pmin >= end || cross < cmin || cross > cmax
    })
}

fn relationship_cross(source: Rect, peers: &[Rect], axis: SnapAxis) -> f32 {
    let cross = axis.perp();
    let (mut min, mut max) = cross.range(source);
    for &peer in peers {
        let (pmin, pmax) = cross.range(peer);
        min = min.max(pmin);
        max = max.min(pmax);
    }
    if min <= max {
        midpoint(min, max)
    } else {
        let weight = 1.0 / peers.len().max(1) as f32;
        let peer_center = peers
            .iter()
            .map(|&peer| cross.center(peer) * weight)
            .sum::<f32>();
        midpoint(cross.center(source), peer_center)
    }
}

pub fn nearest_angle_degrees(angle: f32, step: f32, radius: f32) -> Option<f32> {
    if !angle.is_finite() || !step.is_finite() || step <= 0.0 || !radius.is_finite() || radius < 0.0
    {
        return None;
    }
    let snapped = (angle / step).round() * step;
    ((angle - snapped).abs() <= radius).then_some(snapped)
}

pub fn rect_axis_feature(rect: Rect, axis: SnapAxis, feature: AxisFeature) -> f32 {
    let (min, max) = axis.range(rect);
    match feature {
        AxisFeature::Minimum => min,
        AxisFeature::Center => midpoint(min, max),
        AxisFeature::Maximum => max,
    }
}

pub fn resolve_axis_snap(mut snap: AxisSnap, rect: Rect, axis: SnapAxis) -> AxisSnap {
    snap.source = rect_axis_feature(rect, axis, snap.feature);
    snap.delta = snap.target - snap.source;
    if let AxisSnapKind::EqualGap { first, second, .. } = &mut snap.kind {
        match snap.feature {
            AxisFeature::Minimum => second.end = snap.source,
            AxisFeature::Center => (first.end, second.start) = axis.range(rect),
            AxisFeature::Maximum => first.start = snap.source,
        }
    }
    snap
}

pub fn solve_parameter_correction(
    derivatives: [Vec2; 2],
    residual: Vec2,
    active: [bool; 2],
) -> Vec2 {
    if !active[0] && !active[1] {
        return Vec2::ZERO;
    }
    if !active[0] || !active[1] {
        let index = usize::from(active[1]);
        let denominator = derivatives[index].length_squared();
        if denominator <= f32::EPSILON {
            return Vec2::ZERO;
        }
        let mut correction = Vec2::ZERO;
        correction[index] = residual.dot(derivatives[index]) / denominator;
        return correction;
    }

    let (a, b, c) = (
        derivatives[0].length_squared(),
        derivatives[0].dot(derivatives[1]),
        derivatives[1].length_squared(),
    );
    let right = Vec2::new(derivatives[0].dot(residual), derivatives[1].dot(residual));
    let determinant = a * c - b * b;
    if determinant.abs() > f32::EPSILON {
        return Vec2::new(c * right.x - b * right.y, a * right.y - b * right.x) / determinant;
    }

    let denominator = (derivatives[0] * right.x + derivatives[1] * right.y).length_squared();
    if denominator <= f32::EPSILON {
        Vec2::ZERO
    } else {
        right * (right.length_squared() / denominator)
    }
}
