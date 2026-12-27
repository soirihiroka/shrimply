use std::sync::{Arc, Mutex};

use ika_compositing::layers::LayerPixels;
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::{
    ColorMap, ColorModel, color_transform, convert_to_rgba, fill_and_convert_rgba,
    srgb_u8_from_f32, unit_float_to_u8,
};
use shrimply_layered_image_common::pixels::{
    empty_pixels, pack_canvas_rgba_owned, try_vec_zeroed, unpremultiply_rgba_in_place,
};
use tiff::ColorType;
use tiff::decoder::{BufferLayoutPreference, Decoder, DecodingResult};

pub(crate) struct IfdRaster {
    pub(crate) decoder: Arc<Mutex<Decoder<Box<dyn ReadSeek>>>>,
    pub(crate) ifd_index: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) canvas_w: u32,
    pub(crate) canvas_h: u32,
    pub(crate) color_type: ColorType,
    pub(crate) associated_alpha: bool,
    pub(crate) color_map: ColorMap,
    pub(crate) has_icc: bool,
}

#[derive(Clone, Copy)]
struct SampleSpec {
    width: usize,
    height: usize,
    bit_depth: u8,
    samples: usize,
    alpha_channel: Option<usize>,
    associated_alpha: bool,
    linear_float_to_srgb: bool,
}

pub(crate) fn build_color_map(
    color_type: ColorType,
    icc: Option<&[u8]>,
) -> Result<(ColorMap, bool), String> {
    let model = match color_type {
        ColorType::Gray(_) | ColorType::GrayA(_) | ColorType::Multiband { num_samples: 2, .. } => {
            ColorModel::Gray
        }
        ColorType::RGB(_) | ColorType::RGBA(_) | ColorType::YCbCr(_) => ColorModel::Rgb,
        ColorType::CMYK(_) | ColorType::CMYKA(_) => ColorModel::Cmyk,
        other => return Err(format!("unsupported TIFF color type {other:?}")),
    };
    let map = color_transform(model, icc, None, true)?;
    Ok((map, icc.is_some()))
}

