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

struct CachedGlyph {
    fill: PreparedFill,
    outline_bytes: usize,
}

type GlyphCache = Cache<(portable::GlyphKey, u32), CachedGlyph>;
thread_local! {
    static GLYPHS: RefCell<GlyphCache> = RefCell::new(Cache::new(8 * 1024 * 1024, 4096));
}

pub enum TextRun {
    Outline {
        fill: PreparedFill,
        coverage: Option<(Rect, VectorTile)>,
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

impl CachedGlyph {
    fn new(path: &[TextSegment], scale: f32, remaining: &mut usize) -> Result<Self, String> {
        let outline_bytes = size_of_val(path);
        charge(remaining, outline_bytes)?;
        let fill = PreparedFill::for_coverage(&draw::outline(path), FillRule::NonZero, scale)?;
        Ok(Self {
            fill,
            outline_bytes,
        })
    }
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
                portable::visit_glyphs(&group, |glyph| {
                    match glyph {
                        PositionedGlyph::Outline(glyph) => {
                            let key = (glyph.key.clone(), scale.to_bits());
                            let position = Vec2::from_array(glyph.position);
                            if let Some(saved) = cache.get(&key) {
                                charge(&mut remaining, saved.outline_bytes)?;
                                batch.push(&saved.fill, position)?;
                            } else {
                                let saved =
                                    CachedGlyph::new(&glyph.outline()?, scale, &mut remaining)?;
                                batch.push(&saved.fill, position)?;
                                let bytes = saved.fill.retained_bytes();
                                cache.insert(key, Arc::new(saved), bytes);
                            }
                        }
                        PositionedGlyph::Raster(glyph) => {
                            if let Some((bitmap, units_scale)) = glyph.bitmap()
                                && !matches!(bitmap.data, BitmapData::Mask(_))
                            {
                                flush(&mut runs, &mut batch);
                                let ratio = Vec2::new(
                                    glyph.size / bitmap.ppem_x,
                                    glyph.size / bitmap.ppem_y,
                                );
                                let size =
                                    Vec2::new(bitmap.width as f32, bitmap.height as f32) * ratio;
                                let mut origin = Vec2::from_array(glyph.position)
                                    + Vec2::new(bitmap.bearing_x, -bitmap.bearing_y) * units_scale
                                    + Vec2::new(bitmap.inner_bearing_x, -bitmap.inner_bearing_y)
                                        * ratio;
                                if bitmap.placement_origin == portable::BitmapOrigin::BottomLeft {
                                    origin.y -= size.y;
                                }
                                runs.push(TextRun::Bitmap(
                                    glyph_bitmap(bitmap, Color::WHITE)?,
                                    Rect::new(
                                        origin.to_array().into(),
                                        (origin + size).to_array().into(),
                                    ),
                                ));
                            } else {
                                let fallback = CachedGlyph::new(
                                    &glyph.fallback_outline()?,
                                    scale,
                                    &mut remaining,
                                )?;
                                batch.push(&fallback.fill, Vec2::ZERO)?;
                            }
                        }
                    }
                    Ok(())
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
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Bitmap::from_premultiplied(size, rgba)
        }
        BitmapData::Mask(mask) => {
            let [r, g, b] = color
                .to_rgb_array()
                .map(|value| (value * 255.0).round() as u8);
            let alpha = mask
                .decode(size[0], size[1])
                .map_err(|error| format!("font bitmap: {error:?}"))?;
            let mut rgba = Vec::with_capacity(alpha.len() * 4);
            for a in alpha {
                rgba.extend_from_slice(&[r, g, b, a]);
            }
            Bitmap::new(size, rgba)
        }
    }
}
