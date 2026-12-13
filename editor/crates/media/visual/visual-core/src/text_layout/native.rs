use super::*;
use ika::draw::Rect;
use ika::gpu::canvas::Bitmap;
use ika_fonts::native as fonts;
use pango::Alignment;
use panko::{Affine2, Vec2};
use shrimply_project_document::project::Color;
use std::ops::Range;

pub(super) fn epoch() -> FontEpoch {
    fonts::system_font_epoch().expect("load shared native font map")
}

const MAX_COLOR_GLYPH_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_COLOR_GLYPH_CACHE_ENTRIES: usize = 8;

pub(super) struct ColorGlyphLayout {
    layout: pango::Layout,
    direction: TextDirection,
    clips: Vec<Rect>,
    min_x: f64,
    min_y: f64,
    offset: Vec2,
    size: Vec2,
    silhouette: Rc<Path>,
    images: RefCell<Cache<u32, Bitmap, Rc<Bitmap>>>,
}

pub struct ColorGlyphImage {
    pub image: Rc<Bitmap>,
    pub offset: Vec2,
    pub silhouette: Rc<Path>,
}

impl TextLayout {
    pub fn color_glyphs(&self, color: Color<u8>) -> Option<ColorGlyphImage> {
        let color = Color {
            a: u8::MAX,
            ..color
        };
        self.color_glyphs.as_ref().map(|glyphs| ColorGlyphImage {
            image: glyphs.image(color),
            offset: glyphs.offset,
            silhouette: Rc::clone(&glyphs.silhouette),
        })
    }
}

impl ColorGlyphLayout {
    fn image(&self, color: Color<u8>) -> Rc<Bitmap> {
        let key = color.to_rgba_u32();
        if let Some(image) = self.images.borrow_mut().get(&key) {
            return image;
        }
        let raster = self.rasterize(color);
        let bytes = raster.pixels.len();
        let image = Rc::new(
            Bitmap::from_premultiplied(raster.size, raster.pixels)
                .expect("create native color glyph bitmap"),
        );
        self.images
            .borrow_mut()
            .insert(key, Rc::clone(&image), bytes);
        image
    }

    fn silhouette(&self) -> Path {
        let raster = self.rasterize(Color::<u8>::WHITE);
        let pixels = raster.pixels;
        let [width, height] = raster.size.map(|side| side as usize);
        let gw = width + 1;
        let active = |x: i32, y: i32| {
            x >= 0
                && y >= 0
                && (x as usize) < width
                && (y as usize) < height
                && pixels[(y as usize * width + x as usize) * 4 + 3] != 0
        };
        let mut grid = vec![0u8; gw * (height + 1)];
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                if !active(x, y) {
                    continue;
                }
                for (direction, (nx, ny, cx, cy)) in [
                    (x, y - 1, x, y),
                    (x + 1, y, x + 1, y),
                    (x, y + 1, x + 1, y + 1),
                    (x - 1, y, x, y + 1),
                ]
                .into_iter()
                .enumerate()
                {
                    if !active(nx, ny) {
                        grid[cy as usize * gw + cx as usize] |= 1 << direction;
                    }
                }
            }
        }

        let mut path = Path::builder();
        let point = |x: i32, y: i32| {
            (Vec2::new(x as f32, y as f32) + self.offset)
                .to_array()
                .into()
        };
        let delta = [[1, 0], [0, 1], [-1, 0], [0, -1]];
        for start_idx in 0..grid.len() {
            while grid[start_idx] != 0 {
                let (sx, sy) = ((start_idx % gw) as i32, (start_idx / gw) as i32);
                let mut direction = grid[start_idx].trailing_zeros() as usize;
                let (mut cx, mut cy) = (sx, sy);
                path.begin(point(sx, sy));
                loop {
                    grid[cy as usize * gw + cx as usize] &= !(1 << direction);
                    cx += delta[direction][0];
                    cy += delta[direction][1];
                    if cx == sx && cy == sy {
                        break;
                    }
                    let available = grid[cy as usize * gw + cx as usize];
                    let next = [(direction + 1) & 3, direction, (direction + 3) & 3]
                        .into_iter()
                        .find(|&index| available & (1 << index) != 0)
                        .expect("color glyph boundary has a successor");
                    if next != direction {
                        path.line_to(point(cx, cy));
                    }
                    direction = next;
                }
                path.close();
            }
        }
        path.build()
    }

    fn rasterize(&self, color: Color<u8>) -> fonts::RasterizedText {
        let width = self.size.x.ceil().max(1.) as i32;
        let height = self.size.y.ceil().max(1.) as i32;
        let color: Color = color.into();
        fonts::rasterize_region(
            &self.layout,
            [0, 0, width, height],
            color.to_array(),
            |cairo| {
                for clip in &self.clips {
                    cairo.rectangle(
                        f64::from(clip.min.x - self.offset.x),
                        f64::from(clip.min.y - self.offset.y),
                        f64::from(clip.width()),
                        f64::from(clip.height()),
                    );
                }
                cairo.clip();
                cairo.translate(
                    -self.min_x - f64::from(self.offset.x),
                    -self.min_y - f64::from(self.offset.y),
                );
                if self.direction == TextDirection::Vertical {
                    cairo.rotate(std::f64::consts::FRAC_PI_2);
                }
            },
        )
        .expect("render color glyph layout")
        .expect("positive color glyph dimensions")
    }
}

