//! Device-scale glyph geometry and embedded bitmaps for shaped text.

use crate::{
    draw::{self, FillRule, Rect},
    fonts::{
        TextSegment,
        portable::{self, BitmapData, BitmapGlyph, PositionedGlyph},
    },
    gpu::canvas::{Bitmap, CoverageBatch, PreparedFill, VectorTile},
};
use panko::{Color, Vec2};
use shrimply_resource_pipeline::cache::Cache;
use std::{cell::RefCell, sync::Arc};

type CachedGlyph = (PreparedFill, usize);
thread_local! {
    static GLYPHS: RefCell<Cache<(portable::GlyphKey, u32), CachedGlyph>> =
        RefCell::new(Cache::new(8 * 1024 * 1024, 4096));
}

pub enum TextRun {
    Outline {
        fill: PreparedFill,
        coverage: Option<(Rect, VectorTile)>,
    },
    ColorLayer {
        fill: PreparedFill,
        coverage: Option<(Rect, VectorTile)>,
        color: Color,
    },
    Bitmap(Bitmap, Rect),
}

pub struct PreparedParagraph {
    pub scale: f32,
    pub runs: Vec<TextRun>,
}

fn charge(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(bytes)
        .ok_or("text exceeds its glyph outline byte budget")?;
    Ok(())
}

fn push_glyph(
    batch: &mut CoverageBatch,
    path: &[TextSegment],
    scale: f32,
    pos: Vec2,
    remaining: &mut usize,
) -> Result<CachedGlyph, String> {
    let bytes = size_of_val(path);
    charge(remaining, bytes)?;
    let fill = PreparedFill::for_coverage(&draw::outline(path), FillRule::NonZero, scale)?;
    batch.push(&fill, pos)?;
    Ok((fill, bytes))
}

impl PreparedParagraph {
    /// Preserve drawing order around bitmap fallback. A font run issues one
    /// coverage draw irrespective of its glyph count or cache hit rate.
    pub fn new(
        paragraph: &portable::Paragraph,
        scale: f32,
        mut remaining: usize,
    ) -> Result<Self, String> {
        let mut runs = Vec::new();
        let mut batch = CoverageBatch::default();
        let flush = |runs: &mut Vec<_>, batch: &mut CoverageBatch| {
            if let Some(fill) = std::mem::take(batch).finish() {
                runs.push(TextRun::Outline {
                    coverage: fill.coverage_tile(scale),
                    fill,
                });
            }
        };
        GLYPHS.with_borrow_mut(|cache| -> Result<(), String> {
            for group in portable::glyph_runs(paragraph, None) {
                portable::visit_glyphs(&group, |glyph| match glyph {
                    PositionedGlyph::Outline(g) => {
                        let (key, pos) = (
                            (g.key.clone(), scale.to_bits()),
                            Vec2::from_array(g.position),
                        );
                        if let Some(saved) = cache.get(&key) {
                            charge(&mut remaining, saved.1)?;
                            batch.push(&saved.0, pos)
                        } else {
                            let saved = push_glyph(
                                &mut batch,
                                &g.outline_hinted(scale)?,
                                scale,
                                pos,
                                &mut remaining,
                            )?;
                            let bytes = saved.0.retained_bytes();
                            cache.insert(key, Arc::new(saved), bytes);
                            Ok(())
                        }
                    }
                    PositionedGlyph::Raster(g) => {
                        if let Some((bm, units)) = g.bitmap()
                            && !matches!(bm.data, BitmapData::Mask(_))
                        {
                            flush(&mut runs, &mut batch);
                            let ratio = Vec2::new(g.size / bm.ppem_x, g.size / bm.ppem_y);
                            let size = Vec2::new(bm.width as f32, bm.height as f32) * ratio;
                            let mut origin = Vec2::from_array(g.position)
                                + Vec2::new(bm.bearing_x, -bm.bearing_y) * units
                                + Vec2::new(bm.inner_bearing_x, -bm.inner_bearing_y) * ratio;
                            if bm.placement_origin == portable::BitmapOrigin::BottomLeft {
                                origin.y -= size.y;
                            }
                            let rect = Rect::new(
                                origin.to_array().into(),
                                (origin + size).to_array().into(),
                            );
                            runs.push(TextRun::Bitmap(glyph_bitmap(bm, Color::WHITE)?, rect));
                        } else if let Some(layers) = g.colr_layers([1., 1., 1., 1.]) {
                            flush(&mut runs, &mut batch);
                            for layer in layers? {
                                charge(&mut remaining, size_of_val(layer.outline.as_slice()))?;
                                let fill = PreparedFill::for_coverage(
                                    &draw::outline(&layer.outline),
                                    FillRule::NonZero,
                                    scale,
                                )?;
                                runs.push(TextRun::ColorLayer {
                                    coverage: fill.coverage_tile(scale),
                                    fill,
                                    color: Color::from_array(layer.color),
                                });
                            }
                        } else {
                            push_glyph(
                                &mut batch,
                                &g.fallback_outline()?,
                                scale,
                                Vec2::ZERO,
                                &mut remaining,
                            )?;
                        }
                        Ok(())
                    }
                })?;
                flush(&mut runs, &mut batch);
            }
            Ok(())
        })?;
        Ok(Self { scale, runs })
    }
}

pub fn glyph_bitmap(glyph: BitmapGlyph<'_>, color: Color) -> Result<Bitmap, String> {
    let size = [glyph.width, glyph.height];
    match glyph.data {
        BitmapData::Png(bytes) => {
            let raster = crate::image::decode_png(bytes, 1024 * 1024)?;
            Bitmap::new(raster.size(), raster.rgba8()?)
        }
        BitmapData::Bgra(bytes) => {
            let mut rgba = bytes.to_vec();
            for px in rgba.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            Bitmap::from_premultiplied(size, rgba)
        }
        BitmapData::Mask(mask) => {
            let [r, g, b] = color.to_rgb_array().map(|v| (v * 255.0).round() as u8);
            let alpha = mask
                .decode(size[0], size[1])
                .map_err(|e| format!("font bitmap: {e:?}"))?;
            let mut rgba = Vec::with_capacity(alpha.len() * 4);
            rgba.extend(alpha.into_iter().flat_map(|a| [r, g, b, a]));
            Bitmap::new(size, rgba)
        }
    }
}
