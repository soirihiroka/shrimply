//! Decidable numeric type domains. Bounds use the same exact arithmetic as values.
use crate::{Fraction, Number, Unit};
use num_traits::{CheckedAdd, CheckedSub};
use serde::{Deserialize, Serialize};

type DisplayControls = ([Option<Fraction>; 2], Option<Fraction>, &'static str);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumericDomain {
    pub unit: Unit,
    pub integer: bool,
    pub lower: Option<(Fraction, bool)>,
    pub upper: Option<(Fraction, bool)>,
    // The interval constrains values. The step controls numeric editors.
    #[serde(default)]
    step: Option<Box<Fraction>>,
}

/// Use a floating-point editor only when its decimal display preserves the value.
pub fn editor_magnitude(value: Fraction) -> Option<f64> {
    let magnitude = super::to_f64(value).ok()?;
    (super::decimal(&magnitude.to_string()).ok()? == value).then_some(magnitude)
}

impl NumericDomain {
    pub fn all(unit: Unit, integer: bool) -> Self {
        Self {
            unit,
            integer,
            lower: None,
            upper: None,
            step: None,
        }
    }
    pub fn singleton(number: Number) -> Self {
        Self {
            unit: number.unit,
            integer: number.value.fract() == Fraction::from(0),
            lower: Some((number.value, true)),
            upper: Some((number.value, true)),
            step: None,
        }
    }
    pub fn is_singleton(&self) -> bool {
        matches!((self.lower,self.upper),(Some((lower,true)),Some((upper,true))) if lower==upper)
    }
    pub fn contains(&self, number: Number) -> bool {
        number.unit == self.unit
            && super::finite(&number.value)
            && (!self.integer || number.value.fract() == Fraction::from(0))
            && self.lower.is_none_or(|(bound, inclusive)| {
                number.value > bound || inclusive && number.value == bound
            })
            && self.upper.is_none_or(|(bound, inclusive)| {
                number.value < bound || inclusive && number.value == bound
            })
    }
    pub fn with_range(mut self, [min, max, step]: [Option<Number>; 3]) -> Result<Self, String> {
        if ![min, max, step]
            .into_iter()
            .flatten()
            .all(|number| number.unit == self.unit && super::finite(&number.value))
        {
            return Err(
                "numeric range arguments must be finite and use the annotated type's unit".into(),
            );
        }
        if min.zip(max).is_some_and(|(min, max)| min.value > max.value)
            || step.is_some_and(|step| step.value <= Fraction::from(0))
        {
            return Err("numeric ranges require min <= max and a positive step".into());
        }
        if min.is_some_and(|min| !self.contains(min))
            || max.is_some_and(|max| !self.contains(max))
            || self.integer && step.is_some_and(|step| step.value.fract() != Fraction::from(0))
        {
            return Err("numeric range bounds and step must fit the annotated type".into());
        }
        if let Some(min) = min {
            self.lower = Some((min.value, true));
        }
        if let Some(max) = max {
            self.upper = Some((max.value, true));
        }
        if let Some(step) = step {
            self.step = Some(Box::new(step.value));
        }
        Ok(self)
    }

    pub fn step(&self) -> Option<Fraction> {
        self.step.as_deref().copied()
    }

    pub fn display_range(&self) -> Option<([Fraction; 3], &'static str)> {
        let ([min, max], step, suffix) = self.display_controls()?;
        Some(([min?, max?, step?], suffix))
    }

    /// Convert inclusive editor bounds and step to the unit shown in the inspector.
    pub fn display_controls(&self) -> Option<DisplayControls> {
        let display = |value| {
            Number {
                unit: self.unit,
                value,
            }
            .display_parts()
            .ok()
        };
        let (_, suffix) = display(0.into())?;
        let step = self
            .step()
            .and_then(|step| display(step).map(|(step, _)| step));
        let bound = |bound: Option<(Fraction, bool)>| match bound {
            Some((value, true)) => display(value).map(|(value, _)| value),
            _ => None,
        };
        let bounds = [bound(self.lower), bound(self.upper)];
        (bounds.iter().any(Option::is_some) || step.is_some()).then_some((bounds, step, suffix))
    }

