//! Device-scale glyph geometry and embedded bitmaps for shaped text.

use crate::{
    draw::{self, FillRule, Rect},
    fonts::{
        TextSegment,
        portable::{self, BitmapData, BitmapGlyph, PositionedGlyph},
        typography::SubpixelOrder,
    },
    gpu::canvas::{Bitmap, Canvas, CoverageBatch, ImageSampling, PreparedFill},
};
use panko::{Color, Vec2};
use shrimply_resource_pipeline::cache::Cache;
use std::{cell::RefCell, sync::Arc};

#[cfg(target_os = "macos")]
mod macos;

type CachedGlyph = (PreparedFill, usize);
thread_local! {
    static GLYPHS: RefCell<Cache<(portable::GlyphKey, u32), CachedGlyph>> =
        RefCell::new(Cache::new(8 * 1024 * 1024, 4096));
}

enum TextRun {
    Outline(PreparedFill),
    ColorLayer {
        fill: PreparedFill,
        color: Color,
    },
    Bitmap(Bitmap, Rect),
    #[cfg(any(target_os = "macos", target_os = "android"))]
    System(crate::gpu::canvas::GlyphMask, Rect),
}

#[derive(Clone, Copy, PartialEq)]
struct SystemRaster {
    smoothing: Color,
    phase: f32,
    centered: bool,
}

pub const GLYPH_BUDGET: usize = 64 * 1024 * 1024;

pub struct PreparedParagraph {
    scale: f32,
    runs: Vec<TextRun>,
    system: Option<SystemRaster>,
}

/// Glyph geometry for one visible region. Reset when the styled layout changes.
#[derive(Default)]
pub struct StyledCache {
    visible_y: Option<[f32; 2]>,
    scale: f32,
    runs: Vec<(Color, PreparedParagraph)>,
}

fn charge(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(bytes)
        .ok_or("text exceeds its glyph byte budget")?;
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
    let fill = PreparedFill::new(&draw::outline(path), FillRule::NonZero, scale)?;
    batch.push(&fill, pos)?;
    Ok((fill, bytes))
}

pub enum RasterPaint {
    Bitmap(Bitmap, Rect),
    Layers(Vec<portable::ColorLayer>),
    Outline(Vec<TextSegment>),
}

impl RasterPaint {
    pub fn resolve(g: &portable::RasterGlyph<'_>) -> Result<Self, String> {
        if let Some((bm, units)) = g.bitmap()
            && !matches!(bm.data, BitmapData::Mask(_))
        {
            let rect = bitmap_bounds(g, &bm, units);
            Ok(Self::Bitmap(glyph_bitmap(bm, Color::WHITE)?, rect))
        } else if let Some(layers) = g.colr_layers([1.; 4]) {
            layers.map(Self::Layers)
        } else {
            g.fallback_outline().map(Self::Outline)
        }
    }
}

#[derive(Clone, Copy)]
pub enum TextPaint {
    All,
    /// UI label with a backing scale independent of transient animation.
    System {
        scale: f32,
        dark: bool,
        phase: f32,
        blend: crate::gpu::canvas::GlyphBlend,
    },
    Subpixel(SubpixelOrder, Color),
    ColorGlyphs,
}

// Cache device-resolution coverage for UI labels. A moving label then needs
// one tinted quad per run, without recomputing winding in the fragment shader.
#[cfg(target_os = "android")]
fn glyph_mask(
    fill: &PreparedFill,
    scale: f32,
    remaining: &mut usize,
) -> Result<Option<TextRun>, String> {
    use ab_glyph_rasterizer::{Rasterizer, point};
    let bounds = fill.bounds();
    // Include transparent texels for bilinear sampling during translations.
    let min = (Vec2::from_array(bounds.min.to_array()) * scale).floor() - Vec2::ONE;
    let max = (Vec2::from_array(bounds.max.to_array()) * scale).ceil() + Vec2::ONE;
    let size = (max - min).as_uvec2();
    let limit = crate::gpu::wgpu::Limits::downlevel_defaults().max_texture_dimension_2d;
    if size.min_element() == 0 || size.max_element() > limit {
        return Ok(None);
    }
    let [w, h] = size.to_array().map(|v| v as usize);
    if w * h > *remaining {
        return Ok(None);
    }
    *remaining -= w * h;
    let mut raster = Rasterizer::new(w, h);
    let local = |x: f32, y: f32| point(x * scale - min.x, y * scale - min.y);
    for &[x, y, u, v] in fill.edges() {
        raster.draw_line(local(x, y), local(u, v));
    }
    let mut pixels = vec![0; w * h];
    raster.for_each_pixel(|i, coverage| pixels[i] = (coverage * f32::from(u8::MAX)).round() as u8);
    let mask = crate::gpu::canvas::GlyphMask::new(size.to_array(), pixels)?;
    let bounds = Rect::new(
        (min / scale).to_array().into(),
        (max / scale).to_array().into(),
    );
    Ok(Some(TextRun::System(mask, bounds)))
}

