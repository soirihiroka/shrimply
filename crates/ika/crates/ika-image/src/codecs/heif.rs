//! HEIF and AVIF share the same Rust container, grid, crop, alpha and transform decoder.
use super::DecodeLimits;
use crate::{PixelData, Raster, RgbProfile};
use imgalifier_heif::{
    CodecBackend, Colr, Decoder, FourCc, Limits, Property, YuvImage,
    hevc::{
        HevcBackend, HevcConfig,
        nal::{NalHeader, NalUnitType, split_annex_b, unescape_rbsp},
        params::Sps,
    },
};

// Allow for decoded planes, composed RGBA, and color conversion.
const WORKING_BYTES_PER_PIXEL: usize = 48;

pub(super) fn decode(bytes: &[u8], budget: DecodeLimits) -> Result<Raster, String> {
    let max_pixels = budget.pixel_budget(WORKING_BYTES_PER_PIXEL);
    let limits = Limits {
        max_pixels: max_pixels as u64,
        max_item_bytes: super::MAX_SOURCE_BYTES.min(budget.max_bytes),
        max_threads: if cfg!(target_arch = "wasm32") { 1 } else { 0 },
        ..Default::default()
    };
    let hevc =
        Decoder::new(bytes, BoundedHevc(max_pixels as u64), limits).map_err(|e| e.to_string())?;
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
            budget,
        )
    } else {
        render(hevc, budget)
    }
}

struct BoundedHevc(u64);

impl CodecBackend for BoundedHevc {
    fn handles(&self, item_type: FourCc) -> bool {
        HevcBackend::default().handles(item_type)
    }

    fn decode(&self, config: &[u8], payload: &[u8]) -> imgalifier_heif::Result<YuvImage> {
        // HEIF display dimensions can differ from the HEVC coded dimensions.
        // Check the parameter sets before the backend allocates its picture.
        {
            let stream = HevcConfig::parse(config)?.annex_b(payload)?;
            for nal in split_annex_b(&stream) {
                let header = NalHeader::parse(nal)?;
                if header.unit_type.is_slice() {
                    break;
                }
                if header.unit_type == NalUnitType::Sps {
                    let sps = Sps::parse(&unescape_rbsp(&nal[2..]))?;
                    if u64::from(sps.pic_width_in_luma_samples)
                        * u64::from(sps.pic_height_in_luma_samples)
                        > self.0
                    {
                        return Err(imgalifier_heif::Error::LimitExceeded(
                            "HEVC coded image size",
                        ));
                    }
                }
            }
        }
        HevcBackend::default().decode(config, payload)
    }

    fn alpha_honors_range(&self) -> bool {
        HevcBackend::default().alpha_honors_range()
    }
}

fn render(decoder: Decoder<'_, impl CodecBackend>, budget: DecodeLimits) -> Result<Raster, String> {
    let info = decoder.info().map_err(|e| e.to_string())?;
    budget.check_size([info.width, info.height], WORKING_BYTES_PER_PIXEL)?;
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
    budget.check_size([image.width, image.height], WORKING_BYTES_PER_PIXEL)?;
    Raster::new(
        [image.width, image.height],
        PixelData::Rgba8(image.data.into()),
        color_space,
    )
}
