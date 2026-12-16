//! Centered 2D camera projection and bounds-based placement.
use super::{
    projection::{output_vector, read_vector},
    to_f64, transform,
};
use crate::{Element, Fraction, Property, Type, Unit, Value, Vec2, args::Args, verify};
use panko::{DAffine2, DVec2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    target: [f64; 2],
    zoom: Fraction,
    rotation: Fraction,
}

impl Camera {
    pub(super) fn parameters() -> Vec<(&'static str, Type, bool)> {
        vec![
            ("target", super::path::point_type(), false),
            ("zoom", Type::number(), false),
            ("rotation", Type::angle(), false),
        ]
    }

    pub fn ty() -> Type {
        Type::record(
            Self::parameters()
                .into_iter()
                .map(|(name, ty, _)| (name, ty)),
        )
    }

    pub fn read(args: Args<'_>) -> Result<Self, String> {
        let zoom = args.opt_number("zoom")?.map_or(1.into(), |n| n.value);
        if !super::finite(&zoom) || zoom <= 0.into() {
            return Err("Camera2D zoom must be finite and positive".into());
        }
        Ok(Self {
            target: args
                .opt("target")
                .map(|value| read_vector(value, Unit::Length))
                .transpose()?
                .unwrap_or_default(),
            zoom,
            rotation: args.opt_number("rotation")?.map_or(0.into(), |n| n.value),
        })
    }

    pub fn value(self) -> Result<Value, String> {
        Ok(Value::record([
            ("target", output_vector(self.target, Unit::Length)?),
            ("zoom", Value::scalar(self.zoom)),
            ("rotation", Value::num(self.rotation, Unit::Angle)),
        ]))
    }

    fn transform(self) -> Result<DAffine2, String> {
        let mut view = DAffine2::from_scale_angle_translation(
            DVec2::splat(to_f64(self.zoom)?),
            -to_f64(self.rotation)?.to_radians(),
            DVec2::ZERO,
        );
        view.translation = -view.transform_vector2(DVec2::from_array(self.target));
        Ok(view)
    }

    pub fn project(self, point: [f64; 2], inverse: bool) -> Result<Value, String> {
        convert(self.transform()?, point, inverse)
    }
}

pub fn convert(transform: DAffine2, point: [f64; 2], inverse: bool) -> Result<Value, String> {
    let transform = if inverse {
        let determinant = transform.matrix2.determinant();
        if !determinant.is_finite() || determinant == 0. {
            return Err("cannot invert a singular transform".into());
        }
        transform.inverse()
    } else {
        transform
    };
    output_vector(
        transform
            .transform_point2(DVec2::from_array(point))
            .to_array(),
        Unit::Length,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Placement {
    Camera(Camera),
    Attach {
        at: [f64; 2],
        origin: [f64; 2],
        offset: [f64; 2],
    },
}

pub fn anchor(bounds: [f64; 4], at: [f64; 2]) -> [f64; 2] {
    std::array::from_fn(|i| bounds[i] + (bounds[i + 2] - bounds[i]) * at[i])
}

/// Bound the transformed frame, ignoring content overflowing a Box.
pub fn frame(node: &Element, world: DAffine2) -> Result<[f64; 4], String> {
    let rect = if matches!(node.geometry.as_ref(), crate::Geometry::Box { .. }) {
        let [_, _, w, h] = crate::scrolling::viewport(node)?;
        let r = node
            .stroke
            .as_ref()
            .map(|s| to_f64(s.width))
            .transpose()?
            .unwrap_or_default()
            / 2.;
        [-r, -r, w + r, h + r]
    } else {
        let bounds = verify::bounds_at(node, Vec2::zero(Unit::Length), 0.into(), 1.)?;
        let [x, y] = bounds.min.values;
        let [u, v] = bounds.max.values;
        [x, y, u, v]
    };
    transform::bounds(world, rect)
}

impl Placement {
    pub(crate) fn property(self, property: Property) -> Result<Value, String> {
        match (self, property) {
            (Self::Camera(camera), Property::Camera2D) => camera.value(),
            (Self::Attach { offset, .. }, Property::AttachmentOffset) => {
                output_vector(offset, Unit::Length)
            }
            _ => Err("incompatible 2D placement property".into()),
        }
    }
    pub(crate) fn set(&mut self, property: Property, value: &Value) -> Result<(), String> {
        match (self, property) {
            (Self::Camera(camera), Property::Camera2D) => {
                *camera = Camera::read(Args::new(value.fields()?))?
            }
            (Self::Attach { offset, .. }, Property::AttachmentOffset) => {
                *offset = read_vector(value, Unit::Length)?
            }
            _ => return Err("incompatible 2D placement property".into()),
        }
        Ok(())
    }
    pub(crate) fn apply(self, element: &mut Element) -> Result<(), String> {
        let children = Arc::make_mut(&mut element.geometry)
            .children_mut()
            .ok_or("placement requires a container")?;
        let (child, delta) = match self {
            Self::Camera(camera) => {
                let world = children.front_mut().ok_or("missing camera world")?;
                let [_, _, w, h] = crate::scrolling::viewport(world)?;
                let view = camera.transform()?;
                world.rotation = -camera.rotation;
                world.scale = camera.zoom;
                // Box rotation already pivots on its center. Restore that center after scaling.
                (
                    world,
                    view.translation + DVec2::new(w, h) * (0.5 * (1. - to_f64(camera.zoom)?)),
                )
            }
            Self::Attach { at, origin, offset } => {
                let target = children.front().ok_or("missing attachment target")?;
                let dest = anchor(frame(target, transform::element(target)?)?, at);
                let label = children.get_mut(1).ok_or("missing attached child")?;
                let source = anchor(frame(label, transform::element(label)?)?, origin);
                (
                    label,
                    DVec2::from_array(dest) - DVec2::from_array(source) + DVec2::from_array(offset),
                )
            }
        };
        let point = DVec2::from_array(child.position.values) + delta;
        if !point.is_finite() {
            return Err("2D placement overflow".into());
        }
        child.position = Vec2::length(point.x, point.y);
        Ok(())
    }
}

/// A snapshot uses the root's layout and reports coordinates about the canvas center.
pub fn locate<'a>(
    root: &'a Element,
    id: &str,
    size: [f64; 2],
) -> Result<(&'a Element, DAffine2), String> {
    fn visit<'a>(node: &'a Element, id: &str) -> Result<Option<(&'a Element, DAffine2)>, String> {
        if node.id == id {
            return Ok(Some((node, transform::element(node)?)));
        }
        if let Some(children) = node.geometry.children() {
            for child in children {
                if let Some((target, local)) = visit(child, id)? {
                    let mut parent = transform::element(node)?;
                    if let Some(scroll) = node.layout.scroll {
                        parent *= DAffine2::from_translation(-DVec2::from_array(scroll.values));
                    }
                    return Ok(Some((target, parent * local)));
                }
            }
        }
        Ok(None)
    }
    let (node, mut world) =
        visit(root, id)?.ok_or_else(|| format!("'{id}' is not in '{}'", root.id))?;
    world.translation -= DVec2::from_array(size) * 0.5;
    Ok((node, world))
}
