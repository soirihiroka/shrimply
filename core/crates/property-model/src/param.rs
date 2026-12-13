use serde::{Deserialize, Serialize};

use crate::{Color, timeline_value::TimelineValue};

/// Numeric range & formatting metadata shared by audio, visual, 3D, and dynamic server parameters.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumberRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub digits: i32,
    pub unit: &'static str,
}

impl NumberRange {
    pub const UNBOUNDED_MIN: f64 = -1_000_000.0;
    pub const UNBOUNDED_MAX: f64 = 1_000_000.0;

    pub const UNIT: Self = Self::new(0.0, 1.0, 0.01, 2, "");
    pub const UNIT_X: Self = Self { unit: "x", ..Self::UNIT };
    pub const SIGNED_UNIT: Self = Self { min: -1.0, ..Self::UNIT };
    pub const PX_INT: Self = Self::new(Self::UNBOUNDED_MIN, Self::UNBOUNDED_MAX, 1.0, 0, "px");
    pub const PX_F32: Self = Self::new(Self::UNBOUNDED_MIN, Self::UNBOUNDED_MAX, 0.01, 2, "px");
    pub const DEG: Self = Self::new(Self::UNBOUNDED_MIN, Self::UNBOUNDED_MAX, 1.0, 2, "deg");
    pub const DEG_SYM: Self = Self { unit: "°", ..Self::DEG };
    pub const POS_3D: Self = Self::new(Self::UNBOUNDED_MIN, Self::UNBOUNDED_MAX, 0.1, 2, "");

    pub const fn new(min: f64, max: f64, step: f64, digits: i32, unit: &'static str) -> Self {
        Self {
            min,
            max,
            step,
            digits,
            unit,
        }
    }

    pub const fn range(min: f64, max: f64, unit: &'static str) -> Self {
        Self::new(min, max, 0.01, 2, unit)
    }

    pub const fn int_range(min: f64, max: f64, unit: &'static str) -> Self {
        Self::new(min, max, 1.0, 0, unit)
    }
}

/// Unified declarative parameter descriptor shared across audio, visual, 3D, and compute modifiers.
#[derive(Clone)]
pub enum Param<'a> {
    Scalar {
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<f32>,
        range: NumberRange,
        integer: bool,
        rotating: bool,
    },
    Vec2 {
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<panko::Vec2>,
        range: NumberRange,
        lock: bool,
    },
    Vec3 {
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<panko::Vec3>,
        range: NumberRange,
        rotating: bool,
    },
    Color {
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<Color<u8>>,
    },
    Boolean {
        field: &'static str,
        label: &'static str,
        value: bool,
        commit: &'static str,
    },
    Selector {
        field: &'static str,
        label: &'static str,
        value: &'static str,
        options: &'static [(&'static str, &'static str)],
        commit: &'static str,
    },
    Number {
        field: &'static str,
        label: &'static str,
        value: f64,
        range: NumberRange,
    },
    Resource {
        field: &'static str,
        label: &'static str,
        kind: &'static str,
        value: &'a str,
    },
}

impl<'a> Param<'a> {
    pub const fn scalar(
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<f32>,
        range: NumberRange,
    ) -> Self {
        Self::Scalar {
            field,
            label,
            value,
            range,
            integer: false,
            rotating: false,
        }
    }

    pub const fn int_scalar(
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<f32>,
        range: NumberRange,
    ) -> Self {
        Self::Scalar {
            field,
            label,
            value,
            range,
            integer: true,
            rotating: false,
        }
    }

    pub const fn angle(
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<f32>,
        range: NumberRange,
    ) -> Self {
        Self::Scalar {
            field,
            label,
            value,
            range,
            integer: false,
            rotating: true,
        }
    }

    pub const fn vec2(
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<panko::Vec2>,
        range: NumberRange,
        lock: bool,
    ) -> Self {
        Self::Vec2 {
            field,
            label,
            value,
            range,
            lock,
        }
    }

    pub const fn vec3(
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<panko::Vec3>,
        range: NumberRange,
        rotating: bool,
    ) -> Self {
        Self::Vec3 {
            field,
            label,
            value,
            range,
            rotating,
        }
    }

    pub const fn color(
        field: &'static str,
        label: &'static str,
        value: &'a TimelineValue<Color<u8>>,
    ) -> Self {
        Self::Color {
            field,
            label,
            value,
        }
    }

    pub const fn boolean(
        field: &'static str,
        label: &'static str,
        value: bool,
        commit: &'static str,
    ) -> Self {
        Self::Boolean {
            field,
            label,
            value,
            commit,
        }
    }

    pub const fn selector(
        field: &'static str,
        label: &'static str,
        value: &'static str,
        options: &'static [(&'static str, &'static str)],
        commit: &'static str,
    ) -> Self {
        Self::Selector {
            field,
            label,
            value,
            options,
            commit,
        }
    }

    pub const fn number(
        field: &'static str,
        label: &'static str,
        value: f64,
        range: NumberRange,
    ) -> Self {
        Self::Number {
            field,
            label,
            value,
            range,
        }
    }
}
