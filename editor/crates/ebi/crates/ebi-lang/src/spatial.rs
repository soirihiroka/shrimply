//! Register scene composition and world-space geometry for Ebi.
use crate::{
    native::{self, Context},
    prelude::{Builtin, element_parameters, opt},
};
use ebi_core::{
    Property, Type, Value,
    args::Args,
    code::values::Native,
    math::{
        self,
        projection::{self, Camera, Plot, Scene, Series},
    },
};
use imbl::OrdMap;
pub(crate) mod model;
mod view;

pub(crate) fn builtins() -> impl Iterator<Item = Builtin> {
    view::builtins()
        .into_iter()
        .chain(model::builtins())
        .chain(["Scene3D", "Plot3D"].into_iter().map(|name| {
            let renderer_ty = Type::union_of([
                Type::StringLiteral("raster".into()),
                Type::StringLiteral("ray_tracing".into()),
            ]);
            let mut parameters = vec![
                opt("series", Type::list(Series::input_type())),
                opt("children", Type::list(Series::input_type())),
                opt("depth", Type::number()),
                opt("camera", Camera::ty()),
                opt("renderer", renderer_ty),
            ];
            parameters.extend(element_parameters());
            Builtin::pure(
                name,
                "Compose 3D objects through a shared live camera and depth buffer.",
                parameters,
                Type::Element,
                scene,
            )
        }))
        .chain(
            projection::native::Op::ALL
                .into_iter()
                .chain(
                    math::spatial::Op::ALL
                        .into_iter()
                        .map(projection::native::Op::Spatial),
                )
                .map(|operation| {
                    let mut builtin = native::configuration_builtin(Native::Plot(operation));
                    for parameter in &mut builtin.parameters {
                        if let Some(stage) = crate::textures::ShaderTarget::mesh_parameter(
                            builtin.name,
                            parameter.name,
                        ) {
                            parameter.ty =
                                crate::textures::ShaderTarget::Mesh(stage).function_type();
                        }
                    }
                    builtin
                }),
        )
}

fn scene(_name: &str, args: &OrdMap<String, Value>, context: Context<'_>) -> Result<Value, String> {
    if args.contains_key("children") && args.contains_key("series") {
        return Err("Scene3D accepts objects as children or through series=".into());
    }
    let a = Args::new(args);
    let renderer = match a.opt_str("renderer")? {
        Some(raw) => ebi_core::math::model_3d::parse_renderer_mode(raw)?,
        None => Default::default(),
    };
    let scene = Scene {
        camera: projection::native::camera(a.get("camera"))?,
        depth: Scene::depth(a.f64_or("depth", Scene::full_depth())?)?,
        renderer,
        series: a
            .get("children")
            .or_else(|| a.get("series"))
            .map(|series| Scene::read_series(series, context.limits.max_elements))
            .transpose()?
            .unwrap_or_default(),
        limit: context.limits.max_elements,
    };
    native::projected_element(args, &context, Plot::Scene(scene), [360., 290.])
}

pub(crate) fn retained_property(name: &str, field: &str) -> Option<Property> {
    match (name, field) {
        ("Scene2D", "camera") => Some(Property::Camera2D),
        ("Attach", "offset") => Some(Property::AttachmentOffset),
        ("Scene3D" | "Plot3D", "camera") => Some(Property::PlotCamera),
        ("Scene3D" | "Plot3D", "depth") => Some(Property::PlotDepth),
        ("Scene3D" | "Plot3D", "series" | "children") => Some(Property::PlotSeries),
        _ => None,
    }
}
