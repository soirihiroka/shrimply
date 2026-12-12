use super::*;
use ika::draw::Rect;
use ika::gpu::canvas::Bitmap;
use ika_fonts::native as fonts;
pub use ika_fonts::native::register_application_font;
use pango::Alignment;
use panko::{Affine2, Vec2};
use shrimply_project_document::project::Color;
use std::{collections::BTreeMap, ops::Range};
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
    offset: panko::Vec2,
    size: panko::Vec2,
    silhouette: Path,
    images: RefCell<Cache<u32, Bitmap, Rc<Bitmap>>>,
}

pub struct ColorGlyphImage {
    pub image: Rc<Bitmap>,
    pub offset: panko::Vec2,
    pub silhouette: Path,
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
            silhouette: glyphs.silhouette.clone(),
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
        let active = |[x, y]: [i32; 2]| {
            x >= 0
                && y >= 0
                && (x as usize) < width
                && (y as usize) < height
                && pixels[(y as usize * width + x as usize) * 4 + 3] != 0
        };
        let mut edges = BTreeMap::<[i32; 2], u8>::new();
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                if !active([x, y]) {
                    continue;
                }
                for (direction, (neighbor, corner)) in [
                    ([x, y - 1], [x, y]),
                    ([x + 1, y], [x + 1, y]),
                    ([x, y + 1], [x + 1, y + 1]),
                    ([x - 1, y], [x, y + 1]),
                ]
                .into_iter()
                .enumerate()
                {
                    if !active(neighbor) {
                        *edges.entry(corner).or_default() |= 1 << direction;
                    }
                }
            }
        }

        let mut path = Path::builder();
        let point = |[x, y]: [i32; 2]| {
            (Vec2::new(x as f32, y as f32) + self.offset)
                .to_array()
                .into()
        };
        let delta = [[1, 0], [0, 1], [-1, 0], [0, -1]];
        while let Some((&first, &directions)) = edges.first_key_value() {
            let mut direction = directions.trailing_zeros() as usize;
            let mut current = first;
            path.begin(point(first));
            loop {
                let remaining = edges
                    .get_mut(&current)
                    .expect("color glyph boundary is closed");
                *remaining &= !(1 << direction);
                if *remaining == 0 {
                    edges.remove(&current);
                }
                current = [
                    current[0] + delta[direction][0],
                    current[1] + delta[direction][1],
                ];
                if current == first {
                    break;
                }
                let available = edges[&current];
                let next = [(direction + 1) % 4, direction, (direction + 3) % 4]
                    .into_iter()
                    .find(|&index| available & (1 << index) != 0)
                    .expect("color glyph boundary has a successor");
                if next != direction {
                    path.line_to(point(current));
                }
                direction = next;
            }
            path.close();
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
    let h_align = key.h_align;
    let v_align = key.v_align;
    let font_style = key.font_style;
    let font_size = f32::from_bits(key.font_size);
    let tracking = f32::from_bits(key.tracking);
    let line_height = f32::from_bits(key.line_height);
    let native = fonts::shaping::layout(
        &key.font_families
            .iter()
            .map(|font| font.name().to_owned())
            .collect::<Vec<_>>()
            .into(),
        if content.is_empty() { " " } else { content },
        &fonts::shaping::Options {
            weight: key.font_weight,
            style: match font_style {
                TextFontStyle::Normal => pango::Style::Normal,
                TextFontStyle::Italic => pango::Style::Italic,
                TextFontStyle::Oblique => pango::Style::Oblique,
            },
            variations: key
                .font_variations
                .iter()
                .map(|(axis, value)| (axis.clone(), f32::from_bits(*value)))
                .collect(),
            vertical: direction == TextDirection::Vertical,
            alignment: match direction {
                TextDirection::Horizontal => match h_align {
                    TextHorizontalAlign::Left | TextHorizontalAlign::Fill => Alignment::Left,
                    TextHorizontalAlign::Center => Alignment::Center,
                    TextHorizontalAlign::Right => Alignment::Right,
                },
                TextDirection::Vertical => match v_align {
                    VerticalAlign::Top => Alignment::Left,
                    VerticalAlign::Middle => Alignment::Center,
                    VerticalAlign::Bottom => Alignment::Right,
                },
            },
            justify: direction == TextDirection::Horizontal && h_align == TextHorizontalAlign::Fill,
            tracking: f64::from(tracking),
            line_spacing: f64::from(line_height.max(f32::EPSILON)),
            ..fonts::shaping::Options::new(f64::from(font_size.max(1.0)))
        },
    )
    .expect("shape shared native text layout");
    let layout = native.layout();
    let color_ranges = color_glyph_ranges(layout);
    let is_color = |index: usize| color_ranges.iter().any(|range| range.contains(&index));
    let mut color_cluster_rects = Vec::new();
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

    let mut character_rects = Vec::new();
    let mut iter = layout.iter();
    loop {
        let rect = iter.char_extents();
        if rect.width() > 0 && rect.height() > 0 {
            let word_index = word_indices
                .get(iter.index().max(0) as usize)
                .copied()
                .flatten();
            character_rects.push((rect, word_index, is_color(iter.index().max(0) as usize)));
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
    let character_rects = character_rects
        .into_iter()
        .map(|(rect, word_index, color)| CharacterRect {
            rect: normalized_pango_rect(&rect, direction, min_x, min_y),
            word_index,
            color,
        })
        .collect::<Vec<_>>();
    let color_clips = color_cluster_rects
        .iter()
        .map(|rect| normalized_pango_rect(rect, direction, min_x, min_y))
        .map(|rect| {
            draw::rect([
                rect.min.x.floor(),
                rect.min.y.floor(),
                rect.max.x.ceil(),
                rect.max.y.ceil(),
            ])
        })
        .collect::<Vec<_>>();
    let color_bounds = color_clips.first().copied().map(|mut bounds| {
        for clip in &color_clips[1..] {
            bounds = bounds.union(clip);
        }
        bounds
    });
    let mut color_glyphs = color_bounds.map(|bounds| ColorGlyphLayout {
        layout: layout.clone(),
        direction,
        clips: color_clips,
        min_x,
        min_y,
        offset: panko::Vec2::new(bounds.min.x, bounds.min.y),
        size: panko::Vec2::new(bounds.width(), bounds.height()),
        silhouette: Path::builder().build(),
        images: RefCell::new(Cache::new(
            MAX_COLOR_GLYPH_CACHE_BYTES,
            MAX_COLOR_GLYPH_CACHE_ENTRIES,
        )),
    });

    let mut subpaths = character_rects
        .iter()
        .map(|_| Path::builder())
        .collect::<Vec<_>>();
    let mut word_subpaths = (0..word_count).map(|_| Path::builder()).collect::<Vec<_>>();
    let mut path = Path::builder();
    for contour in draw::contours(&base_path) {
        let Some(index) = nearest_character(&contour, &character_rects, false) else {
            continue;
        };
        if character_rects[index].color {
            continue;
        }
        path.extend_from_paths(&[contour.as_slice()]);
        subpaths[index].extend_from_paths(&[contour.as_slice()]);
        if let Some(word_index) = character_rects[index].word_index {
            word_subpaths[word_index].extend_from_paths(&[contour.as_slice()]);
        }
    }

    if let Some(color_glyphs) = &mut color_glyphs {
        let silhouette = color_glyphs.silhouette();
        for contour in draw::contours(&silhouette) {
            let Some(index) = nearest_character(&contour, &character_rects, true) else {
                continue;
            };
            path.extend_from_paths(&[contour.as_slice()]);
            subpaths[index].extend_from_paths(&[contour.as_slice()]);
            if let Some(word_index) = character_rects[index].word_index {
                word_subpaths[word_index].extend_from_paths(&[contour.as_slice()]);
            }
        }
        color_glyphs.silhouette = silhouette;
    }
    let path = path.build();
    let subpaths = subpaths
        .into_iter()
        .map(|builder| builder.build())
        .collect::<Vec<_>>();
    let mask_units = subpaths
        .iter()
        .map(|path| TextMaskUnit { path: path.clone() })
        .collect();
    let subpaths = subpaths
        .into_iter()
        .filter(|path| !path.as_slice().is_empty())
        .collect::<Vec<_>>();
    let word_subpaths = word_subpaths
        .into_iter()
        .map(|builder| builder.build())
        .filter(|path| !path.as_slice().is_empty())
        .collect::<Vec<_>>();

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
        size: panko::Vec2::new((max_x - min_x) as f32, (max_y - min_y) as f32),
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
            let item = run.item();
            let glyphs = run.glyph_string();
            let mut clusters = Vec::<(i32, bool)>::new();
            for (cluster, glyph) in glyphs.log_clusters().iter().zip(glyphs.glyph_info()) {
                if let Some((_, color)) = clusters.iter_mut().find(|(offset, _)| offset == cluster)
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
                let start = item.offset() + start;
                let end = item.offset() + end;
                if start >= 0 && end > start {
                    ranges.push(start as usize..end as usize);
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

fn pango_rect_bounds(rect: &pango::Rectangle, direction: TextDirection) -> (f64, f64, f64, f64) {
    let scale = pango::SCALE as f64;
    let x = rect.x() as f64 / scale;
    let y = rect.y() as f64 / scale;
    let width = rect.width() as f64 / scale;
    let height = rect.height() as f64 / scale;
    match direction {
        TextDirection::Horizontal => (x, y, x + width, y + height),
        TextDirection::Vertical => (-(y + height), x, -y, x + width),
    }
}

fn normalized_pango_rect(
    rect: &pango::Rectangle,
    direction: TextDirection,
    min_x: f64,
    min_y: f64,
) -> Rect {
    let (left, top, right, bottom) = pango_rect_bounds(rect, direction);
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
