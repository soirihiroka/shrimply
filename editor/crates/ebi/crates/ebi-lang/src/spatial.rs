//! Register scene composition and world-space geometry for Ebi.
use crate::{
    native::{self, Context},
    prelude::{Builtin, element_parameters, parameter},
};
use ebi_core::{
    Property, Type, Unit, Value,
    code::values::Native,
    math::{
        self,
        projection::{self, Camera, Plot, Scene, Series, list_type},
    },
};
use imbl::OrdMap;

pub(crate) fn builtins() -> impl Iterator<Item = Builtin> {
    ["Scene3D", "Plot3D"]
        .into_iter()
        .map(|name| {
            let mut parameters = vec![
                parameter("series", list_type(Series::input_type()), false),
                parameter("children", list_type(Series::input_type()), false),
                parameter("depth", Type::Numeric(Unit::Number), false),
                parameter("camera", Camera::ty(), false),
            ];
            parameters.extend(element_parameters());
            Builtin::pure(
                name,
                "Compose 3D objects through a shared live camera and depth buffer.",
                parameters,
                Type::Element,
                scene,
            )
        })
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
    let scene = Scene {
        camera: projection::native::camera(args.get("camera"))?,
        depth: Scene::depth(
            args.get("depth")
                .map(|value| math::to_f64(value.number()?.value))
                .transpose()?
                .unwrap_or_else(Scene::full_depth),
        )?,
        series: args
            .get("children")
            .or_else(|| args.get("series"))
            .map(|series| Scene::read_series(series, context.limits.max_elements))
            .transpose()?
            .unwrap_or_default(),
        limit: context.limits.max_elements,
    };
    native::projected_element(args, &context, Plot::Scene(scene), [360., 290.])
}

pub(crate) fn retained_property(name: &str, field: &str) -> Option<Property> {
    if !matches!(name, "Scene3D" | "Plot3D") {
        return None;
    }
    match field {
        "camera" => Some(Property::PlotCamera),
        "depth" => Some(Property::PlotDepth),
        "series" | "children" => Some(Property::PlotSeries),
        _ => None,
    }
}
