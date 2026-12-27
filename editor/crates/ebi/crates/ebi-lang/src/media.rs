//! Native image elements share layout and source watching with other elements.
use crate::{
    native,
    prelude::{Builtin, corner_radius_parameter, element_parameters, parameter, register_builtins},
};
use ebi_core::{args::Args, *};
use std::sync::{Arc, OnceLock};

pub(crate) fn register(output: &mut Vec<Builtin>) {
    let fit = || Type::string_choices(["fill", "cover"]);
    let base = || {
        let mut p = element_parameters();
        p.push(corner_radius_parameter());
        p
    };
    let qr_doc: &'static str = {
        static DOC: OnceLock<String> = OnceLock::new();
        DOC.get_or_init(|| {
            let params = math::texture::Op::QrCode
                .documentation()
                .split_once('\n')
                .map_or("", |(_, rest)| rest);
            format!(
                "Render a QR code from UTF-8 text as a crisp image element. Defaults to fit=\"contain\" to keep modules square and scannable.\n{params}"
            )
        })
        .as_str()
    };
    let qr_options = math::texture::Op::QrCode
        .signature()
        .0
        .into_iter()
        .filter(|(name, _, _)| *name != "data")
        .map(|(name, ty, required)| parameter(name, ty, required));
    register_builtins! { output;
        source "Image"("src": Type::union_of([Type::String, Type::Texture, Type::Shader]), ..base(), ?"fit": fit(), ?"part": Type::String, ?"exclude": Type::String)
            -> Type::Element, image, r#"Render an image or texture. Use fit="cover" for a centered crop. For SVG images, use part or exclude with a single node id, preserving the original frame."#;
        source "Inochi2D"("src": Type::String, ..base(), ?"keys": Type::list(Type::record([("at",Type::duration()),("name",Type::String),("x",Type::number()),("y",Type::number())])), ?"physics": Type::Bool, ?"switches": Type::list(Type::record([("at",Type::duration()),("node",Type::String),("enabled",Type::Bool)])))
            -> Type::Element, image, "Draw a tracked .inp or .inx puppet. Key any parameter by name with {at, name, x, y}. Physics switches take {at, node, enabled}, using * for all drivers. Times are relative to the element.";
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
        pure "QrCode"("data": Type::String, ..base(), ..qr_options, ?"fit": media::Fit::ty())
            -> Type::Element, qrcode, qr_doc;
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
            media::Kind::Inochi2D => "Inochi2D",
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
    let fit = a.parsed("fit", media::Fit::Fill, media::Fit::parse)?;
    if fit == media::Fit::Contain {
        return Err(format!("unknown {name} fit 'contain'"));
    }
    sized_element(name, args, context, asset, fit)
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
    let op = math::texture::Op::QrCode;
    let Value::Texture(texture) = op.evaluate(args, |cost| context.charge_cost(op.name(), cost))?
    else {
        unreachable!("QrCode always produces a Texture");
    };
    let fit = Args::new(args).parsed("fit", media::Fit::Contain, media::Fit::parse)?;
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
