// Ported from perfect-freehand, Copyright (c) 2021 Stephen Ruiz Ltd.
// SPDX-License-Identifier: MIT

//! Pressure-sensitive freehand stroke geometry.
//!
//! This is a Rust port of perfect-freehand's computational API. It deliberately
//! produces points rather than SVG or other rendered output.

use std::borrow::Cow;
use std::convert::identity;
use std::f32::consts::PI;

use panko::Vec2;

pub type Easing = fn(f32) -> f32;

const FIXED_PI: f32 = PI + 0.0001;

/// One raw input sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputPoint {
    pub point: Vec2,
    /// `None`, negative, and NaN pressures use perfect-freehand's defaults.
    pub pressure: Option<f32>,
}

/// A streamline-adjusted point returned by [`get_stroke_points`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokePoint {
    pub point: Vec2,
    pub pressure: f32,
    pub distance: f32,
    pub vector: Vec2,
    pub running_length: f32,
}

/// A start or end taper distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Taper {
    /// Do not taper this end.
    #[default]
    None,
    /// Taper over the larger of the stroke size and total stroke length.
    Full,
    /// Taper over an exact distance.
    Distance(f32),
}

/// Cap and taper behavior for one end of a stroke.
#[derive(Clone, Copy, Debug)]
pub struct StrokeEndOptions {
    pub cap: bool,
    pub taper: Taper,
    pub easing: Easing,
}

impl StrokeEndOptions {
    pub fn start() -> Self {
        Self {
            cap: true,
            taper: Taper::None,
            easing: ease_out_quad,
        }
    }

    pub fn end() -> Self {
        Self {
            cap: true,
            taper: Taper::None,
            easing: ease_out_cubic,
        }
    }
}

/// Options shared by stroke generation operations.
#[derive(Clone, Copy, Debug)]
pub struct StrokeOptions {
    /// Base stroke diameter.
    pub size: f32,
    pub thinning: f32,
    pub smoothing: f32,
    pub streamline: f32,
    pub easing: Easing,
    pub simulate_pressure: bool,
    pub start: StrokeEndOptions,
    pub end: StrokeEndOptions,
    /// Whether the input represents a completed stroke.
    pub last: bool,
}

impl Default for StrokeOptions {
    fn default() -> Self {
        Self {
            size: 16.0,
            thinning: 0.5,
            smoothing: 0.5,
            streamline: 0.5,
            easing: identity,
            simulate_pressure: true,
            start: StrokeEndOptions::start(),
            end: StrokeEndOptions::end(),
            last: false,
        }
    }
}

/// Streamline raw samples and calculate their stroke metadata.
pub fn get_stroke_points(points: &[InputPoint], options: &StrokeOptions) -> Vec<StrokePoint> {
    if points.is_empty() {
        return Vec::new();
    }

    let interpolation = 0.15 + (1.0 - options.streamline) * 0.85;
    // Extra samples only prevent tapered two-point strokes from becoming dashes.
    let samples: Cow<'_, [InputPoint]> = if points.len() == 2
        && (!matches!(options.start.taper, Taper::None)
            || !matches!(options.end.taper, Taper::None))
    {
        let (first, last) = (points[0].point, points[1].point);
        let pressures = valid_pressure(points[0].pressure).zip(valid_pressure(points[1].pressure));
        let mut expanded = Vec::with_capacity(5);
        expanded.push(points[0]);
        for index in 1..5 {
            let amount = index as f32 / 4.0;
            expanded.push(InputPoint {
                point: first.lerp(last, amount),
                pressure: pressures.map(|(a, b)| a + (b - a) * amount),
            });
        }
        Cow::Owned(expanded)
    } else if points.len() == 1 {
        Cow::Owned(vec![
            points[0],
            InputPoint {
                point: points[0].point + Vec2::ONE,
                pressure: points[0].pressure,
            },
        ])
    } else {
        Cow::Borrowed(points)
    };

    let mut stroke_points = Vec::with_capacity(samples.len());
    stroke_points.push(StrokePoint {
        point: samples[0].point,
        pressure: valid_pressure(samples[0].pressure).unwrap_or(0.25),
        vector: Vec2::ONE,
        distance: 0.0,
        running_length: 0.0,
    });
    let mut has_reached_minimum_length = false;
    let mut running_length = 0.0;
    let max = samples.len() - 1;

    for (index, sample) in samples.iter().enumerate().skip(1) {
        let previous = *stroke_points.last().expect("stroke starts with one point");
        let point = if options.last && index == max {
            sample.point
        } else {
            previous.point.lerp(sample.point, interpolation)
        };
        if previous.point == point {
            continue;
        }

        let distance = point.distance(previous.point);
        running_length += distance;
        if index < max && !has_reached_minimum_length {
            if running_length < options.size {
                continue;
            }
            has_reached_minimum_length = true;
        }

        stroke_points.push(StrokePoint {
            point,
            pressure: valid_pressure(sample.pressure).unwrap_or(0.5),
            vector: (previous.point - point).normalize(),
            distance,
            running_length,
        });
    }

    stroke_points[0].vector = stroke_points.get(1).map_or(Vec2::ZERO, |p| p.vector);
    stroke_points
}