impl PreparedParagraph {
    pub fn draw(
        paragraph: &portable::Layout<impl portable::Brush>,
        cache: &RefCell<Option<Self>>,
        canvas: &Canvas,
        color: Color,
        paint: TextPaint,
        mut max_bytes: usize,
    ) -> Result<(), String> {
        let system = match paint {
            TextPaint::System {
                dark, phase, blend, ..
            } => {
                let smoothing = match blend {
                    crate::gpu::canvas::GlyphBlend::Tinted(_) => color.with_alpha(1.),
                    _ if dark => Color::WHITE,
                    _ => Color::BLACK,
                };
                let centered = paragraph.alignment() == Some(portable::Alignment::Center)
                    && paragraph.lines().all(|line| line.len() == 1);
                Some(SystemRaster {
                    smoothing,
                    phase,
                    centered,
                })
            }
            _ => None,
        };
        Self::draw_with(cache, canvas, color, paint, system, |scale| {
            Self::new(
                portable::glyph_runs(paragraph, None),
                scale,
                &mut max_bytes,
                system,
            )
        })
    }

    pub fn draw_shaped(
        paragraph: &portable::ShapedParagraph,
        cache: &RefCell<Option<Self>>,
        canvas: &Canvas,
        color: Color,
        paint: TextPaint,
        remaining: &mut usize,
    ) -> Result<(), String> {
        Self::draw_with(cache, canvas, color, paint, None, |scale| match paragraph {
            portable::ShapedParagraph::Horizontal(p) => {
                Self::new(portable::glyph_runs(p, None), scale, remaining, None)
            }
            portable::ShapedParagraph::Vertical(_) => {
                Self::from_visitor(scale, remaining, |visit| paragraph.visit_glyphs(visit))
            }
        })
    }

    fn draw_with(
        cache: &RefCell<Option<Self>>,
        canvas: &Canvas,
        color: Color,
        paint: TextPaint,
        system: Option<SystemRaster>,
        build: impl FnOnce(f32) -> Result<Self, String>,
    ) -> Result<(), String> {
        let raw_scale = canvas.pixel_scale().max_element();
        if raw_scale <= 0. {
            return Ok(());
        }
        let required_scale = match paint {
            TextPaint::System { scale, .. } => scale,
            _ => crate::snapped_cache_scale(raw_scale),
        };
        let mut prepared = cache.borrow_mut();
        if prepared
            .as_ref()
            .is_none_or(|p| p.scale != required_scale || p.system != system)
        {
            *prepared = Some(build(required_scale)?);
        }
        prepared
            .as_ref()
            .expect("prepared UI text")
            .paint(canvas, color, paint);
        Ok(())
    }

    pub fn draw_styled(
        canvas: &Canvas,
        layout: &portable::Layout<Color>,
        cache: &mut StyledCache,
        visible_y: Option<[f32; 2]>,
        mut remaining: usize,
    ) -> Result<(), String> {
        let raw_scale = canvas.pixel_scale().max_element();
        if raw_scale <= 0. {
            return Ok(());
        }
        let scale = crate::snapped_cache_scale(raw_scale);
        if cache.scale != scale || cache.visible_y != visible_y {
            let mut runs = Vec::new();
            for run in portable::glyph_runs(layout, visible_y) {
                let color = run.style().brush;
                runs.push((
                    color,
                    Self::new(std::iter::once(run), scale, &mut remaining, None)?,
                ));
            }
            *cache = StyledCache {
                visible_y,
                scale,
                runs,
            };
        }
        for (color, run) in &cache.runs {
            run.paint(canvas, *color, TextPaint::All);
        }
        Ok(())
    }

    fn paint(&self, canvas: &Canvas, color: Color, paint: TextPaint) {
        for run in &self.runs {
            match run {
                TextRun::Outline(fill) => {
                    if matches!(paint, TextPaint::ColorGlyphs) {
                        continue;
                    }
                    if let TextPaint::Subpixel(order, background) = paint {
                        let axis = match order {
                            SubpixelOrder::Rgb => Vec2::X,
                            SubpixelOrder::Bgr => -Vec2::X,
                            SubpixelOrder::VerticalRgb => Vec2::Y,
                            SubpixelOrder::VerticalBgr => -Vec2::Y,
                        };
                        canvas.fill_subpixel(fill, color, background, axis);
                    } else {
                        // Coverage batching unions joining glyphs into one non-overlapping pass,
                        // so translucent ink is already applied once per pixel.
                        canvas.fill_prepared(fill, color);
                    }
                }
                TextRun::ColorLayer {
                    fill,
                    color: layer_color,
                } => {
                    let ink = layer_color.with_alpha(layer_color.a * color.a);
                    canvas.fill_prepared(fill, ink);
                }
                #[cfg(any(target_os = "macos", target_os = "android"))]
                TextRun::System(mask, bounds) => {
                    let TextPaint::System { blend, .. } = paint else {
                        unreachable!("system glyphs require a system label")
                    };
                    canvas.glyph_mask(*bounds, mask, color, blend)
                }
                TextRun::Bitmap(bitmap, bounds) => {
                    canvas.image_sampled(*bounds, bitmap, color.a, ImageSampling::Bicubic)
                }
            }
        }
    }

