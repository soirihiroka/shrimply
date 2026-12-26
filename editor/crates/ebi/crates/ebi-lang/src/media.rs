//! Native image elements share layout and source watching with other elements.
use crate::{
    native,
    prelude::{Builtin, corner_radius_parameter, element_parameters, parameter, register_builtins},
};
use ebi_core::{args::Args, *};
use std::sync::Arc;

pub(crate) fn register(output: &mut Vec<Builtin>) {
    let fit = || Type::string_choices(["fill", "cover"]);
    let base = || {
        let mut p = element_parameters();
        p.push(corner_radius_parameter());
        p
    };
    register_builtins! { output;
        source "Image"("src": Type::union_of([Type::String, Type::Texture, Type::Shader]), ..base(), ?"fit": fit(), ?"part": Type::String, ?"exclude": Type::String)
            -> Type::Element, image, r#"Render an image or texture. Use fit="cover" for a centered crop. For SVG images, use part or exclude with a single node id, preserving the original frame."#;
        source "Video"("src": Type::String, ..base(), ?"fit": fit(), ?"offset": Type::duration(), ?"rate": Type::number(), ?"loop": Type::Bool)
            -> Type::Element, image, "Play a seekable video on the scene timeline. Offset is the starting source time, rate defaults to 1, and loop defaults to false.";
        source "Asciinema"("src": Type::String, ..base(), ?"theme": Type::string_choices(panko::code_theme::CodeTheme::ALL.iter().map(|t| t.as_str())), ?"font": Type::Font, ?"font_size": Type::number(), ?"line_height": Type::number(), ?"padding": Type::number(), ?"cursor": Type::Bool, ?"cursor_style": Type::string_choices(ika::asciinema::CursorStyle::ALL.iter().map(|s| s.as_str())), ?"cursor_blink": Type::Bool, ?"fit": fit(), ?"offset": Type::duration(), ?"rate": Type::number(), ?"loop": Type::Bool)
            -> Type::Element, image, "Play an asciinema (.cast) terminal recording on the scene timeline. Offset is the starting source time, rate defaults to 1, and loop defaults to false.";
        pure "Icon"("name": Type::String, ..base(), ?"set": Type::string_choices(media::IconSet::NAMES), ?"variant": Type::String)
            -> Type::Element, icon, concat!(
                "Draw a bundled Adwaita, Fluent UI System, or Material Symbols icon with a color or gradient fill. ",
                "The artwork scales to fit its layout frame while keeping its proportions.\n",
                "@param name Icon name within the selected set.\n",
                "@param set Choose \"adw\" (default), \"fluent\", or \"material\".\n",
                "@param variant Artwork style within the selected set. Fluent defaults to regular and Material defaults to outlined."
            );
        pure "QrCode"("data": Type::String, ..base(), ..qr_optional_parameters(), ?"fit": Type::string_choices(["contain", "fill", "cover"]))
            -> Type::Element, qrcode, concat!(
                "Render a QR code from UTF-8 text as a crisp image element. ",
                "Defaults to fit=\"contain\" to keep modules square and scannable.\n",
                "@param data UTF-8 text to encode.\n",
                "@param ec Error correction level: \"L\" (7%), \"M\" (15%, default), \"Q\" (25%), or \"H\" (30%).\n",
                "@param quiet_zone Quiet-zone border width in modules (default 4).\n",
                "@param dark Color for dark modules (default black).\n",
                "@param light Color for light modules and quiet zone (default white).\n",
                "@param module_size Pixel width and height of each module (default 1).\n",
                "@param version Optional fixed QR code version from 1 to 40.\n",
                "@param mask Optional fixed mask pattern from 0 to 7.\n",
                "@param boost_ec Automatically raise error correction when it fits in the selected version (default false)."
            );
    }
}