/// Expand streamline-adjusted points into a stroke outline polygon.
pub fn get_stroke_outline_points(points: &[StrokePoint], options: &StrokeOptions) -> Vec<Vec2> {
    if points.is_empty() || options.size <= 0.0 {
        return Vec::new();
    }

    let last_stroke = points.last().expect("stroke is nonempty");
    let total_length = last_stroke.running_length;
    let taper_start = taper_distance(options.start.taper, options.size, total_length);
    let taper_end = taper_distance(options.end.taper, options.size, total_length);
    let min_distance = (options.size * options.smoothing).powi(2);
    let mut left_points = Vec::with_capacity(points.len() * 2 + 48);
    let mut right_points = Vec::with_capacity(points.len());
    let mut previous_pressure = initial_pressure(points, options.simulate_pressure, options.size);
    let mut radius = stroke_radius(
        options.size,
        options.thinning,
        last_stroke.pressure,
        options.easing,
    );
    let mut first_radius = None;
    let mut previous_vector = points[0].vector;
    let mut previous_left_point = points[0].point;
    let mut previous_right_point = previous_left_point;
    let mut previous_point_was_sharp = false;

    for (index, stroke_point) in points.iter().enumerate() {
        let mut pressure = stroke_point.pressure;
        let is_last_point = index == points.len() - 1;
        if !is_last_point && total_length - stroke_point.running_length < 3.0 {
            continue;
        }

        if options.thinning != 0.0 {
            if options.simulate_pressure {
                pressure =
                    simulate_pressure(previous_pressure, stroke_point.distance, options.size);
            }
            radius = stroke_radius(options.size, options.thinning, pressure, options.easing);
        } else {
            radius = options.size / 2.0;
        }
        first_radius.get_or_insert(radius);

        let taper_start_strength = if stroke_point.running_length < taper_start {
            (options.start.easing)(stroke_point.running_length / taper_start)
        } else {
            1.0
        };
        let taper_end_strength = if total_length - stroke_point.running_length < taper_end {
            (options.end.easing)((total_length - stroke_point.running_length) / taper_end)
        } else {
            1.0
        };
        radius = js_max(
            0.01,
            radius * js_min(taper_start_strength, taper_end_strength),
        );

        let next_vector = if is_last_point {
            stroke_point.vector
        } else {
            points[index + 1].vector
        };
        let next_dot = if is_last_point {
            1.0
        } else {
            stroke_point.vector.dot(next_vector)
        };
        let point_is_sharp =
            stroke_point.vector.dot(previous_vector) < 0.0 && !previous_point_was_sharp;
        let next_point_is_sharp = next_dot < 0.0;

        if point_is_sharp || next_point_is_sharp {
            let offset = -previous_vector.perp() * radius;
            push_arc(
                &mut left_points,
                stroke_point.point,
                -offset,
                FIXED_PI,
                13,
                true,
            );
            push_arc(
                &mut right_points,
                stroke_point.point,
                offset,
                -FIXED_PI,
                13,
                true,
            );
            previous_left_point = *left_points.last().unwrap();
            previous_right_point = *right_points.last().unwrap();
            if next_point_is_sharp {
                previous_point_was_sharp = true;
            }
            continue;
        }

        previous_point_was_sharp = false;
        if is_last_point {
            let offset = -stroke_point.vector.perp() * radius;
            left_points.push(stroke_point.point - offset);
            right_points.push(stroke_point.point + offset);
            continue;
        }

        let offset = -next_vector.lerp(stroke_point.vector, next_dot).perp() * radius;
        let left = stroke_point.point - offset;
        if index <= 1 || previous_left_point.distance_squared(left) > min_distance {
            left_points.push(left);
            previous_left_point = left;
        }
        let right = stroke_point.point + offset;
        if index <= 1 || previous_right_point.distance_squared(right) > min_distance {
            right_points.push(right);
            previous_right_point = right;
        }

        previous_pressure = pressure;
        previous_vector = stroke_point.vector;
    }

    let first_point = points[0].point;
    if points.len() == 1 && ((!js_truthy(taper_start) && !js_truthy(taper_end)) || options.last) {
        let dot_radius = first_radius.filter(|r| js_truthy(*r)).unwrap_or(radius);
        let mut dot = Vec::with_capacity(13);
        push_arc(
            &mut dot,
            first_point,
            Vec2::new(1.0, -1.0).normalize() * dot_radius,
            FIXED_PI * 2.0,
            13,
            false,
        );
        return dot;
    }

    if points.len() > 1 {
        let last_point = last_stroke.point;
        let direction = last_stroke.vector.perp();
        if js_truthy(taper_end) {
            left_points.push(last_point);
        } else if options.end.cap {
            push_arc(
                &mut left_points,
                last_point,
                direction * radius,
                FIXED_PI * 3.0,
                29,
                false,
            );
        } else {
            left_points.extend([
                last_point + direction * radius,
                last_point + direction * (radius * 0.99),
                last_point - direction * (radius * 0.99),
                last_point - direction * radius,
            ]);
        }

        let first_left = left_points[0];
        let first_right = right_points[0];
        left_points.extend(right_points.into_iter().rev());

        if !js_truthy(taper_start) {
            if options.start.cap {
                push_arc(
                    &mut left_points,
                    first_point,
                    first_right - first_point,
                    FIXED_PI,
                    13,
                    false,
                );
            } else {
                let corners = first_left - first_right;
                let (inner, outer) = (corners * 0.5, corners * 0.51);
                left_points.extend([
                    first_point - inner,
                    first_point - outer,
                    first_point + outer,
                    first_point + inner,
                ]);
            }
        }
    } else {
        left_points.extend(right_points.into_iter().rev());
    }

    left_points
}

