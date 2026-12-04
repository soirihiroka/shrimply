use std::{cell::RefCell, collections::BTreeMap, ops::Range, rc::Rc, sync::Arc};

use ika::draw::{self, Path, Rect};
use ika::gpu::canvas::Bitmap;
pub use ika_fonts::native::register_application_font;
use ika_fonts::native::{self as fonts, FontEpoch};
use pango::Alignment;
use panko::{Affine2, Vec2};
use shrimply_resource_pipeline::cache::Cache;

use shrimply_project_document::project::{
    Color, FontFamily, TextDirection, TextFontStyle, TextHorizontalAlign, TextItem, VerticalAlign,
};

pub struct TextLayout {
    pub path: Path,
    pub subpaths: Vec<Path>,
    pub word_subpaths: Vec<Path>,
    pub mask_units: Vec<TextMaskUnit>,
    color_glyphs: Option<ColorGlyphLayout>,
    pub size: panko::Vec2,
}

pub struct TextMaskUnit {
    pub path: Path,
}

const MAX_LAYOUT_CACHE_ENTRIES: usize = 1024;
const MAX_LAYOUT_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_COLOR_GLYPH_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_COLOR_GLYPH_CACHE_ENTRIES: usize = 8;

struct ColorGlyphLayout {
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

        let (mut pixels, width, height) = self.rasterize(color);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            *pixel = Color::from(*pixel).unpremultiply().to_array();
        }
        let image = Rc::new(
            Bitmap::new([width as u32, height as u32], pixels)
                .expect("create native color glyph bitmap"),
        );
        self.images.borrow_mut().insert(
            key,
            Rc::clone(&image),
            width as usize * height as usize * 4,
        );
        image
    }

    fn silhouette(&self) -> Path {
        let (pixels, width, height) = self.rasterize(Color::<u8>::WHITE);
        let (width, height) = (width as usize, height as usize);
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

    fn rasterize(&self, color: Color<u8>) -> (Vec<u8>, i32, i32) {
        let width = self.size.x.ceil().max(1.0) as i32;
        let height = self.size.y.ceil().max(1.0) as i32;
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
            .expect("create native color glyph surface");
        let cairo = cairo::Context::new(&surface).expect("create native color glyph context");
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
        cairo.set_source_rgba(
            f64::from(color.r) / 255.0,
            f64::from(color.g) / 255.0,
            f64::from(color.b) / 255.0,
            f64::from(color.a) / 255.0,
        );
        cairo.move_to(0.0, 0.0);
        pangocairo::functions::show_layout(&cairo, &self.layout);
        drop(cairo);
        surface.flush();

        let stride = surface.stride() as usize;
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        surface
            .with_data(|data| {
                for row in data.chunks_exact(stride).take(height as usize) {
                    for pixel in row.as_chunks::<4>().0.iter().take(width as usize) {
                        let argb = u32::from_ne_bytes(*pixel);
                        pixels.extend_from_slice(&[
                            (argb >> 16) as u8,
                            (argb >> 8) as u8,
                            argb as u8,
                            (argb >> 24) as u8,
                        ]);
                    }
                }
            })
            .expect("read native color glyph pixels");
        (pixels, width, height)
    }
}

thread_local! {
    static LAYOUTS: RefCell<Cache<Key, TextLayout, Rc<TextLayout>>> = RefCell::new(
        Cache::new(MAX_LAYOUT_CACHE_BYTES, MAX_LAYOUT_CACHE_ENTRIES));
}

pub fn layout(
    text: &TextItem,
    content: &str,
    font_size: f32,
    font_weight: f32,
    tracking: f32,
    line_height: f32,
    time: shrimply_project_document::project::Time,
) -> Rc<TextLayout> {
    let mut key = Key {
        font_epoch: fonts::system_font_epoch().expect("load shared native font map"),
        text: content.into(),
        h_align: text.h_align.value_at(time),
        v_align: text.v_align.value_at(time),
        direction: text.direction.value_at(time),
        font_families: text.font_families.clone().into(),
        font_style: text.font_style.value_at(time),
        font_variations: normalized_variations(text).into(),
        font_size: font_size.to_bits(),
        font_weight: font_weight.round().clamp(1.0, 1000.0) as i32,
        tracking: tracking.to_bits(),
        line_height: line_height.to_bits(),
    };
    if let Some(layout) = LAYOUTS.with(|layouts| layouts.borrow_mut().get(&key)) {
        return layout;
    }

    let layout = Rc::new(build(&key));
    key.font_epoch = fonts::system_font_epoch().expect("load shared native font map");
    LAYOUTS.with(|layouts| {
        let bytes = std::mem::size_of::<TextLayout>()
            + 2 * std::mem::size_of::<Key>()
            + std::mem::size_of_val(key.font_variations.as_ref())
            + key
                .font_variations
                .iter()
                .map(|(axis, _)| axis.capacity())
                .sum::<usize>()
            + std::mem::size_of_val(key.font_families.as_ref())
            + key
                .font_families
                .iter()
                .map(|family| family.name().len())
                .sum::<usize>()
            + key.text.len()
            + path_bytes(&layout.path)
            + layout.subpaths.iter().map(path_bytes).sum::<usize>()
            + layout.word_subpaths.iter().map(path_bytes).sum::<usize>()
            + layout
                .mask_units
                .iter()
                .map(|unit| path_bytes(&unit.path))
                .sum::<usize>();
        layouts.borrow_mut().insert(key, Rc::clone(&layout), bytes);
    });
    layout
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct Key {
    font_epoch: FontEpoch,
    text: Arc<str>,
    h_align: TextHorizontalAlign,
    v_align: VerticalAlign,
    direction: TextDirection,
    font_families: Arc<[FontFamily]>,
    font_style: TextFontStyle,
    font_variations: Arc<[(String, u32)]>,
    font_size: u32,
    font_weight: i32,
    tracking: u32,
    line_height: u32,
}

fn build(key: &Key) -> TextLayout {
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

fn path_bytes(path: &Path) -> usize {
    // An event carries up to two control points and one endpoint.
    path.iter().count() * (3 * std::mem::size_of::<draw::Point>() + 1)
}

fn normalized_variations(text: &TextItem) -> Vec<(String, u32)> {
    let mut variations = text
        .font_variations
        .iter()
        .filter(|variation| {
            variation.value.is_finite()
                && variation.axis.len() == 4
                && variation.axis.bytes().all(|byte| byte.is_ascii_graphic())
                && variation.axis != "wght"
                && variation.axis != "ital"
        })
        .map(|variation| (variation.axis.clone(), variation.value.to_bits()))
        .collect::<Vec<_>>();
    variations.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    variations.dedup_by(|left, right| left.0 == right.0);
    variations
}

pub fn anchor(
    size: panko::Vec2,
    h_align: TextHorizontalAlign,
    v_align: VerticalAlign,
) -> panko::Vec2 {
    panko::Vec2::new(
        match h_align {
            TextHorizontalAlign::Left => 0.0,
            TextHorizontalAlign::Center | TextHorizontalAlign::Fill => size.x * 0.5,
            TextHorizontalAlign::Right => size.x,
        },
        match v_align {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => size.y * 0.5,
            VerticalAlign::Bottom => size.y,
        },
    )
}
