//! Native image elements share layout and source watching with other elements.
use crate::{
    native, native_types,
    prelude::{Builtin, Execution, Parameter},
};
use ebi_core::*;
use std::sync::Arc;

pub(crate) fn register(output: &mut Vec<Builtin>) {
    let parameters = |source: Parameter| {
        let mut parameters = vec![source];
        parameters.extend(crate::prelude::element_parameters());
        parameters.push(crate::prelude::corner_radius_parameter());
        parameters
    };
    let fit = || crate::prelude::parameter("fit", Type::string_choices(["fill", "cover"]), false);
    let mut image_parameters = parameters(crate::prelude::parameter(
        "src",
        Type::union([Type::String, Type::Texture, Type::Shader]).expect("image source types"),
        true,
    ));
    image_parameters.push(fit());
    output.push(Builtin {
        name: "Image",
        documentation: r#"Render an image or texture. Use fit="cover" to fill its frame with a centered crop."#,
        parameters: image_parameters,
        result: Type::Element,
        state_effect: false,
        timing: Default::default(),
        content: Default::default(),
        execute: Execution::Source(image),
        check: native_types::fixed,
    });
    let mut video_parameters = parameters(crate::prelude::parameter("src", Type::String, true));
    video_parameters.extend([
        fit(),
        crate::prelude::parameter("offset", Type::Numeric(Unit::Duration), false),
        crate::prelude::parameter("rate", Type::Numeric(Unit::Number), false),
        crate::prelude::parameter("loop", Type::Bool, false),
    ]);
    output.push(Builtin {
        name: "Video",
        documentation: "Play a seekable video on the scene timeline. Offset is the starting source time, rate defaults to 1, and loop defaults to false.",
        parameters: video_parameters,
        result: Type::Element,
        state_effect: false,
        timing: Default::default(),
        content: Default::default(),
        execute: Execution::Source(image),
        check: native_types::fixed,
    });

    let mut icon_parameters = parameters(crate::prelude::parameter("name", Type::String, true));
    icon_parameters.extend([
        crate::prelude::parameter("set", Type::string_choices(media::IconSet::NAMES), false),
        crate::prelude::parameter("variant", Type::String, false),
    ]);
    output.push(Builtin {
        name: "Icon",
        documentation: concat!(
            "Draw a bundled Adwaita, Fluent UI System, or Material Symbols icon with a color or gradient fill. ",
            "The artwork scales to fit its layout frame while keeping its proportions.\n",
            "@param name Icon name within the selected set.\n",
            "@param set Choose \"adw\" (default), \"fluent\", or \"material\".\n",
            "@param variant Artwork style within the selected set. Fluent defaults to regular and Material defaults to outlined."
        ),
        parameters: icon_parameters,
        result: Type::Element,
        state_effect: false,
        timing: Default::default(),
        content: Default::default(),
        execute: Execution::Native(icon),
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
        if asset.kind == media::Kind::Video {
            "Video"
        } else {
            "Image"
        },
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

fn image(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: native::Context<'_>,
) -> Result<Value, String> {
    let asset = match args.get("src") {
        Some(Value::Texture(texture)) => Arc::new(media::Asset::from_texture(texture.clone())),
        Some(Value::Shader(kernel)) => Arc::new(media::Asset::from_kernel(kernel.clone())),
        _ => {
            let Some(Value::Element(source)) = args.get("asset") else {
                return Err(format!("{name} requires a supported media source"));
            };
            let Geometry::Media { asset, .. } = source.geometry.as_ref() else {
                return Err(format!("{name} requires a supported media source"));
            };
            asset.clone()
        }
    };
    let fit = match args.get("fit").map(Value::string).transpose()? {
        None | Some("fill") => media::Fit::Fill,
        Some("cover") => media::Fit::Cover,
        Some(fit) => return Err(format!("unknown {name} fit '{fit}'")),
    };
    sized_element(name, args, context, asset, fit)
}

fn icon(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: native::Context<'_>,
) -> Result<Value, String> {
    let icon = args.get("name").ok_or("Icon requires a name")?.string()?;
    let set = args
        .get("set")
        .map(|value| media::IconSet::parse(value.string()?))
        .transpose()?
        .unwrap_or_default();
    let variant = args.get("variant").map(Value::string).transpose()?;
    let asset = Arc::new(media::Asset::from_icon(set, variant, icon)?);
    sized_element(name, args, context, asset, media::Fit::Contain)
}

fn sized_element(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: native::Context<'_>,
    asset: Arc<media::Asset>,
    fit: media::Fit,
) -> Result<Value, String> {
    let [width, height] = math::media::element_size(
        [asset.width, asset.height],
        args.get("width").map(Value::number).transpose()?,
        args.get("height").map(Value::number).transpose()?,
    )?;
    native::make_element_with_geometry(
        name,
        args,
        Geometry::Media {
            asset,
            width,
            height,
            fit,
        },
        context.module,
        context.identity,
        context.span,
    )
}