pub(crate) fn resource(path: &str, asset: Arc<media::Asset>) -> Result<Value, String> {
    let mut args = imbl::OrdMap::new();
    args.insert(
        "id".into(),
        Value::String(format!("media:{path}:{}", asset.fingerprint()).into()),
    );
    let [width, height] = math::media::intrinsic_size([asset.width, asset.height])?;
    native::make_element_with_geometry(
        match asset.kind {
            media::Kind::Video => "Video",
            media::Kind::Asciinema => "Asciinema",
            _ => "Image",
        },
        &args,
        Geometry::Media {
            asset,
            width,
            height,
            fit: Default::default(),
            part: None,
        },
        path,
        &[],
        Span::default(),
    )
}

fn image(
    name: &str,
    args: &crate::prelude::ArgMap,
    context: native::Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let asset = match (a.get("src"), a.get("asset")) {
        (Some(Value::Texture(texture)), _) => Arc::new(media::Asset::from_texture(texture.clone())),
        (Some(Value::Shader(kernel)), _) => Arc::new(media::Asset::from_kernel(kernel.clone())),
        (_, Some(Value::Element(source))) => match source.geometry.as_ref() {
            Geometry::Media { asset, .. } => asset.clone(),
            _ => return Err(format!("{name} requires a supported media source")),
        },
        _ => return Err(format!("{name} requires a supported media source")),
    };
    let fit = parse_fit(&a, name, media::Fit::Fill, false)?;
    sized_element(name, args, context, asset, fit)
}

fn parse_fit(
    a: &Args<'_>,
    name: &str,
    default: media::Fit,
    allow_contain: bool,
) -> Result<media::Fit, String> {
    match a.opt_str("fit")? {
        None => Ok(default),
        Some("fill") => Ok(media::Fit::Fill),
        Some("cover") => Ok(media::Fit::Cover),
        Some("contain") if allow_contain => Ok(media::Fit::Contain),
        Some(fit) => Err(format!("unknown {name} fit '{fit}'")),
    }
}

fn qr_optional_parameters() -> Vec<crate::prelude::Parameter> {
    math::texture::Op::QrCode
        .signature()
        .0
        .into_iter()
        .filter(|(name, _, _)| *name != "data")
        .map(|(name, ty, required)| parameter(name, ty, required))
        .collect()
}

fn icon(
    name: &str,
    args: &crate::prelude::ArgMap,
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

fn qrcode(
    name: &str,
    args: &crate::prelude::ArgMap,
    mut context: native::Context<'_>,
) -> Result<Value, String> {
    let mut qr_args = crate::prelude::ArgMap::new();
    for &param in math::texture::QR_PARAMETERS {
        if let Some(value) = args.get(param) {
            qr_args.insert(param.into(), value.clone());
        }
    }
    let Value::Texture(texture) =
        native::evaluate_configuration(math::texture::Op::QrCode.name(), &qr_args, &mut context)?
    else {
        return Err("QrCode requires a Texture".into());
    };
    let fit = parse_fit(&Args::new(args), name, media::Fit::Contain, true)?;
    sized_element(
        name,
        args,
        context,
        Arc::new(media::Asset::from_texture(texture)),
        fit,
    )
}

fn sized_element(
    name: &str,
    args: &crate::prelude::ArgMap,
    mut context: native::Context<'_>,
    asset: Arc<media::Asset>,
    fit: media::Fit,
) -> Result<Value, String> {
    let a = Args::new(args);
    let part = match (a.opt_str("part")?, a.opt_str("exclude")?) {
        (None, None) => None,
        (Some(_), Some(_)) => return Err("Image accepts either part or exclude".into()),
        (Some(id), None) | (None, Some(id)) => {
            if asset.kind != media::Kind::Svg {
                return Err("Image part and exclude require an SVG file".into());
            }
            let (path, work) = ebi_data::media::svg_part(&asset, id, context.limits.data)?;
            context.charge_work(work)?;
            Some(Arc::new(media::SvgPart {
                path,
                exclude: a.opt("exclude").is_some(),
            }))
        }
    };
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
            part,
        },
        context.module,
        context.identity,
        context.span,
    )
}
