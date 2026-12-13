//! Native image elements share layout and source watching with other elements.
use crate::{
    native,
    prelude::{Builtin, Parameter, corner_radius_parameter, element_parameters, opt, req},
};
use ebi_core::{args::Args, *};
use std::sync::Arc;

pub(crate) fn register(output: &mut Vec<Builtin>) {
    let params = |source: Parameter, extra: Vec<Parameter>| {
        let mut parameters = vec![source];
        parameters.extend(element_parameters());
        parameters.push(corner_radius_parameter());
        parameters.extend(extra);
        parameters
    };
    let fit = || opt("fit", Type::string_choices(["fill", "cover"]));
    output.extend([
        Builtin::source(
            "Image",
            r#"Render an image or texture. Use fit="cover" to fill its frame with a centered crop."#,
            params(req("src", Type::union_of([Type::String, Type::Texture, Type::Shader])), vec![fit()]),
            Type::Element,
            image,
        ),
        Builtin::source(
            "Video",
            "Play a seekable video on the scene timeline. Offset is the starting source time, rate defaults to 1, and loop defaults to false.",
            params(
                req("src", Type::String),
                vec![
                    fit(),
                    opt("offset", Type::duration()),
                    opt("rate", Type::number()),
                    opt("loop", Type::Bool),
                ],
            ),
            Type::Element,
            image,
        ),
        Builtin::pure(
            "Icon",
            concat!(
                "Draw a bundled Adwaita, Fluent UI System, or Material Symbols icon with a color or gradient fill. ",
                "The artwork scales to fit its layout frame while keeping its proportions.\n",
                "@param name Icon name within the selected set.\n",
                "@param set Choose \"adw\" (default), \"fluent\", or \"material\".\n",
                "@param variant Artwork style within the selected set. Fluent defaults to regular and Material defaults to outlined."
            ),
            params(
                req("name", Type::String),
                vec![
                    opt("set", Type::string_choices(media::IconSet::NAMES)),
                    opt("variant", Type::String),
                ],
            ),
            Type::Element,
            icon,
        ),
    ]);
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
    let a = Args::new(args);
    let asset = match a.get("src") {
        Some(Value::Texture(texture)) => Arc::new(media::Asset::from_texture(texture.clone())),
        Some(Value::Shader(kernel)) => Arc::new(media::Asset::from_kernel(kernel.clone())),
        _ => match a.get("asset") {
            Some(Value::Element(source)) => match source.geometry.as_ref() {
                Geometry::Media { asset, .. } => asset.clone(),
                _ => return Err(format!("{name} requires a supported media source")),
            },
            _ => return Err(format!("{name} requires a supported media source")),
        },
    };
    let fit = match a.opt_str("fit")? {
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
    let a = Args::named(args, "Icon");
    let asset = Arc::new(media::Asset::from_icon(
        a.parsed("set", media::IconSet::default(), media::IconSet::parse)?,
        a.opt_str("variant")?,
        a.str("name")?,
    )?);
    sized_element(name, args, context, asset, media::Fit::Contain)
}

fn sized_element(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: native::Context<'_>,
    asset: Arc<media::Asset>,
    fit: media::Fit,
) -> Result<Value, String> {
    let a = Args::new(args);
    let [width, height] = math::media::element_size(
        [asset.width, asset.height],
        a.opt_number("width")?,
        a.opt_number("height")?,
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
