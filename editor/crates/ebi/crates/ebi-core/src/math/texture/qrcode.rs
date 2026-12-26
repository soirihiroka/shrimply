//! ISO/IEC 18004 QR code raster generation backed by `qrcodegen`.
use super::*;
use qrcodegen::{Mask, QrCode, QrCodeEcc, QrSegment, Version};

const MAX_DATA_BYTES: usize = 7089;
const MAX_MASK: usize = 7;

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
    pub enum ErrorCorrection ("QR error correction level") {
        Low => "L",
        #[default]
        Medium => "M",
        Quartile => "Q",
        High => "H",
    }
}

impl ErrorCorrection {
    fn into_ecc(self) -> QrCodeEcc {
        match self {
            Self::Low => QrCodeEcc::Low,
            Self::Medium => QrCodeEcc::Medium,
            Self::Quartile => QrCodeEcc::Quartile,
            Self::High => QrCodeEcc::High,
        }
    }
}

#[derive(Serialize)]
pub(super) struct Spec<'a> {
    data: &'a str,
    ec: ErrorCorrection,
    quiet_zone: u32,
    module_size: u32,
    version: Option<u8>,
    mask: Option<u8>,
    boost_ec: bool,
    dark: [u8; 4],
    light: [u8; 4],
}

pub(super) fn signature() -> Signature {
    let n = Type::number();
    vec![
        ("data", Type::String, true),
        ("ec", ErrorCorrection::ty(), false),
        ("quiet_zone", n.clone(), false),
        ("dark", Type::Color, false),
        ("light", Type::Color, false),
        ("module_size", n.clone(), false),
        ("version", n.clone(), false),
        ("mask", n, false),
        ("boost_ec", Type::Bool, false),
    ]
}

impl<'a> Spec<'a> {
    pub(super) fn parse(args: &'a Arguments) -> Result<Self, String> {
        let a = Args::named(args, "Texture.qr_code");
        let data = a.str("data")?;
        if data.len() > MAX_DATA_BYTES {
            return Err(format!(
                "Texture.qr_code data length ({}) exceeds the maximum QR code capacity ({MAX_DATA_BYTES})",
                data.len()
            ));
        }
        Ok(Self {
            data,
            ec: a.parsed("ec", ErrorCorrection::default(), ErrorCorrection::parse)?,
            quiet_zone: a.usize_in("quiet_zone", 0, MAX_TEXTURE_DIMENSION as usize / 2, 4)? as u32,
            module_size: a.usize_in("module_size", 1, MAX_TEXTURE_DIMENSION as usize, 1)? as u32,
            version: a
                .opt_usize_in(
                    "version",
                    usize::from(Version::MIN.value()),
                    usize::from(Version::MAX.value()),
                )?
                .map(|v| v as u8),
            mask: a.opt_usize_in("mask", 0, MAX_MASK)?.map(|m| m as u8),
            boost_ec: a.bool_or("boost_ec", false)?,
            dark: a.color_or("dark", "#000000")?.rgba8()?,
            light: a.color_or("light", "#ffffff")?.rgba8()?,
        })
    }

    pub(super) fn key(&self) -> Result<String, String> {
        crate::digest_json(&(Op::QrCode, self)).map_err(|e| format!("texture cache key: {e}"))
    }

    fn budget(&self, modules: u32) -> Result<(u32, usize, usize, usize), String> {
        let pixel_size = self
            .quiet_zone
            .checked_mul(2)
            .and_then(|pad| pad.checked_add(modules))
            .and_then(|total| total.checked_mul(self.module_size))
            .ok_or("Texture.qr_code dimensions overflow u32")?;
        let bytes = texture_bytes(pixel_size, pixel_size)?;
        let row_bytes = checked_product(pixel_size as usize, 4)?;
        // `publish` converts `Vec<u8>` into `Arc<[u8]>`, plus two row scratch buffers.
        let peak_bytes = checked_product(bytes, 2)?
            .checked_add(checked_product(row_bytes, 2)?)
            .ok_or("Texture.qr_code resource budget overflow")?;
        let mask_passes = if self.mask.is_some() { 1 } else { 8 };
        let encode_work = checked_product(modules as usize, modules as usize)?
            .checked_mul(mask_passes)
            .ok_or("Texture.qr_code work count overflow")?;
        Ok((pixel_size, bytes, peak_bytes, encode_work))
    }

    pub(super) fn generate(
        &self,
        mut charge: impl FnMut(Cost) -> Result<(), String>,
    ) -> Result<Value, String> {
        // Validate minimum dimensions and reserve upfront encoding work before calling qrcodegen.
        let min_modules = u32::from(self.version.unwrap_or(Version::MIN.value())) * 4 + 17;
        let upfront = self.budget(min_modules)?;
        charge(Cost {
            work: upfront.3,
            bytes: upfront.2,
            output_bytes: upfront.1,
        })?;

        let segments = QrSegment::make_segments(self.data);
        let (min_ver, max_ver) = match self.version {
            Some(v) => (Version::new(v), Version::new(v)),
            None => (Version::MIN, Version::MAX),
        };
        let qr = QrCode::encode_segments_advanced(
            &segments,
            self.ec.into_ecc(),
            min_ver,
            max_ver,
            self.mask.map(Mask::new),
            self.boost_ec,
        )
        .map_err(|_| match self.version {
            Some(v) => format!(
                "Texture.qr_code data is too long for version {v} at error correction level {}",
                self.ec.name()
            ),
            None => format!(
                "Texture.qr_code data exceeds maximum QR code capacity at error correction level {}",
                self.ec.name()
            ),
        })?;

        let modules = qr.size() as u32;
        let (pixel_size, bytes, peak_bytes, encode_work) = if modules == min_modules {
            upfront
        } else {
            self.budget(modules)?
        };
        let total_work = (bytes / 4)
            .checked_add(encode_work)
            .ok_or("Texture.qr_code work count overflow")?;
        charge(Cost {
            work: total_work.saturating_sub(upfront.3),
            bytes: peak_bytes,
            output_bytes: bytes,
        })?;

        let light_row = self.light.repeat(pixel_size as usize);
        let dark_module = self.dark.repeat(self.module_size as usize);
        let mut pixels = Vec::with_capacity(bytes);
        let border_rows = self.quiet_zone as usize * self.module_size as usize;
        for _ in 0..border_rows {
            pixels.extend_from_slice(&light_row);
        }

        let mut row = vec![0u8; light_row.len()];
        for my in 0..modules {
            row.copy_from_slice(&light_row);
            for mx in 0..modules {
                if qr.get_module(mx as i32, my as i32) {
                    let start = (self.quiet_zone + mx) as usize * dark_module.len();
                    row[start..start + dark_module.len()].copy_from_slice(&dark_module);
                }
            }
            for _ in 0..self.module_size {
                pixels.extend_from_slice(&row);
            }
        }

        for _ in 0..border_rows {
            pixels.extend_from_slice(&light_row);
        }

        publish([pixel_size, pixel_size], pixels)
    }
}
