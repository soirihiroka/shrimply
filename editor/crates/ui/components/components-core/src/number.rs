use std::str::FromStr;

use panko_core::{
    FRACTION_ZERO, Fraction, fraction_as_f64, fraction_from_f64, fraction_from_integer,
    fraction_is_finite,
};

pub const PICKER_COLUMN_WIDTH: i32 = 12;
const DEFAULT_DRAG_PIXELS: f64 = 3.0;
const DRAG_THRESHOLD_PIXELS: f64 = 2.0;
const MAX_DRAG_STEPS: f64 = 1_000_000.0;
const DEFAULT_MINIMUM: i64 = -1_000_000;
const DEFAULT_MAXIMUM: i64 = 1_000_000;

#[derive(Clone, Copy, Debug)]
pub struct NumberDrag {
    start: Fraction,
    accumulated_x: f64,
    moved: bool,
}

impl NumberDrag {
    pub fn begin(start: Fraction) -> Self {
        Self {
            start,
            accumulated_x: 0.0,
            moved: false,
        }
    }

    pub fn update_absolute(&mut self, offset_x: f64) -> bool {
        self.accumulated_x = offset_x;
        self.moved |= self.accumulated_x.abs() >= DRAG_THRESHOLD_PIXELS;
        self.moved
    }

    pub fn update_relative(&mut self, delta_x: f64) -> bool {
        self.update_absolute(self.accumulated_x + delta_x)
    }

    pub fn value(&self, config: &NumberConfig) -> Fraction {
        let steps = (self.accumulated_x / config.drag_pixels)
            .round()
            .clamp(-MAX_DRAG_STEPS, MAX_DRAG_STEPS) as i64;
        accepted_value(
            config,
            self.start + config.drag_step * fraction_from_integer(steps),
        )
    }

    pub fn moved(&self) -> bool {
        self.moved
    }
}

#[derive(Clone, Copy)]
pub struct NumberConfig {
    pub minimum: Fraction,
    pub maximum: Fraction,
    pub drag_step: Fraction,
    pub drag_pixels: f64,
    pub digits: usize,
    pub fallback: Fraction,
}

impl NumberConfig {
    pub fn new(value: Fraction) -> Self {
        Self {
            minimum: fraction_from_integer(DEFAULT_MINIMUM),
            maximum: fraction_from_integer(DEFAULT_MAXIMUM),
            drag_step: fraction_from_integer(1),
            drag_pixels: DEFAULT_DRAG_PIXELS,
            digits: 2,
            fallback: finite_or(value, FRACTION_ZERO),
        }
    }
}

fn finite_or(value: Fraction, fallback: Fraction) -> Fraction {
    if fraction_is_finite(value) {
        value
    } else {
        fallback
    }
}

pub fn accepted_value(config: &NumberConfig, value: Fraction) -> Fraction {
    let value = clamped_value(
        finite_or(value, config.fallback),
        config.minimum,
        config.maximum,
    );
    let value = parse_fraction(&format_value(config, value)).unwrap_or(value);
    clamped_value(value, config.minimum, config.maximum)
}

pub fn clamped_value(value: Fraction, minimum: Fraction, maximum: Fraction) -> Fraction {
    let value = finite_or(value, FRACTION_ZERO);
    value.clamp(minimum.min(maximum), minimum.max(maximum))
}

pub fn format_value(config: &NumberConfig, value: Fraction) -> String {
    let value = fraction_as_f64(value);
    let value = if value.abs() < 10.0_f64.powi(-(config.digits as i32)) / 2.0 {
        0.0
    } else {
        value
    };
    format!("{:.*}", config.digits, value)
}

pub fn parse_fraction(value: &str) -> Option<Fraction> {
    Fraction::from_str(value)
        .ok()
        .filter(|value| fraction_is_finite(*value))
}

pub fn pair_ratio(first: Fraction, second: Fraction) -> Fraction {
    if second == FRACTION_ZERO {
        fraction_from_integer(1)
    } else {
        first / second
    }
}

pub fn locked_pair(axis: usize, value: Fraction, ratio: Fraction) -> [Fraction; 2] {
    match axis {
        0 => [
            value,
            if ratio == FRACTION_ZERO {
                value
            } else {
                value / ratio
            },
        ],
        1 => [value * ratio, value],
        _ => [value; 2],
    }
}

pub fn triple_ratios(values: [Fraction; 3]) -> [Fraction; 2] {
    if values[0] == FRACTION_ZERO {
        [fraction_from_integer(1); 2]
    } else {
        [values[1] / values[0], values[2] / values[0]]
    }
}

pub fn locked_triple(axis: usize, value: Fraction, ratios: [Fraction; 2]) -> [Fraction; 3] {
    let first = match axis {
        1 if ratios[0] != FRACTION_ZERO => value / ratios[0],
        2 if ratios[1] != FRACTION_ZERO => value / ratios[1],
        _ => value,
    };
    [first, first * ratios[0], first * ratios[1]]
}

pub fn from_f64(value: f64) -> Fraction {
    fraction_from_f64(value)
}
