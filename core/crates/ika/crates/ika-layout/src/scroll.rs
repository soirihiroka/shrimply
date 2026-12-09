//! Scroll viewport and overflow geometry for retained layout nodes.

use crate::tree::{Dimension, Kind, Node};
use ika_animation::math::{float_arithmetic, to_f64};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Points,
    Percentage,
    Unsupported,
}

#[derive(Clone, Copy)]
pub struct Offset {
    pub values: [f64; 2],
    pub unit: Unit,
}

/// Native measurement and transforms remain at the host boundary.
pub trait Content {
    fn scroll_offset(&self) -> Option<Offset>;
    fn set_scroll(&mut self, range: [f64; 2], offset: [f64; 2]);
    fn clipped_axes(&self) -> [bool; 2];
    fn extra_content_height(&self) -> Result<Option<f64>, String>;
    fn intrinsic_scroll_bounds(&self) -> Result<[f64; 4], String>;
    fn transform_scroll_bounds(&self, local: [f64; 4]) -> Result<[f64; 4], String>;
}

pub fn validate(node: &impl Node, offset: Offset) -> Result<(), String> {
    if node.child_count().is_none() {
        return Err(format!(
            "{} cannot scroll; use a container or Code",
            node.id()
        ));
    }
    if offset.unit == Unit::Unsupported || offset.values.iter().any(|value| !value.is_finite()) {
        return Err(
            "scroll requires a finite two-element List of pt offsets or percentages of the scroll range".into(),
        );
    }
    for (axis, clipped) in node.clipped_axes().into_iter().enumerate() {
        if !clipped && offset.values[axis] != 0. {
            let name = ["x", "y"][axis];
            return Err(format!(
                "{}.scroll cannot move the {name} axis while overflow_{name} is visible; use auto, scroll or hidden",
                node.id(),
            ));
        }
    }
    Ok(())
}

/// Local viewport edges use the same top-left coordinate system as box layout.
pub fn viewport(node: &impl Node) -> Result<[f64; 4], String> {
    let [width, height] = node.size();
    let width = viewport_length(width, "width")?;
    let height = viewport_length(height, "height")?;
    if width < 0. || height < 0. {
        return Err("scroll viewport dimensions must be nonnegative".into());
    }
    Ok([0., 0., width, height])
}

fn viewport_length(value: Option<impl Dimension>, name: &str) -> Result<f64, String> {
    let value = value.ok_or_else(|| format!("scroll viewport requires an explicit {name}"))?;
    if !value.is_points() {
        return Err("scroll viewport percentages require resolved layout evidence".into());
    }
    to_f64(value.value())
}

/// Clamp after child placement, so resize, reflow and list edits refresh the range.
pub(crate) fn resolve(node: &mut impl Node) -> Result<(), String> {
    let Some(requested) = node.scroll_offset() else {
        return Ok(());
    };
    validate(node, requested)?;
    let mut maximum = range(node)?;
    let mut offset = requested.values;
    for (axis, clipped) in node.clipped_axes().into_iter().enumerate() {
        if !clipped {
            maximum[axis] = 0.;
        }
        if requested.unit == Unit::Percentage {
            offset[axis] = float_arithmetic("*", offset[axis], maximum[axis])?;
        }
        offset[axis] = offset[axis].clamp(0., maximum[axis]);
    }
    node.set_scroll(maximum, offset);
    Ok(())
}

pub fn range(node: &impl Node) -> Result<[f64; 2], String> {
    let viewport = viewport(node)?;
    let padding = to_f64(node.box_style().padding)?;
    let mut maximum = [0.0f64; 2];
    for child in node.children() {
        let bounds = content_bounds(child)?;
        for axis in 0..2 {
            maximum[axis] = maximum[axis].max(bounds[axis + 2] + padding - viewport[axis + 2]);
        }
    }
    if let Some(height) = node.extra_content_height()? {
        maximum[1] = maximum[1].max(height + padding - viewport[3]);
    }
    Ok(maximum)
}

fn content_bounds(node: &impl Node) -> Result<[f64; 4], String> {
    let local = if node.clipped_axes().into_iter().any(|clipped| clipped) {
        viewport(node)?
    } else if matches!(node.kind(), Kind::Box | Kind::Code) {
        let mut bounds = [0.0f64; 4];
        for (axis, dimension) in node.size().into_iter().enumerate() {
            if let Some(dimension) = dimension {
                bounds[axis + 2] = to_f64(dimension.value())?;
            }
        }
        for child in node.children() {
            let child = content_bounds(child)?;
            for axis in 0..2 {
                bounds[axis] = bounds[axis].min(child[axis]);
                bounds[axis + 2] = bounds[axis + 2].max(child[axis + 2]);
            }
        }
        bounds
    } else {
        node.intrinsic_scroll_bounds()?
    };
    node.transform_scroll_bounds(local)
}
