//! HEIF and AVIF share the same Rust container, grid, crop, alpha and transform decoder.
use super::{COLOR_WORKING_BYTES_PER_PIXEL, DecodeLimits};
use crate::{PixelData, Raster, RgbProfile};
use imgalifier_heif::{
    CodecBackend, Colr, Decoder, FourCc, Limits, Property, YuvImage,
    hevc::{
        HevcBackend, HevcConfig,
        nal::{NalHeader, NalUnitType, split_annex_b, unescape_rbsp},
        params::Sps,
    },
};

pub(super) struct Heif<'a> {
    bytes: &'a [u8],
    hevc: Decoder<'a, BoundedHevc>,
    avif: bool,
    limits: Limits,
    budget: DecodeLimits,
}

impl<'a> Heif<'a> {
    pub(super) fn open(bytes: &'a [u8], budget: DecodeLimits) -> Result<Self, String> {
        let limits = Limits {
            max_pixels: budget.pixel_budget(COLOR_WORKING_BYTES_PER_PIXEL) as u64,
            max_item_bytes: super::MAX_SOURCE_BYTES.min(budget.max_bytes),
            max_threads: if cfg!(target_arch = "wasm32") { 1 } else { 0 },
            ..Default::default()
        };
        let hevc = Decoder::new(bytes, BoundedHevc(limits.max_pixels), limits)
            .map_err(|e| e.to_string())?;
        let container = hevc.container();
        let avif_brand = [*b"avif", *b"avis"]
            .into_iter()
            .any(|brand| container.has_brand(brand));
        let heif_brand = [
            *b"mif1", *b"msf1", *b"mif2", *b"heic", *b"heix", *b"heim", *b"heis", *b"hevc",
            *b"hevx", *b"hevm", *b"hevs",
        ]
        .into_iter()
        .any(|brand| container.has_brand(brand));
        if !heif_brand && !avif_brand {
            return Err("ISO media file is not a HEIF or AVIF image".into());
        }
        let avif = avif_brand
            || (container.primary_item.is_none()
                && container
                    .sequence
                    .as_ref()
                    .is_some_and(|frame| frame.codec == *b"av01"))
            || (container
                .items
                .iter()
                .any(|item| item.item_type == *b"av01")
                && !container
                    .items
                    .iter()
                    .any(|item| matches!(&item.item_type, b"hvc1" | b"hev1")));
        Ok(Self {
            bytes,
            hevc,
            avif,
            limits,
            budget,
        })
    }

    pub(super) fn extension(&self) -> &'static str {
        if self.avif { "avif" } else { "heic" }
    }

    pub(super) fn dimensions(&self) -> Result<[u32; 2], String> {
        dimensions(&self.hevc, self.budget)
    }

    pub(super) fn decode(self) -> Result<Raster, String> {
        if self.avif {
            drop(self.hevc);
            let backend = imgalifier_avif::Av1Backend {
                max_pixels: self.limits.max_pixels as u32,
                ..Default::default()
            };
            render(
                Decoder::new(self.bytes, backend, self.limits).map_err(|e| e.to_string())?,
                self.budget,
            )
        } else {
            render(self.hevc, self.budget)
        }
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

fn dimensions(
    decoder: &Decoder<'_, impl CodecBackend>,
    budget: DecodeLimits,
) -> Result<[u32; 2], String> {
    let info = decoder.info().map_err(|e| e.to_string())?;
    let size = [info.width, info.height];
    budget.check_size(size, COLOR_WORKING_BYTES_PER_PIXEL)?;
    Ok(size)
}

fn render(decoder: Decoder<'_, impl CodecBackend>, budget: DecodeLimits) -> Result<Raster, String> {
    dimensions(&decoder, budget)?;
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
    budget.check_size([image.width, image.height], COLOR_WORKING_BYTES_PER_PIXEL)?;
    Raster::new(
        [image.width, image.height],
        PixelData::Rgba8(image.data.into()),
        color_space,
    )
}