impl IfdRaster {
    pub(crate) fn decode(&self) -> Result<LayerPixels, String> {
        if self.width == 0 || self.height == 0 {
            return Ok(empty_pixels());
        }

        let (mut result, layout) = {
            let mut decoder = self
                .decoder
                .lock()
                .map_err(|_| "TIFF decoder lock poisoned".to_string())?;
            decoder
                .seek_to_image(self.ifd_index)
                .map_err(|e| format!("could not seek to TIFF IFD {}: {e}", self.ifd_index))?;
            let mut result = DecodingResult::U8(Vec::new());
            let layout = decoder
                .read_image_to_buffer(&mut result)
                .map_err(|e| format!("could not decode TIFF IFD {}: {e}", self.ifd_index))?;
            if result.as_buffer(0).as_bytes().len() < layout.complete_len {
                return Err(format!(
                    "TIFF IFD {} exceeds decoding buffer limit",
                    self.ifd_index
                ));
            }
            (result, layout)
        };

        let w = self.width as usize;
        let h = self.height as usize;
        let pixel_count = w
            .checked_mul(h)
            .ok_or_else(|| "TIFF layer dimensions overflow".to_string())?;

        // Zero-copy fast path for chunky 8-bit direct sRGB RGBA.
        if let (ColorType::RGBA(8), DecodingResult::U8(bytes)) = (self.color_type, &mut result)
            && layout.planes == 1
            && matches!(self.color_map, ColorMap::SrgbDirect)
            && layout.row_stride.is_none_or(|r| r.get() == w * 4)
            && bytes.len() == pixel_count * 4
        {
            if self.associated_alpha {
                unpremultiply_rgba_in_place(bytes);
            }
            return pack_canvas_rgba_owned(
                self.canvas_w,
                self.canvas_h,
                self.x,
                self.y,
                self.width,
                self.height,
                std::mem::take(bytes),
            );
        }

        let spec = SampleSpec {
            width: w,
            height: h,
            bit_depth: self.color_type.bit_depth(),
            samples: usize::from(self.color_type.num_samples()),
            alpha_channel: match self.color_type {
                ColorType::GrayA(_) | ColorType::Multiband { num_samples: 2, .. } => Some(1),
                ColorType::RGBA(_) => Some(3),
                ColorType::CMYKA(_) => Some(4),
                _ => None,
            },
            associated_alpha: self.associated_alpha,
            linear_float_to_srgb: !self.has_icc
                && !matches!(self.color_type, ColorType::CMYK(_) | ColorType::CMYKA(_)),
        };
        let interleaved = decode_to_u8_interleaved(&result, &layout, spec)?;

        let mut rgba = try_vec_zeroed(pixel_count * 4)?;

        match self.color_type {
            ColorType::Gray(_) => {
                let mut ga = Vec::new();
                ga.try_reserve_exact(pixel_count * 2)
                    .map_err(|e| e.to_string())?;
                for &g in &interleaved {
                    ga.push(g);
                    ga.push(255);
                }
                convert_to_rgba(&self.color_map, &ga, &mut rgba)?;
            }
            ColorType::GrayA(_)
            | ColorType::Multiband { num_samples: 2, .. }
            | ColorType::RGBA(_)
            | ColorType::CMYKA(_) => {
                convert_to_rgba(&self.color_map, &interleaved, &mut rgba)?;
            }
            ColorType::RGB(_) => {
                fill_and_convert_rgba(&self.color_map, &mut rgba, |dst| {
                    for (s, d) in interleaved
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<4>().0)
                    {
                        *d = [s[0], s[1], s[2], 255];
                    }
                })?;
            }
            ColorType::CMYK(_) => {
                let mut cmyka = Vec::new();
                cmyka
                    .try_reserve_exact(pixel_count * 5)
                    .map_err(|e| e.to_string())?;
                for px in interleaved.as_chunks::<4>().0 {
                    cmyka.extend_from_slice(&[px[0], px[1], px[2], px[3], 255]);
                }
                convert_to_rgba(&self.color_map, &cmyka, &mut rgba)?;
            }
            ColorType::YCbCr(_) => {
                fill_and_convert_rgba(&self.color_map, &mut rgba, |dst| {
                    for (s, d) in interleaved
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<4>().0)
                    {
                        let y = f32::from(s[0]);
                        let cb = f32::from(s[1]) - 128.0;
                        let cr = f32::from(s[2]) - 128.0;
                        let r = (y + 1.402 * cr).round().clamp(0.0, 255.0) as u8;
                        let g = (y - 0.344_136 * cb - 0.714_136 * cr)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        let b = (y + 1.772 * cb).round().clamp(0.0, 255.0) as u8;
                        *d = [r, g, b, 255];
                    }
                })?;
            }
            other => return Err(format!("unsupported TIFF color type {other:?}")),
        }

        pack_canvas_rgba_owned(
            self.canvas_w,
            self.canvas_h,
            self.x,
            self.y,
            self.width,
            self.height,
            rgba,
        )
    }
}

fn decode_to_u8_interleaved(
    result: &DecodingResult,
    layout: &BufferLayoutPreference,
    spec: SampleSpec,
) -> Result<Vec<u8>, String> {
    if spec.bit_depth < 8 {
        if !matches!(spec.bit_depth, 1 | 2 | 4) {
            return Err(format!(
                "unsupported sub-byte TIFF bit depth {}",
                spec.bit_depth
            ));
        }
        return match result {
            DecodingResult::U8(buf) => unpack_sub_byte(buf, layout, spec),
            _ => Err("unsupported signed sub-byte TIFF samples".into()),
        };
    }

    match result {
        DecodingResult::U8(buf) => {
            extract_int(buf, 1, u64::from(u8::MAX), 0, layout, spec, u64::from)
        }
        DecodingResult::U16(buf) => {
            extract_int(buf, 2, u64::from(u16::MAX), 8, layout, spec, u64::from)
        }
        DecodingResult::U32(buf) => {
            extract_int(buf, 4, u64::from(u32::MAX), 24, layout, spec, u64::from)
        }
        DecodingResult::U64(buf) => extract_int(buf, 8, u64::MAX, 56, layout, spec, |v| v),
        DecodingResult::F16(buf) => extract_float(buf, 2, layout, spec, |v| v.to_f32()),
        DecodingResult::F32(buf) => extract_float(buf, 4, layout, spec, |v| v),
        DecodingResult::F64(buf) => extract_float(buf, 8, layout, spec, |v| v as f32),
        DecodingResult::I8(buf) => extract_int(buf, 1, u64::from(u8::MAX), 0, layout, spec, |v| {
            u64::from((v as u8) ^ 0x80)
        }),
        DecodingResult::I16(buf) => {
            extract_int(buf, 2, u64::from(u16::MAX), 8, layout, spec, |v| {
                u64::from((v as u16) ^ 0x8000)
            })
        }
        DecodingResult::I32(buf) => {
            extract_int(buf, 4, u64::from(u32::MAX), 24, layout, spec, |v| {
                u64::from((v as u32) ^ 0x8000_0000)
            })
        }
        DecodingResult::I64(buf) => extract_int(buf, 8, u64::MAX, 56, layout, spec, |v| {
            (v as u64) ^ (1u64 << 63)
        }),
    }
}