    fn push_positioned_glyph(
        cache: &mut Cache<(portable::GlyphKey, u32), CachedGlyph>,
        runs: &mut Vec<TextRun>,
        batch: &mut CoverageBatch,
        glyph: PositionedGlyph<'_>,
        scale: f32,
        remaining: &mut usize,
    ) -> Result<(), String> {
        let flush = |runs: &mut Vec<_>, batch: &mut CoverageBatch| {
            if let Some(fill) = std::mem::take(batch).finish() {
                runs.push(TextRun::Outline(fill));
            }
        };
        match glyph {
            PositionedGlyph::Outline(g) => {
                let (key, pos) = (
                    (g.key.clone(), scale.to_bits()),
                    Vec2::from_array(g.position),
                );
                if let Some(saved) = cache.get(&key) {
                    charge(remaining, saved.1)?;
                    batch.push(&saved.0, pos)
                } else {
                    let saved =
                        push_glyph(batch, &g.outline_hinted(scale)?, scale, pos, remaining)?;
                    let bytes = saved.0.retained_bytes() + key.0.retained_bytes();
                    cache.insert(key, Arc::new(saved), bytes);
                    Ok(())
                }
            }
            PositionedGlyph::Raster(g) => {
                match RasterPaint::resolve(&g)? {
                    RasterPaint::Bitmap(image, rect) => {
                        charge(remaining, image.pixels().len())?;
                        flush(runs, batch);
                        runs.push(TextRun::Bitmap(image, rect));
                    }
                    RasterPaint::Layers(layers) => {
                        flush(runs, batch);
                        for layer in layers {
                            charge(remaining, size_of_val(layer.outline.as_slice()))?;
                            let fill = PreparedFill::new(
                                &draw::outline(&layer.outline),
                                FillRule::NonZero,
                                scale,
                            )?;
                            runs.push(TextRun::ColorLayer {
                                fill,
                                color: Color::from(layer.color),
                            });
                        }
                    }
                    RasterPaint::Outline(path) => {
                        push_glyph(batch, &path, scale, Vec2::ZERO, remaining)?;
                    }
                }
                Ok(())
            }
        }
    }

    fn from_visitor(
        scale: f32,
        remaining: &mut usize,
        visit: impl FnOnce(
            &mut dyn FnMut(PositionedGlyph<'_>) -> Result<(), String>,
        ) -> Result<(), String>,
    ) -> Result<Self, String> {
        let mut runs = Vec::new();
        let mut batch = CoverageBatch::default();
        GLYPHS.with_borrow_mut(|cache| -> Result<(), String> {
            visit(&mut |glyph| {
                Self::push_positioned_glyph(cache, &mut runs, &mut batch, glyph, scale, remaining)
            })?;
            if let Some(fill) = std::mem::take(&mut batch).finish() {
                runs.push(TextRun::Outline(fill));
            }
            Ok(())
        })?;
        Ok(Self {
            scale,
            runs,
            system: None,
        })
    }

    /// Preserve drawing order around bitmap fallback. A font run issues one
    /// coverage draw irrespective of its glyph count or cache hit rate.
    fn new<'a, B: portable::Brush + 'a>(
        groups: impl Iterator<Item = portable::GlyphRun<'a, B>>,
        scale: f32,
        remaining: &mut usize,
        system: Option<SystemRaster>,
    ) -> Result<Self, String> {
        let mut runs = Vec::new();
        let mut batch = CoverageBatch::default();
        GLYPHS.with_borrow_mut(|cache| -> Result<(), String> {
            for group in groups {
                #[cfg(target_os = "macos")]
                if let Some(raster) = system
                    && let Some(run) = macos::system_glyphs(&group, scale, raster, remaining)?
                {
                    runs.push(run);
                    continue;
                }
                portable::visit_glyphs(&group, |glyph| {
                    Self::push_positioned_glyph(
                        cache, &mut runs, &mut batch, glyph, scale, remaining,
                    )
                })?;
                if let Some(fill) = std::mem::take(&mut batch).finish() {
                    runs.push(TextRun::Outline(fill));
                }
            }
            Ok(())
        })?;
        #[cfg(target_os = "android")]
        if system.is_some() {
            for run in &mut runs {
                if let TextRun::Outline(fill) = run
                    && let Some(mask) = glyph_mask(fill, scale, remaining)?
                {
                    *run = mask;
                }
            }
        }
        Ok(Self {
            scale,
            runs,
            system,
        })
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

fn bitmap_bounds(g: &portable::RasterGlyph<'_>, bm: &BitmapGlyph<'_>, units: f32) -> Rect {
    let ratio = Vec2::new(g.size / bm.ppem_x, g.size / bm.ppem_y);
    let size = Vec2::new(bm.width as f32, bm.height as f32) * ratio;
    let mut origin = Vec2::from_array(g.position)
        + Vec2::new(bm.bearing_x, -bm.bearing_y) * units
        + Vec2::new(bm.inner_bearing_x, -bm.inner_bearing_y) * ratio;
    if bm.placement_origin == portable::BitmapOrigin::BottomLeft {
        origin.y -= size.y;
    }
    Rect::new(origin.to_array().into(), (origin + size).to_array().into())
}
