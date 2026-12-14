//! Scroll viewport and overflow geometry for retained layout nodes.

use crate::{
    resolve_len,
    tree::{Dimension, Kind, Node},
    union_bounds,
};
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
    if offset.unit == Unit::Unsupported || offset.values.iter().any(|v| !v.is_finite()) {
        return Err("scroll requires a finite two-element List of pt offsets or percentages of the scroll range".into());
    }
    for (ax, clipped) in node.clipped_axes().into_iter().enumerate() {
        if !clipped && offset.values[ax] != 0. {
            let name = ["x", "y"][ax];
            return Err(format!(
                "{}.scroll cannot move the {name} axis while overflow_{name} is visible; use auto, scroll or hidden",
                node.id(),
            ));
        }
    }
    Ok(())
}

/// Local viewport edges use the same top-left coordinate system as box layout.
pub fn viewport<N: Node>(node: &N) -> Result<[f64; 4], String> {
    let dim = |v: Option<N::Dimension>, name| {
        let v = v.ok_or_else(|| format!("scroll viewport requires an explicit {name}"))?;
        if !v.is_points() {
            return Err("scroll viewport percentages require resolved layout evidence".into());
        }
        to_f64(v.value())
    };
    let [w, h] = node.size();
    let (w, h) = (dim(w, "width")?, dim(h, "height")?);
    if w < 0. || h < 0. {
        return Err("scroll viewport dimensions must be nonnegative".into());
    }
    Ok([0., 0., w, h])
}

/// Clamp after child placement, so resize, reflow and list edits refresh the range.
pub(crate) fn resolve(node: &mut impl Node) -> Result<(), String> {
    let Some(req) = node.scroll_offset() else {
        return Ok(());
    };
    validate(node, req)?;
    let (mut max, mut off) = (range(node)?, req.values);
    let clipped = node.clipped_axes();
    for (ax, clipped) in clipped.into_iter().enumerate() {
        if !clipped {
            max[ax] = 0.;
        }
        if req.unit == Unit::Percentage {
            off[ax] = float_arithmetic("*", off[ax], max[ax])?;
        }
        off[ax] = off[ax].clamp(0., max[ax]);
    }
    node.set_scroll(max, off);
    Ok(())
}

pub fn range(node: &impl Node) -> Result<[f64; 2], String> {
    let vp = viewport(node)?;
    let pad = to_f64(node.box_style().padding)?;
    let mut max = [0.0f64; 2];
    for child in node.children() {
        let b = content_bounds(child)?;
        for ax in 0..2 {
            max[ax] = max[ax].max(b[ax + 2] + pad - vp[ax + 2]);
        }
    }
    if let Some(h) = node.extra_content_height()? {
        max[1] = max[1].max(h + pad - vp[3]);
    }
    Ok(max)
}

fn content_bounds(node: &impl Node) -> Result<[f64; 4], String> {
    let local = if node.clipped_axes() != [false, false] {
        viewport(node)?
    } else if matches!(node.kind(), Kind::Box | Kind::Code) {
        let mut b = [0.0f64; 4];
        for (ax, dim) in node.size().into_iter().enumerate() {
            b[ax + 2] = resolve_len(dim)?.unwrap_or(0.);
        }
        for child in node.children() {
            union_bounds(&mut b, content_bounds(child)?);
        }
        b
    } else {
        node.intrinsic_scroll_bounds()?
    };
    node.transform_scroll_bounds(local)
}