fn unpack_sub_byte(
    buf: &[u8],
    layout: &BufferLayoutPreference,
    spec: SampleSpec,
) -> Result<Vec<u8>, String> {
    let total = spec
        .width
        .checked_mul(spec.height)
        .and_then(|n| n.checked_mul(spec.samples))
        .ok_or_else(|| "TIFF pixel buffer overflow".to_string())?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|e| e.to_string())?;
    let scale = match spec.bit_depth {
        1 => 255u8,
        2 => 85u8,
        4 => 17u8,
        _ => {
            return Err(format!(
                "unsupported sub-byte TIFF bit depth {}",
                spec.bit_depth
            ));
        }
    };
    let mask = (1u8 << spec.bit_depth) - 1;
    let bps = usize::from(spec.bit_depth);

    if layout.planes > 1 {
        let plane_stride = layout
            .plane_stride
            .map_or(buf.len() / layout.planes, |s| s.get());
        let row_stride = layout
            .row_stride
            .map_or((spec.width * bps).div_ceil(8), |r| r.get());
        for y in 0..spec.height {
            for x in 0..spec.width {
                let bit_off = x * bps;
                let byte_idx = bit_off >> 3;
                let shift = 8 - bps - (bit_off & 7);
                for p in 0..spec.samples {
                    let b = buf
                        .get(p * plane_stride + y * row_stride + byte_idx)
                        .copied()
                        .ok_or_else(|| "truncated planar TIFF buffer".to_string())?;
                    out.push(((b >> shift) & mask) * scale);
                }
            }
        }
    } else {
        let row_stride = layout
            .row_stride
            .map_or((spec.width * spec.samples * bps).div_ceil(8), |r| r.get());
        for y in 0..spec.height {
            let row_start = y * row_stride;
            for i in 0..(spec.width * spec.samples) {
                let bit_off = i * bps;
                let byte_idx = bit_off >> 3;
                let shift = 8 - bps - (bit_off & 7);
                let b = buf
                    .get(row_start + byte_idx)
                    .copied()
                    .ok_or_else(|| "truncated chunky TIFF buffer".to_string())?;
                out.push(((b >> shift) & mask) * scale);
            }
        }
    }
    if spec.associated_alpha
        && let Some(a_idx) = spec.alpha_channel
    {
        for px in out.chunks_exact_mut(spec.samples) {
            let a = px[a_idx];
            if a == 0 {
                for (c, v) in px.iter_mut().enumerate() {
                    if c != a_idx {
                        *v = 0;
                    }
                }
            } else if a < 255 {
                let a16 = u16::from(a);
                for (c, v) in px.iter_mut().enumerate() {
                    if c != a_idx {
                        *v = ((u16::from(*v) * 255 + a16 / 2) / a16).min(255) as u8;
                    }
                }
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy)]
struct SampleLayout {
    planar: bool,
    plane_stride: usize,
    row_stride: usize,
    samples: usize,
}

impl SampleLayout {
    fn from_buffer(
        buf_len: usize,
        elem_bytes: usize,
        layout: &BufferLayoutPreference,
        spec: SampleSpec,
    ) -> Self {
        let planar = layout.planes > 1;
        let (plane_stride, row_stride) = if planar {
            let plane_stride = layout
                .plane_stride
                .map_or(buf_len / layout.planes, |s| s.get() / elem_bytes);
            let row_stride = layout
                .row_stride
                .map_or(spec.width, |r| r.get() / elem_bytes);
            (plane_stride, row_stride)
        } else {
            let row_stride = layout
                .row_stride
                .map_or(spec.width * spec.samples, |r| r.get() / elem_bytes);
            (0, row_stride)
        };
        Self {
            planar,
            plane_stride,
            row_stride,
            samples: spec.samples,
        }
    }

    #[inline]
    fn get<T: Copy>(self, buf: &[T], x: usize, y: usize, c: usize) -> Result<T, String> {
        let idx = if self.planar {
            c * self.plane_stride + y * self.row_stride + x
        } else {
            y * self.row_stride + x * self.samples + c
        };
        buf.get(idx)
            .copied()
            .ok_or_else(|| "truncated TIFF sample buffer".to_string())
    }
}

fn extract_int<T: Copy>(
    buf: &[T],
    elem_bytes: usize,
    max_val: u64,
    shift: u32,
    layout: &BufferLayoutPreference,
    spec: SampleSpec,
    mut to_norm: impl FnMut(T) -> u64,
) -> Result<Vec<u8>, String> {
    let total = spec
        .width
        .checked_mul(spec.height)
        .and_then(|n| n.checked_mul(spec.samples))
        .ok_or_else(|| "TIFF pixel buffer overflow".to_string())?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|e| e.to_string())?;

    let sample = SampleLayout::from_buffer(buf.len(), elem_bytes, layout, spec);
    let unpremul_alpha = if spec.associated_alpha {
        spec.alpha_channel
    } else {
        None
    };

    for y in 0..spec.height {
        for x in 0..spec.width {
            let alpha = match unpremul_alpha {
                Some(a_idx) => Some(to_norm(sample.get(buf, x, y, a_idx)?)),
                None => None,
            };
            for c in 0..spec.samples {
                let v = to_norm(sample.get(buf, x, y, c)?);
                let straight = if unpremul_alpha == Some(c) {
                    v
                } else if let Some(a) = alpha {
                    if a == 0 {
                        0
                    } else if a < max_val {
                        let num = u128::from(v) * u128::from(max_val) + u128::from(a) / 2;
                        (num / u128::from(a)).min(u128::from(max_val)) as u64
                    } else {
                        v
                    }
                } else {
                    v
                };
                out.push((straight >> shift) as u8);
            }
        }
    }

    Ok(out)
}