fn push_arc(
    out: &mut Vec<Vec2>,
    center: Vec2,
    mut radius: Vec2,
    angle: f32,
    steps: u32,
    include_start: bool,
) {
    let step = Vec2::from_angle(angle / steps as f32);
    if include_start {
        out.push(center + radius);
    }
    for _ in 0..steps {
        radius = radius.rotate(step);
        out.push(center + radius);
    }
}

fn ease_out_quad(value: f32) -> f32 {
    value * (2.0 - value)
}

fn ease_out_cubic(value: f32) -> f32 {
    let value = value - 1.0;
    value * value * value + 1.0
}

fn valid_pressure(pressure: Option<f32>) -> Option<f32> {
    pressure.filter(|p| !p.is_nan() && *p >= 0.0)
}

fn js_truthy(value: f32) -> bool {
    value != 0.0 && !value.is_nan()
}

fn js_min(left: f32, right: f32) -> f32 {
    if left.is_nan() || right.is_nan() {
        f32::NAN
    } else {
        left.min(right)
    }
}

fn js_max(left: f32, right: f32) -> f32 {
    if left.is_nan() || right.is_nan() {
        f32::NAN
    } else {
        left.max(right)
    }
}

fn taper_distance(taper: Taper, size: f32, total_length: f32) -> f32 {
    match taper {
        Taper::None => 0.0,
        Taper::Full => js_max(size, total_length),
        Taper::Distance(distance) => distance,
    }
}

fn initial_pressure(points: &[StrokePoint], simulate: bool, size: f32) -> f32 {
    points
        .iter()
        .take(10)
        .fold(points[0].pressure, |acc, point| {
            let pressure = if simulate {
                simulate_pressure(acc, point.distance, size)
            } else {
                point.pressure
            };
            (acc + pressure) / 2.0
        })
}

fn simulate_pressure(previous_pressure: f32, distance: f32, size: f32) -> f32 {
    let speed = js_min(1.0, distance / size);
    let rate = js_min(1.0, 1.0 - speed);
    js_min(
        1.0,
        previous_pressure + (rate - previous_pressure) * (speed * 0.275),
    )
}

fn stroke_radius(size: f32, thinning: f32, pressure: f32, easing: Easing) -> f32 {
    size * easing(0.5 - thinning * (0.5 - pressure))
}
