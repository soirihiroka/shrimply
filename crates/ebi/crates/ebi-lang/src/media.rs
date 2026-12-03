//! Native image elements share layout and source watching with other elements.
use crate::{
    native, native_types,
    prelude::{Builtin, Execution, Parameter},
};
use ebi_core::*;
use std::sync::Arc;

pub(crate) fn register(output: &mut Vec<Builtin>) {
    let mut parameters = vec![Parameter {
        name: "src",
        ty: Type::union([Type::String, Type::Texture, Type::Shader]).expect("image source types"),
        required: true,
    }];
    parameters.extend(crate::prelude::element_parameters());
    parameters.push(crate::prelude::corner_radius_parameter());
    parameters.push(crate::prelude::parameter(
        "fit",
        Type::union(["fill", "cover"].map(|name| Type::StringLiteral(name.into())))
            .expect("image fit choices"),
        false,
    ));
    output.push(Builtin {
        name: "Image",
        documentation: r#"Render an image or texture. Use fit="cover" to fill its frame with a centered crop."#,
        parameters,
        result: Type::Element,
        state_effect: false,
        timing: Default::default(),
        content: Default::default(),
        execute: Execution::Source(execute),
        check: native_types::fixed,
    });
}

pub(crate) fn resource(path: &str, asset: Arc<media::Asset>) -> Result<Value, String> {
    let mut args = imbl::OrdMap::new();
    args.insert(
        "id".into(),
        Value::String(format!("media:{path}:{}", asset.fingerprint()).into()),
    );
    let [width, height] = math::media::intrinsic_size([asset.width, asset.height])?;
    native::make_element_with_geometry(
        "Image",
        &args,
        Geometry::Media {
            asset,
            width,
            height,
            fit: Default::default(),
        },
        path,
        &[],
        Span::default(),
    )
}

fn execute(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: native::Context<'_>,
) -> Result<Value, String> {
    let asset = match args.get("src") {
        Some(Value::Texture(texture)) => Arc::new(media::Asset::from_texture(texture.clone())),
        Some(Value::Shader(kernel)) => Arc::new(media::Asset::from_kernel(kernel.clone())),
        _ => {
            let Some(Value::Element(source)) = args.get("asset") else {
                return Err(
                    "Image requires a Texture value or a supported bitmap/SVG source path".into(),
                );
            };
            let Geometry::Media { asset, .. } = source.geometry.as_ref() else {
                return Err("Image requires a supported bitmap or SVG source".into());
            };
            asset.clone()
        }
    };
    let fit = match args.get("fit").map(Value::string).transpose()? {
        None | Some("fill") => media::Fit::Fill,
        Some("cover") => media::Fit::Cover,
        Some(fit) => return Err(format!("unknown Image fit '{fit}'")),
    };
    let explicit_width = args.contains_key("width");
    let explicit_height = args.contains_key("height");
    let mut args = args.clone();
    let [width, height] = math::media::element_size(
        [asset.width, asset.height],
        args.get("width").map(Value::number).transpose()?,
        args.get("height").map(Value::number).transpose()?,
    )?;
    args.entry("width".into()).or_insert(Value::Number(Number {
        value: width,
        unit: Unit::Length,
    }));
    args.entry("height".into()).or_insert(Value::Number(Number {
        value: height,
        unit: Unit::Length,
    }));
    let Value::Element(mut root) = native::make_element_with_geometry(
        "Image",
        &args,
        Geometry::Media {
            asset,
            width,
            height,
            fit,
        },
        context.module,
        context.identity,
        context.span,
    )?
    else {
        unreachable!()
    };
    let element = Arc::make_mut(&mut root);
    if !explicit_width {
        element.layout.width = None;
    }
    if !explicit_height {
        element.layout.height = None;
    }
    Ok(Value::Element(root))
}