fn extract_float<T: Copy>(
    buf: &[T],
    elem_bytes: usize,
    layout: &BufferLayoutPreference,
    spec: SampleSpec,
    mut to_f32: impl FnMut(T) -> f32,
) -> Result<Vec<u8>, String> {
    let total = spec
        .width
        .checked_mul(spec.height)
        .and_then(|n| n.checked_mul(spec.samples))
        .ok_or_else(|| "TIFF pixel buffer overflow".to_string())?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|e| e.to_string())?;

    let sample = SampleLayout::from_buffer(buf.len(), elem_bytes, layout, spec);
    let unpremul_alpha = if spec.associated_alpha {
        spec.alpha_channel
    } else {
        None
    };

    for y in 0..spec.height {
        for x in 0..spec.width {
            let alpha_val = match unpremul_alpha {
                Some(a_idx) => Some(to_f32(sample.get(buf, x, y, a_idx)?)),
                None => None,
            };
            for c in 0..spec.samples {
                let v = to_f32(sample.get(buf, x, y, c)?);
                if spec.alpha_channel == Some(c) {
                    out.push(unit_float_to_u8(v));
                } else {
                    let straight = match alpha_val {
                        Some(a) if a > f32::EPSILON && a.is_finite() => v / a,
                        Some(_) => 0.0,
                        None => v,
                    };
                    out.push(srgb_u8_from_f32(straight, spec.linear_float_to_srgb));
                }
            }
        }
    }

    Ok(out)
}