    pub fn constrained(self, operator: &str, number: Number) -> Result<Self, String> {
        if number.unit != self.unit || !super::finite(&number.value) {
            return Err(
                "numeric refinement bounds must be finite and use the annotated type's unit".into(),
            );
        }
        let mut constraint = Self::all(self.unit, false);
        match operator {
            "<" | "<=" => constraint.upper = Some((number.value, operator == "<=")),
            ">" | ">=" => constraint.lower = Some((number.value, operator == ">=")),
            "==" => {
                constraint.lower = Some((number.value, true));
                constraint.upper = constraint.lower;
            }
            _ => return Err("numeric refinements support <, <=, >, >= and ==".into()),
        }
        self.intersection(&constraint)
            .ok_or_else(|| "numeric refinement is empty; no value satisfies these bounds".into())
    }
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        if self.unit != other.unit {
            return None;
        }
        let mut result = Self {
            unit: self.unit,
            integer: self.integer || other.integer,
            lower: self.lower,
            upper: self.upper,
            step: None,
        };
        if let Some(bound) = other.lower
            && result
                .lower
                .is_none_or(|previous| bound.0 > previous.0 || bound.0 == previous.0 && !bound.1)
        {
            result.lower = Some(bound);
        }
        if let Some(bound) = other.upper
            && result
                .upper
                .is_none_or(|previous| bound.0 < previous.0 || bound.0 == previous.0 && !bound.1)
        {
            result.upper = Some(bound);
        }
        // Canonical closed integer bounds also make empty integer intervals decidable.
        if result.integer {
            if let Some((value, inclusive)) = result.lower {
                result.lower = Some((
                    if !inclusive && value.fract() == Fraction::from(0) {
                        value.checked_add(&Fraction::from(1))?
                    } else {
                        value.ceil()
                    },
                    true,
                ));
            }
            if let Some((value, inclusive)) = result.upper {
                result.upper = Some((
                    if !inclusive && value.fract() == Fraction::from(0) {
                        value.checked_sub(&Fraction::from(1))?
                    } else {
                        value.floor()
                    },
                    true,
                ));
            }
        }
        if let (Some(lower), Some(upper)) = (result.lower, result.upper)
            && (lower.0 > upper.0 || lower.0 == upper.0 && !(lower.1 && upper.1))
        {
            return None;
        }
        result.step = match (
            self.step.as_ref().filter(|_| result.same_interval(self)),
            other.step.as_ref().filter(|_| result.same_interval(other)),
        ) {
            (Some(left), Some(right)) if left != right => None,
            (left, right) => left.or(right).cloned(),
        };
        Some(result)
    }
    fn same_interval(&self, other: &Self) -> bool {
        self.unit == other.unit
            && self.integer == other.integer
            && self.lower == other.lower
            && self.upper == other.upper
    }
    pub fn accepts(&self, other: &Self) -> bool {
        self.intersection(other)
            .is_some_and(|intersection| intersection.same_interval(other))
    }
    /// Merge only when the union remains one exact interval. In particular,
    /// discrete integer holes never turn into a continuous Number range.
    pub fn union(&self, other: &Self) -> Option<Self> {
        if self.accepts(other) {
            let mut result = self.clone();
            if self.same_interval(other) && self.step != other.step {
                result.step = None;
            }
            return Some(result);
        }
        if other.accepts(self) {
            return Some(other.clone());
        }
        if self.unit != other.unit || self.integer != other.integer {
            return None;
        }
        for (before, after) in [(self, other), (other, self)] {
            if let (Some((upper, upper_inclusive)), Some((lower, lower_inclusive))) =
                (before.upper, after.lower)
            {
                let separated = if self.integer {
                    upper
                        .checked_add(&Fraction::from(1))
                        .is_some_and(|next| next < lower)
                } else {
                    upper < lower || upper == lower && !(upper_inclusive || lower_inclusive)
                };
                if separated {
                    return None;
                }
            }
        }
        let lower = match (self.lower, other.lower) {
            (Some(a), Some(b)) => Some(if a.0 < b.0 {
                a
            } else if b.0 < a.0 {
                b
            } else {
                (a.0, a.1 || b.1)
            }),
            _ => None,
        };
        let upper = match (self.upper, other.upper) {
            (Some(a), Some(b)) => Some(if a.0 > b.0 {
                a
            } else if b.0 > a.0 {
                b
            } else {
                (a.0, a.1 || b.1)
            }),
            _ => None,
        };
        Some(Self {
            unit: self.unit,
            integer: self.integer,
            lower,
            upper,
            step: None,
        })
    }
    pub fn difference(&self, other: &Self) -> Result<Vec<Self>, String> {
        let Some(common) = self.intersection(other) else {
            return Ok(vec![self.clone()]);
        };
        if other.integer && !self.integer && !common.is_singleton() {
            return Err("subtracting a discrete Int range from Number would require enumerating integer holes; use an Int base or subtract a single value".into());
        }
        let mut output = Vec::new();
        if let Some((value, inclusive)) = common.lower {
            let mut before = Self::all(self.unit, self.integer);
            before.upper = Some((value, !inclusive));
            if let Some(before) = self.intersection(&before) {
                output.push(before);
            }
        }
        if let Some((value, inclusive)) = common.upper {
            let mut after = Self::all(self.unit, self.integer);
            after.lower = Some((value, !inclusive));
            if let Some(after) = self.intersection(&after) {
                output.push(after);
            }
        }
        Ok(output)
    }
}
