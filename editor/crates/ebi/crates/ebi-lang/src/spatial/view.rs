//! Two-dimensional scene composition and standalone geometry queries.
use crate::{
    native::{self, Context},
    prelude::{ArgMap, Builtin, element_parameters, register_builtins},
};
use ebi_core::{
    Type, Unit, Value,
    args::Args,
    layout,
    math::{
        self,
        path::point_type,
        projection::{output_vector, read_vector},
        view::{self, Camera, Placement},
    },
};
use std::sync::Arc;

pub(super) fn builtins() -> Vec<Builtin> {
    let mut out = vec![];
    let anchor = || Type::vec(Type::percent(), 2);
    let common = || {
        element_parameters().into_iter().filter(|p| {
            !matches!(
                p.name,
                "justify" | "align" | "wrap" | "gap" | "flex_direction"
            )
        })
    };
    register_builtins! { out;
        pure "Scene2D"(?"camera":Camera::ty(), ?"children":Type::list(Type::Element), ..common())
            -> Type::Element, compose, "Place a layer of elements under a shared 2D camera. Siblings stay outside the camera.";
        pure "Attach"("target":Type::Element,"child":Type::Element,?"at":anchor(),?"origin":anchor(),?"offset":point_type(), ..common())
            -> Type::Element, compose, "Mount a target with a child held at a point on its resolved frame.";
        access "element_bounds"("element":Type::Element, ?"within":Type::Element)
            -> Type::record([("min",point_type()),("max",point_type())]), measure, "Return the initial layout frame around the canvas center.";
        access "element_anchor"("element":Type::Element, ?"at":anchor(), ?"within":Type::Element)
            -> point_type(), measure, "Locate an anchor on the initial layout frame around the canvas center.";
        access "local_to_world"("element":Type::Element,"point":point_type(),?"within":Type::Element)
            -> point_type(), measure, "Convert initial element-local coordinates to canvas-centered coordinates.";
        access "world_to_local"("element":Type::Element,"point":point_type(),?"within":Type::Element)
            -> point_type(), measure, "Convert canvas-centered coordinates to initial element-local coordinates.";
    }
    out
}

fn anchor(args: Args<'_>, key: &str) -> Result<[f64; 2], String> {
    Ok(args
        .opt(key)
        .map(|v| read_vector(v, Unit::Percent))
        .transpose()?
        .unwrap_or([0.5; 2]))
}

fn compose(name: &str, args: &ArgMap, context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let mut outer = args.clone();
    outer.remove("children");
    let full = Value::num(1.into(), Unit::Percent);
    for key in ["width", "height"] {
        outer.entry(key.into()).or_insert_with(|| full.clone());
    }
    let mut root = native::overlay(&outer, context.module, context.identity, context.span)?;
    let el = Arc::make_mut(&mut root);
    let children = Arc::make_mut(&mut el.geometry)
        .children_mut()
        .ok_or("expected 2D overlay")?;
    let placement = if name == "Scene2D" {
        let mut inner = ArgMap::new();
        inner.insert("width".into(), full.clone());
        inner.insert("height".into(), full);
        inner.insert(
            "id".into(),
            Value::String(format!("{}/world", el.id).into()),
        );
        if let Some(items) = a.opt("children") {
            inner.insert("children".into(), items.clone());
        }
        let world = native::overlay(&inner, context.module, context.identity, context.span)?;
        children.push_back(Arc::unwrap_or_clone(world));
        let camera = a.opt("camera").map(Value::fields).transpose()?;
        Placement::Camera(Camera::read(Args::new(camera.unwrap_or(&ArgMap::new())))?)
    } else {
        let child = a.element("child")?;
        if child.position.values != [0.; 2] {
            return Err("Attach controls the child position. Use offset on Attach instead".into());
        }
        children.push_back(a.element("target")?.as_ref().clone());
        children.push_back(child.as_ref().clone());
        Placement::Attach {
            at: anchor(a, "at")?,
            origin: anchor(a, "origin")?,
            offset: a
                .opt("offset")
                .map(|v| read_vector(v, Unit::Length))
                .transpose()?
                .unwrap_or_default(),
        }
    };
    el.layout.placement = Some(Arc::new(placement));
    Ok(Value::Element(root))
}

fn measure(name: &str, args: &ArgMap, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let target = a.element("element")?;
    let mut root = a
        .opt("within")
        .map(Value::element)
        .transpose()?
        .unwrap_or(target)
        .as_ref()
        .clone();
    let (w, h) = context.animation.logical_size();
    let size = [math::to_f64(w)?, math::to_f64(h)?];
    layout::resolve_with(&mut root, size, |node, time| {
        context.charge_work(1)?;
        ebi_data::resolve_pending(node, time)
    })?;
    let (node, world) = view::locate(&root, &target.id, size)?;
    match name {
        "local_to_world" | "world_to_local" => view::convert(
            world,
            read_vector(a.req("point")?, Unit::Length)?,
            name == "world_to_local",
        ),
        _ => {
            let bounds = view::frame(node, world)?;
            if name == "element_anchor" {
                output_vector(view::anchor(bounds, anchor(a, "at")?), Unit::Length)
            } else {
                let [x, y, u, v] = bounds;
                Ok(Value::record([
                    ("min", output_vector([x, y], Unit::Length)?),
                    ("max", output_vector([u, v], Unit::Length)?),
                ]))
            }
        }
    }
}
