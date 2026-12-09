//! Adapt native Code viewports and painted bounds to Ika scrolling.

use crate::{Element, Geometry, Unit, Vec2, math, verify};
use ika::layout::scroll::{self, Content, Offset};

pub fn validate(element: &Element, offset: Vec2) -> Result<(), String> {
    scroll::validate(element, offset.into())
}

pub fn viewport(element: &Element) -> Result<[f64; 4], String> {
    scroll::viewport(element)
}

pub fn range(element: &Element) -> Result<[f64; 2], String> {
    scroll::range(element)
}

impl From<Vec2> for Offset {
    fn from(offset: Vec2) -> Self {
        Self {
            values: offset.values,
            unit: match offset.unit {
                Unit::Length => scroll::Unit::Points,
                Unit::Percent => scroll::Unit::Percentage,
                _ => scroll::Unit::Unsupported,
            },
        }
    }
}

impl Content for Element {
    fn scroll_offset(&self) -> Option<Offset> {
        self.layout.scroll.map(Offset::from)
    }

    fn set_scroll(&mut self, range: [f64; 2], offset: [f64; 2]) {
        self.layout.scroll_range = range;
        self.layout.scroll = Some(Vec2 {
            values: offset,
            unit: Unit::Length,
        });
    }

    fn clipped_axes(&self) -> [bool; 2] {
        [
            self.layout.overflow_x.clips(),
            self.layout.overflow_y.clips(),
        ]
    }

    fn extra_content_height(&self) -> Result<Option<f64>, String> {
        let Geometry::Code {
            document,
            options,
            presentation,
            ..
        } = self.geometry.as_ref()
        else {
            return Ok(None);
        };
        let height = if let Some(event) = presentation {
            let from = code_height(
                &event.from.document,
                &event.from.folded,
                event.from.options.line_height,
            )?;
            let to = code_height(
                &event.to.document,
                &event.to.folded,
                event.to.options.line_height,
            )?;
            math::motion_lerp(from, to, event.progress, true)?.max(0.)
        } else {
            code_height(document, &Default::default(), options.line_height)?
        };
        Ok(Some(height))
    }

    fn intrinsic_scroll_bounds(&self) -> Result<[f64; 4], String> {
        let mut local = self.clone();
        local.position = Vec2::zero(Unit::Length);
        local.rotation = 0.into();
        local.scale = 1.into();
        local.horizontal = Default::default();
        let bounds = verify::bounds(&local)?;
        Ok([
            bounds.min.values[0],
            bounds.min.values[1],
            bounds.max.values[0],
            bounds.max.values[1],
        ])
    }

    fn transform_scroll_bounds(&self, local: [f64; 4]) -> Result<[f64; 4], String> {
        math::transform::bounds(math::transform::element(self)?, local)
    }
}

/// Source line to displayed row. The extra sentinel line gives the logical row count.
pub fn visible_row(
    document: &crate::code::Document,
    folded: &imbl::OrdSet<std::sync::Arc<str>>,
    line: usize,
) -> Result<usize, String> {
    let count = document.text.lines().count().max(1);
    if line == 0 || line > count + 1 {
        return Err(format!(
            "Code line {line} is outside its 1..={count} source lines"
        ));
    }
    let mut line = line;
    let mut ranges: Vec<_> = document
        .scopes
        .iter()
        .filter(|scope| folded.contains(&scope.id))
        .map(|scope| Ok((scope.start_line, scope.hidden_end_line(&document.text)?)))
        .collect::<Result<_, String>>()?;
    ranges.sort_unstable();
    for &(first, last) in &ranges {
        if first < line && line <= last {
            line = first;
        }
    }
    let mut hidden = 0;
    let mut previous_end = 0;
    for (first, last) in ranges {
        let low = (first + 1).max(previous_end + 1);
        let high = last.min(line.saturating_sub(1));
        if high >= low {
            hidden += high - low + 1;
        }
        previous_end = previous_end.max(last);
    }
    Ok(line.saturating_sub(1 + hidden))
}

fn code_height(
    document: &crate::code::Document,
    folded: &imbl::OrdSet<std::sync::Arc<str>>,
    line_height: crate::Fraction,
) -> Result<f64, String> {
    let sentinel = document.text.lines().count().max(1) + 1;
    math::float_arithmetic(
        "*",
        visible_row(document, folded, sentinel)? as f64,
        math::to_f64(line_height)?,
    )
}