pub(super) fn build(key: &Key) -> TextLayout {
    let content = key.text.as_ref();
    let direction = key.direction;
    let native = fonts::shaping::layout(
        &key.font_families
            .iter()
            .map(|font| font.name().to_owned())
            .collect::<Vec<_>>()
            .into(),
        if content.is_empty() { " " } else { content },
        &fonts::shaping::Options {
            weight: key.font_weight,
            style: match key.font_style {
                TextFontStyle::Normal => pango::Style::Normal,
                TextFontStyle::Italic => pango::Style::Italic,
                TextFontStyle::Oblique => pango::Style::Oblique,
            },
            variations: key
                .font_variations
                .iter()
                .map(|(tag, value)| {
                    (
                        std::str::from_utf8(tag)
                            .expect("ascii variation tag")
                            .to_owned(),
                        f32::from_bits(*value),
                    )
                })
                .collect(),
            vertical: direction == TextDirection::Vertical,
            alignment: match direction {
                TextDirection::Horizontal => match key.h_align {
                    TextHorizontalAlign::Left | TextHorizontalAlign::Fill => Alignment::Left,
                    TextHorizontalAlign::Center => Alignment::Center,
                    TextHorizontalAlign::Right => Alignment::Right,
                },
                TextDirection::Vertical => match key.v_align {
                    VerticalAlign::Top => Alignment::Left,
                    VerticalAlign::Middle => Alignment::Center,
                    VerticalAlign::Bottom => Alignment::Right,
                },
            },
            justify: direction == TextDirection::Horizontal
                && key.h_align == TextHorizontalAlign::Fill,
            tracking: f64::from(f32::from_bits(key.tracking)),
            line_spacing: f64::from(f32::from_bits(key.line_height).max(f32::EPSILON)),
            ..fonts::shaping::Options::new(f64::from(f32::from_bits(key.font_size).max(1.0)))
        },
    )
    .expect("shape shared native text layout");
    let layout = native.layout();
    let color_ranges = color_glyph_ranges(layout);
    let is_color = |index: usize| {
        let pos = color_ranges.partition_point(|r| r.end <= index);
        color_ranges.get(pos).is_some_and(|r| index >= r.start)
    };
    let mut color_cluster_rects = Vec::new();
    if !color_ranges.is_empty() {
        let mut cluster_iter = layout.iter();
        loop {
            if is_color(cluster_iter.index().max(0) as usize) {
                let (ink, logical) = cluster_iter.cluster_extents();
                color_cluster_rects.push(if ink.width() > 0 && ink.height() > 0 {
                    ink
                } else {
                    logical
                });
            }
            if !cluster_iter.next_cluster() {
                break;
            }
        }
    }

    let mut word_indices = vec![None; content.len() + 1];
    let mut current_word = None;
    let mut word_count = 0;
    for (offset, character) in content.char_indices() {
        if character.is_whitespace() {
            current_word = None;
        } else {
            let index = *current_word.get_or_insert_with(|| {
                let index = word_count;
                word_count += 1;
                index
            });
            word_indices[offset] = Some(index);
        }
    }

    let mut raw_char_rects = Vec::new();
    let mut iter = layout.iter();
    loop {
        let rect = iter.char_extents();
        if rect.width() > 0 && rect.height() > 0 {
            let byte_index = iter.index().max(0) as usize;
            let word_index = word_indices.get(byte_index).copied().flatten();
            raw_char_rects.push((rect, word_index, is_color(byte_index)));
        }
        if !iter.next_char() {
            break;
        }
    }

    let shaped = native.shaped().expect("outline shared native text layout");
    let [min_x, min_y, max_x, max_y] = [
        shaped.bounds[0] - shaped.origin[0],
        shaped.bounds[1] - shaped.origin[1],
        shaped.bounds[2] - shaped.origin[0],
        shaped.bounds[3] - shaped.origin[1],
    ];
    let base_path = draw::transform_path(
        draw::outline(&shaped.outline),
        Affine2::from_translation(Vec2::new(
            -shaped.bounds[0] as f32,
            -shaped.bounds[1] as f32,
        )),
    );
    let character_rects: Vec<_> = raw_char_rects
        .into_iter()
        .map(|(rect, word_index, color)| CharacterRect {
            rect: normalized_pango_rect(&rect, direction, min_x, min_y),
            word_index,
            color,
        })
        .collect();
    let color_clips: Vec<_> = color_cluster_rects
        .iter()
        .map(|rect| {
            let rect = normalized_pango_rect(rect, direction, min_x, min_y);
            draw::rect([
                rect.min.x.floor(),
                rect.min.y.floor(),
                rect.max.x.ceil(),
                rect.max.y.ceil(),
            ])
        })
        .collect();
    let mut color_glyphs = color_clips.first().copied().map(|first| {
        let bounds = color_clips[1..].iter().fold(first, |acc, c| acc.union(c));
        ColorGlyphLayout {
            layout: layout.clone(),
            direction,
            clips: color_clips,
            min_x,
            min_y,
            offset: Vec2::new(bounds.min.x, bounds.min.y),
            size: Vec2::new(bounds.width(), bounds.height()),
            silhouette: Rc::new(Path::builder().build()),
            images: RefCell::new(Cache::new(
                MAX_COLOR_GLYPH_CACHE_BYTES,
                MAX_COLOR_GLYPH_CACHE_ENTRIES,
            )),
        }
    });

    let mut subpaths: Vec<_> = character_rects.iter().map(|_| Path::builder()).collect();
    let mut word_subpaths: Vec<_> = (0..word_count).map(|_| Path::builder()).collect();
    let mut path = Path::builder();
    let mut push_contours = |source: &Path, color_only: bool| {
        for contour in draw::contours(source) {
            let Some(index) = nearest_character(&contour, &character_rects, color_only) else {
                continue;
            };
            if !color_only && character_rects[index].color {
                continue;
            }
            path.extend_from_paths(&[contour.as_slice()]);
            subpaths[index].extend_from_paths(&[contour.as_slice()]);
            if let Some(word_index) = character_rects[index].word_index {
                word_subpaths[word_index].extend_from_paths(&[contour.as_slice()]);
            }
        }
    };
    push_contours(&base_path, false);
    if let Some(color_glyphs) = &mut color_glyphs {
        let silhouette = Rc::new(color_glyphs.silhouette());
        push_contours(&silhouette, true);
        color_glyphs.silhouette = silhouette;
    }

    let path = path.build();
    let mask_units: Vec<_> = subpaths.into_iter().map(draw::PathBuilder::build).collect();
    let subpaths: Vec<_> = mask_units
        .iter()
        .filter(|p| !p.as_slice().is_empty())
        .cloned()
        .collect();
    let word_subpaths: Vec<_> = word_subpaths
        .into_iter()
        .map(draw::PathBuilder::build)
        .filter(|p| !p.as_slice().is_empty())
        .collect();

    TextLayout {
        revision: NEXT_LAYOUT.fetch_add(1, Ordering::Relaxed),
        subpaths: if subpaths.is_empty() {
            vec![path.clone()]
        } else {
            subpaths
        },
        word_subpaths: if word_subpaths.is_empty() {
            vec![path.clone()]
        } else {
            word_subpaths
        },
        mask_units,
        color_glyphs,
        path,
        size: Vec2::new((max_x - min_x) as f32, (max_y - min_y) as f32),
    }
}

