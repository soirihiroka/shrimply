//! System glyph coverage for Ika UI text. Parley supplies all glyphs and
//! positions. Core Text applies the system font's device-scale smoothing.
use super::{Rect, SystemRaster, TextRun, portable};
use crate::gpu::canvas::GlyphMask;
use objc2_app_kit::{
    NSFont, NSFontWeightBold, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_core_text::{CTFont, CTFontOrientation};
use std::ptr::NonNull;

pub(super) fn system_glyphs<B: portable::Brush>(
    group: &portable::GlyphRun<'_, B>,
    scale: f32,
    raster: SystemRaster,
    remaining: &mut usize,
) -> Result<Option<TextRun>, String> {
    let run = group.run();
    let max_dimension = 8192;
    if group.advance() * scale > max_dimension as f32 || !portable::is_system_face(group) {
        return Ok(None);
    }
    // SAFETY: NSFontWeight values are immutable AppKit constants.
    let weight = unsafe {
        match run.font_attrs().weight.value() {
            400. => NSFontWeightRegular,
            510. => NSFontWeightMedium,
            590. => NSFontWeightSemibold,
            700. => NSFontWeightBold,
            _ => return Ok(None),
        }
    };
    let font = NSFont::systemFontOfSize_weight(f64::from(run.font_size()), weight);
    let font: &CTFont = (*font).as_ref();
    let mut ids = Vec::new();
    let mut positions = Vec::new();
    let max_count = *remaining / size_of::<(u16, CGPoint, CGRect, CGSize)>();
    for glyph in group.positioned_glyphs() {
        if ids.len() >= max_count {
            return Ok(None);
        }
        let Ok(id) = u16::try_from(glyph.id) else {
            return Ok(None);
        };
        if id == 0 {
            return Ok(None);
        }
        ids.push(id);
        positions.push(CGPoint::new(f64::from(glyph.x), -f64::from(glyph.y)));
    }
    let count = ids.len();
    if count == 0 {
        return Ok(None);
    }
    let glyphs = NonNull::from(ids.as_mut_slice()).cast();
    let mut rects = vec![CGRect::default(); count];
    let mut advances = vec![CGSize::default(); count];
    // SAFETY: the retained font and the glyph and output buffers live through
    // both calls. Each buffer has exactly count elements.
    let units_per_point = unsafe {
        font.bounding_rects_for_glyphs(
            CTFontOrientation::Horizontal,
            glyphs,
            rects.as_mut_ptr(),
            count as isize,
        );
        font.advances_for_glyphs(
            CTFontOrientation::Horizontal,
            glyphs,
            advances.as_mut_ptr(),
            count as isize,
        );
        f64::from(font.units_per_em()) / f64::from(run.font_size())
    };
    let mut left = f64::INFINITY;
    let mut bottom = f64::INFINITY;
    let mut right = f64::NEG_INFINITY;
    let mut top = f64::NEG_INFINITY;
    let mut adjustment = f64::from(raster.phase);
    for ((pos, bbox), advance) in positions.iter_mut().zip(rects).zip(advances) {
        // HarfRust rounds variable advances to font units. Restore the
        // fractional part without replacing kerning or cluster positions.
        pos.x += adjustment;
        adjustment += advance.width - (advance.width * units_per_point).round() / units_per_point;
        left = left.min(pos.x + bbox.origin.x);
        bottom = bottom.min(pos.y + bbox.origin.y);
        right = right.max(pos.x + bbox.origin.x + bbox.size.width);
        top = top.max(pos.y + bbox.origin.y + bbox.size.height);
    }
    // A centered line of one run was aligned with the rounded width.
    // Keep its midpoint fixed when restoring the fractional advances.
    let shift = if raster.centered {
        (adjustment - f64::from(raster.phase)) * 0.5
    } else {
        0.
    };
    let scale = f64::from(scale);
    let x = ((left - shift) * scale).floor() - 1.;
    let y = (bottom * scale).floor() - 1.;
    let w = (((right - shift) * scale).ceil() + 1. - x) as usize;
    let h = ((top * scale).ceil() + 1. - y) as usize;
    if w > max_dimension || h > max_dimension || w * h * 4 > *remaining {
        return Ok(None);
    }
    for p in &mut positions {
        p.x -= x / scale + shift;
        p.y -= y / scale;
    }
    let mut pixels = vec![0u8; w * h * 4];
    // SAFETY: the color space identifier is a system constant. The context
    // borrows the entire RGBA allocation until it is dropped below.
    let space =
        CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).ok_or("missing sRGB")?;
    let ctx = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            w,
            h,
            8,
            4 * w,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .ok_or("create system glyph context")?;
    let c = Some(&*ctx);
    CGContext::scale_ctm(c, scale, scale);
    CGContext::set_allows_font_smoothing(c, true);
    CGContext::set_should_smooth_fonts(c, true);
    CGContext::set_allows_font_subpixel_positioning(c, true);
    CGContext::set_should_subpixel_position_fonts(c, true);
    CGContext::set_allows_font_subpixel_quantization(c, true);
    CGContext::set_should_subpixel_quantize_fonts(c, true);
    // Core Text's coverage depends on the fill ink. Alpha is applied
    // separately by the GPU when compositing the cached mask.
    let ink = raster.smoothing;
    CGContext::set_rgb_fill_color(c, ink.r.into(), ink.g.into(), ink.b.into(), 1.);
    // SAFETY: ids and positions contain the same nonzero number of elements.
    unsafe {
        font.draw_glyphs(
            glyphs,
            NonNull::from(positions.as_mut_slice()).cast(),
            count,
            &ctx,
        )
    };
    drop(ctx);
    let bounds = Rect::new(
        [
            (x / scale) as f32 - raster.phase,
            ((-y - h as f64) / scale) as f32,
        ]
        .into(),
        [
            ((x + w as f64) / scale) as f32 - raster.phase,
            (-y / scale) as f32,
        ]
        .into(),
    );
    let coverage = pixels.as_chunks::<4>().0.iter().map(|px| px[3]).collect();
    let mask = GlyphMask::new([w as u32, h as u32], coverage)?;
    *remaining -= w * h;
    Ok(Some(TextRun::System(mask, bounds)))
}
