//! HEIF and AVIF share the same Rust container, grid, crop, alpha and transform decoder.
use imgalifier_heif::{CodecBackend, Colr, Decoder, Limits, Property, hevc::HevcBackend};
use crate::{PixelData, Raster, RgbProfile};

pub(super) fn decode(bytes: &[u8], max_pixels: usize) -> Result<Raster, String> {
    let max_pixels = max_pixels.min(super::MAX_PIXELS);
    let limits = Limits {
        max_pixels: max_pixels as u64,
        max_item_bytes: super::MAX_SOURCE_BYTES,
        ..Default::default()
    };
    let hevc = Decoder::new(bytes, HevcBackend::default(), limits).map_err(|e| e.to_string())?;
    let container = hevc.container();
    let avif = [*b"avif", *b"avis"]
        .into_iter()
        .any(|brand| container.has_brand(brand));
    let heif = [
        *b"mif1", *b"msf1", *b"mif2", *b"heic", *b"heix", *b"heim", *b"heis", *b"hevc", *b"hevx",
        *b"hevm", *b"hevs",
    ]
    .into_iter()
    .any(|brand| container.has_brand(brand));
    if !heif && !avif {
        return Err("ISO media file is not a HEIF or AVIF image".into());
    }
    if avif
        || (container
            .items
            .iter()
            .any(|item| item.item_type == *b"av01")
            && !container
                .items
                .iter()
                .any(|item| matches!(&item.item_type, b"hvc1" | b"hev1")))
    {
        drop(hevc);
        let backend = imgalifier_avif::Av1Backend {
            max_pixels: max_pixels as u32,
            ..Default::default()
        };
        render(
            Decoder::new(bytes, backend, limits).map_err(|e| e.to_string())?,
            max_pixels,
        )
    } else {
        render(hevc, max_pixels)
    }
}

fn render(
    decoder: Decoder<'_, impl CodecBackend>,
    max_pixels: usize,
) -> Result<Raster, String> {
    let info = decoder.info().map_err(|e| e.to_string())?;
    super::validate_size([info.width, info.height], max_pixels)?;
    let container = decoder.container();
    let color_space = container
        .primary()
        .ok()
        .and_then(|primary| {
            let properties = || container.item_properties(primary);
            properties()
                .find_map(|(property, _)| match property {
                    Property::Colr(Colr::Icc(bytes)) => RgbProfile::from_icc(bytes),
                    _ => None,
                })
                .or_else(|| {
                    properties().find_map(|(property, _)| {
                        let Property::Colr(Colr::Nclx {
                            primaries,
                            transfer,
                            ..
                        }) = property
                        else {
                            return None;
                        };
                        RgbProfile::from_cicp(*primaries, *transfer)
                    })
                })
        })
        .unwrap_or(RgbProfile::Srgb);
    let image = decoder.decode_primary().map_err(|e| e.to_string())?;
    super::validate_size([image.width, image.height], max_pixels)?;
    Raster::new(
        [image.width, image.height],
        PixelData::Rgba8(image.data.into()),
        color_space,
    )
}