struct CharacterRect {
    rect: Rect,
    word_index: Option<usize>,
    color: bool,
}

fn color_glyph_ranges(layout: &pango::Layout) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut iter = layout.iter();
    loop {
        if let Some(run) = iter.run_readonly() {
            let glyphs = run.glyph_string();
            if glyphs.glyph_info().iter().any(fonts::glyph_is_color) {
                let item = run.item();
                let mut clusters = Vec::<(i32, bool)>::new();
                for (cluster, glyph) in glyphs.log_clusters().iter().zip(glyphs.glyph_info()) {
                    if let Some((_, color)) =
                        clusters.iter_mut().find(|(offset, _)| offset == cluster)
                    {
                        *color |= fonts::glyph_is_color(glyph);
                    } else {
                        clusters.push((*cluster, fonts::glyph_is_color(glyph)));
                    }
                }
                clusters.sort_unstable_by_key(|(offset, _)| *offset);
                for (index, (start, color)) in clusters.iter().enumerate() {
                    if !color {
                        continue;
                    }
                    let end = clusters
                        .get(index + 1)
                        .map_or(item.length(), |(offset, _)| *offset);
                    let (start, end) = (item.offset() + start, item.offset() + end);
                    if start >= 0 && end > start {
                        ranges.push(start as usize..end as usize);
                    }
                }
            }
        }
        if !iter.next_run() {
            break;
        }
    }
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut()
            && range.start <= last.end
        {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

fn normalized_pango_rect(
    rect: &pango::Rectangle,
    direction: TextDirection,
    min_x: f64,
    min_y: f64,
) -> Rect {
    let scale = pango::SCALE as f64;
    let (x, y, w, h) = (
        rect.x() as f64 / scale,
        rect.y() as f64 / scale,
        rect.width() as f64 / scale,
        rect.height() as f64 / scale,
    );
    let (left, top, right, bottom) = match direction {
        TextDirection::Horizontal => (x, y, x + w, y + h),
        TextDirection::Vertical => (-(y + h), x, -y, x + w),
    };
    draw::rect([
        (left - min_x) as f32,
        (top - min_y) as f32,
        (right - min_x) as f32,
        (bottom - min_y) as f32,
    ])
}

fn nearest_character(
    contour: &Path,
    characters: &[CharacterRect],
    color_only: bool,
) -> Option<usize> {
    let center = draw::bounds(contour).center();
    characters
        .iter()
        .enumerate()
        .filter(|(_, character)| !color_only || character.color)
        .min_by(|(_, left), (_, right)| {
            let distance = |rect: &Rect| {
                let dx = center.x - center.x.clamp(rect.min.x, rect.max.x);
                let dy = center.y - center.y.clamp(rect.min.y, rect.max.y);
                dx * dx + dy * dy
            };
            distance(&left.rect).total_cmp(&distance(&right.rect))
        })
        .map(|(index, _)| index)
}
