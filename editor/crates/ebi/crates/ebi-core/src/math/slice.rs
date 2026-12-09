//! Normalize half-open slice bounds before sharing or gathering collection values.
use crate::{Number, Unit};
use std::ops::Range;

pub fn integer(number: Number) -> Option<i128> {
    if number.unit != Unit::Number {
        return None;
    }
    super::integer_i128(number.value)
}

#[derive(Clone, Copy)]
pub struct Slice {
    first: usize,
    count: usize,
    step: i128,
}

impl Slice {
    pub fn new(length: usize, [start, end, step]: [Option<i128>; 3]) -> Result<Self, &'static str> {
        let step = step.unwrap_or(1);
        if step == 0 {
            return Err("slice step must be nonzero");
        }
        let length = length as i128;
        let (low, high) = if step > 0 {
            (0, length)
        } else {
            (-1, length - 1)
        };
        let bound = |value: i128| {
            let offset = if value < 0 { length + value } else { value };
            offset.clamp(low, high)
        };
        let (default_start, default_end) = if step > 0 { (low, high) } else { (high, low) };
        let start = start.map_or(default_start, bound);
        let end = end.map_or(default_end, bound);
        let distance = if step > 0 { end - start } else { start - end };
        let count = (distance.max(0) as u128).div_ceil(step.unsigned_abs()) as usize;
        Ok(Self {
            first: start.max(0) as usize,
            count,
            step,
        })
    }

    pub fn count(self) -> usize {
        self.count
    }

    pub fn contiguous(self) -> Option<Range<usize>> {
        (self.step == 1 || self.count <= 1).then(|| self.first..self.first + self.count)
    }

    pub fn indices(self) -> impl Iterator<Item = usize> {
        (0..self.count)
            .map(move |offset| (self.first as i128 + offset as i128 * self.step) as usize)
    }
}
