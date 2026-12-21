use ika::draw::{self, Path};
use ika::portable_text::{PreparedParagraph, RasterPaint, TextPaint};
use ika_fonts::{
    FontEpoch,
    portable::{self, Alignment, PositionedGlyph, epoch, shaping},
    typography::{FontStyle, InlineStyle},
};
use panko::{Affine2, Vec2};
use shrimply_project_document::project::{
    FontFamily, TextDirection, TextFontStyle, TextHorizontalAlign, TextItem, VerticalAlign,
};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_resource_pipeline::cache::Cache;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

fn anchor(size: panko::Vec2, h_align: TextHorizontalAlign, v_align: VerticalAlign) -> panko::Vec2 {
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

static NEXT_LAYOUT: AtomicU64 = AtomicU64::new(1);

pub struct TextLayout {
    pub(crate) revision: u64,
    pub path: Path,
    pub subpaths: Vec<Path>,
    pub word_subpaths: Vec<Path>,
    pub mask_units: Vec<Path>,
    shaped: Rc<portable::ShapedParagraph>,
    runs: RefCell<Option<PreparedParagraph>>,
    underlines: Box<[draw::Rect]>,
    transform: Affine2,
    pub(crate) color_path: Option<Path>,
    pub size: panko::Vec2,
    pub(crate) anchor: Vec2,
}

const MAX_LAYOUT_CACHE_ENTRIES: usize = 1024;
const MAX_LAYOUT_CACHE_BYTES: usize = 64 * 1024 * 1024;

thread_local! {
    static LAYOUTS: RefCell<Cache<Key, TextLayout, Rc<TextLayout>>> = RefCell::new(
        Cache::new(MAX_LAYOUT_CACHE_BYTES, MAX_LAYOUT_CACHE_ENTRIES),
    );
}

pub fn layout(
    text: &TextItem,
    content: &str,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Rc<TextLayout> {
    let mut e = crate::vector_modifiers::Eval::new(evaluation, expressions);
    let mut key = Key {
        font_epoch: epoch(),
        text: content.into(),
        inline_styles: text.inline_styles.as_slice().into(),
        h_align: e.resolve(&text.h_align),
        v_align: e.resolve(&text.v_align),
        direction: e.resolve(&text.direction),
        font_families: text.font_families.clone().into(),
        font_style: e.resolve(&text.font_style),
        font_variations: normalized_variations(text).into(),
        font_size: e.resolve(&text.font_size).max(1.0).to_bits(),
        font_weight: e.resolve(&text.font_weight).round().clamp(1.0, 1000.0) as i32,
        tracking: e.resolve(&text.tracking).to_bits(),
        line_height: e.resolve(&text.line_height).max(f32::EPSILON).to_bits(),
    };
    if let Some(layout) = LAYOUTS.with(|layouts| layouts.borrow_mut().get(&key)) {
        return layout;
    }

    let layout = Rc::new(build(&key).expect("shape editor text"));
    key.font_epoch = epoch();
    LAYOUTS.with(|layouts| {
        let paths_bytes = |paths: &[Path]| paths.iter().map(path_bytes).sum::<usize>();
        let bytes = std::mem::size_of::<TextLayout>()
            + 2 * std::mem::size_of::<Key>()
            + std::mem::size_of_val(key.inline_styles.as_ref())
            + std::mem::size_of_val(layout.underlines.as_ref())
            + std::mem::size_of_val(key.font_variations.as_ref())
            + std::mem::size_of_val(key.font_families.as_ref())
            + key
                .font_families
                .iter()
                .map(|family| family.name().len())
                .sum::<usize>()
            + key.text.len()
            + path_bytes(&layout.path)
            + layout.color_path.as_ref().map_or(0, path_bytes)
            + paths_bytes(&layout.subpaths)
            + paths_bytes(&layout.word_subpaths)
            + paths_bytes(&layout.mask_units);
        layouts.borrow_mut().insert(key, Rc::clone(&layout), bytes);
    });
    layout
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct Key {
    font_epoch: FontEpoch,
    text: Arc<str>,
    inline_styles: Arc<[InlineStyle]>,
    h_align: TextHorizontalAlign,
    v_align: VerticalAlign,
    direction: TextDirection,
    font_families: Arc<[FontFamily]>,
    font_style: TextFontStyle,
    font_variations: Arc<[([u8; 4], u32)]>,
    font_size: u32,
    font_weight: i32,
    tracking: u32,
    line_height: u32,
}

fn path_bytes(path: &Path) -> usize {
    // An event carries up to two control points and one endpoint.
    path.iter().count() * (3 * std::mem::size_of::<draw::Point>() + 1)
}

fn normalized_variations(text: &TextItem) -> Vec<([u8; 4], u32)> {
    let mut variations = text
        .font_variations
        .iter()
        .filter_map(|v| {
            let tag: [u8; 4] = v.axis.as_bytes().try_into().ok()?;
            (v.value.is_finite()
                && tag.iter().all(u8::is_ascii_graphic)
                && &tag != b"wght"
                && &tag != b"ital")
                .then_some((tag, v.value.to_bits()))
        })
        .collect::<Vec<_>>();
    variations.sort_unstable_by_key(|&(tag, _)| tag);
    variations.dedup_by_key(|&mut (tag, _)| tag);
    variations
}

impl TextLayout {
    pub fn shaped(&self) -> Rc<portable::ShapedParagraph> {
        Rc::clone(&self.shaped)
    }

    pub fn transform(&self) -> Affine2 {
        self.transform
    }

    pub(crate) fn draw(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        color: panko::Color,
        paint: TextPaint,
    ) -> Result<(), String> {
        canvas.save();
        canvas.transform(self.transform);
        let result = PreparedParagraph::draw_shaped(
            self.shaped.as_ref(),
            &self.runs,
            canvas,
            color,
            paint,
            MAX_LAYOUT_CACHE_BYTES,
        );
        if matches!(paint, TextPaint::All) {
            for &rect in &self.underlines {
                canvas.rect(rect, draw::Corners::Round(0.), color);
            }
        }
        canvas.restore();
        result
    }
}

fn build(key: &Key) -> Result<TextLayout, String> {
    let content = key.text.as_ref();
    let direction = key.direction;
    let shaped_text = if content.is_empty() && direction == TextDirection::Horizontal {
        " "
    } else {
        content
    };
    let shaped = shaping::shaped_paragraph(
        &key.font_families
            .iter()
            .map(|font| font.name().to_owned())
            // Resolve alternate faces for inline emphasis even if the requested family is missing.
            .chain(std::iter::once(ika_fonts::Font::DEFAULT_FAMILY.to_owned()))
            .collect::<Vec<_>>()
            .into(),
        shaped_text,
        &shaping::Options {
            weight: key.font_weight,
            inline_styles: key.inline_styles.clone(),
            style: match key.font_style {
                TextFontStyle::Normal => FontStyle::Normal,
                TextFontStyle::Italic => FontStyle::Italic,
                TextFontStyle::Oblique => FontStyle::Oblique,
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
                    TextHorizontalAlign::Left => Alignment::Left,
                    TextHorizontalAlign::Fill => Alignment::Justify,
                    TextHorizontalAlign::Center => Alignment::Center,
                    TextHorizontalAlign::Right => Alignment::Right,
                },
                TextDirection::Vertical => match key.v_align {
                    VerticalAlign::Top => Alignment::Left,
                    VerticalAlign::Middle => Alignment::Center,
                    VerticalAlign::Bottom => Alignment::Right,
                },
            },
            tracking: f64::from(f32::from_bits(key.tracking)),
            line_spacing: f64::from(f32::from_bits(key.line_height).max(f32::EPSILON)),
            ..shaping::Options::new(f64::from(f32::from_bits(key.font_size).max(1.0)))
        },
    )?;

    let mut clusters = Vec::<(usize, draw::PathBuilder)>::new();
    let mut bounds = draw::rect_size([shaped.width(), shaped.height()]);
    let mut color_path = Path::builder();
    shaped.visit_clusters(|range, glyph| {
        if clusters
            .last()
            .is_none_or(|(index, _)| *index != range.start)
        {
            clusters.push((range.start, Path::builder()));
        }
        let (_, cluster) = clusters.last_mut().expect("current text cluster");
        let mut append = |path: Path| {
            if !path.as_slice().is_empty() {
                bounds = bounds.union(&draw::bounds(&path));
                cluster.extend_from_paths(&[path.as_slice()]);
            }
        };
        match glyph {
            PositionedGlyph::Outline(g) => append(draw::transform_path(
                draw::outline(&g.outline()?),
                Affine2::from_translation(Vec2::from_array(g.position)),
            )),
            PositionedGlyph::Raster(g) => {
                let mut append_color = |path: Path| {
                    color_path.extend_from_paths(&[path.as_slice()]);
                    append(path);
                };
                match RasterPaint::resolve(&g)? {
                    RasterPaint::Bitmap(image, rect) => {
                        append_color(bitmap_silhouette(&image, rect))
                    }
                    RasterPaint::Layers(layers) => {
                        for layer in layers {
                            append_color(draw::outline(&layer.outline));
                        }
                    }
                    RasterPaint::Outline(path) => append(draw::outline(&path)),
                }
            }
        }
        Ok(())
    })?;
    let underlines: Box<[_]> = match &shaped {
        portable::ShapedParagraph::Horizontal(layout)
            if key.inline_styles.iter().any(|style| style.underline) =>
        {
            portable::underlines(layout).map(draw::rect).collect()
        }
        _ => Box::default(),
    };
    let transform = Affine2::from_translation(-Vec2::new(bounds.min.x, bounds.min.y));
    let size = Vec2::new(bounds.width(), bounds.height());
    let mut path = Path::builder();
    let mut mask_units = Vec::with_capacity(clusters.len());
    let mut subpaths = Vec::new();
    let mut word = Path::builder();
    let mut word_subpaths = Vec::new();
    for (index, cluster) in clusters {
        let unit = draw::transform_path(cluster.build(), transform);
        if content[index..].starts_with(char::is_whitespace) {
            word_subpaths.push(std::mem::replace(&mut word, Path::builder()).build());
        }
        if !unit.as_slice().is_empty() {
            path.extend_from_paths(&[unit.as_slice()]);
            word.extend_from_paths(&[unit.as_slice()]);
            subpaths.push(unit.clone());
        }
        mask_units.push(unit);
    }
    word_subpaths.push(word.build());
    word_subpaths.retain(|path| !path.as_slice().is_empty());
    for &rect in &underlines {
        let line = draw::transform_path(draw::rounded_rect(rect, 0.), transform);
        path.extend_from_paths(&[line.as_slice()]);
    }
    let color_path = color_path.build();
    Ok(TextLayout {
        revision: NEXT_LAYOUT.fetch_add(1, Ordering::Relaxed),
        path: path.build(),
        underlines,
        mask_units,
        subpaths,
        word_subpaths,
        anchor: anchor(size, key.h_align, key.v_align),
        size,
        transform,
        shaped: Rc::new(shaped),
        runs: RefCell::default(),
        color_path: (!color_path.as_slice().is_empty())
            .then(|| draw::transform_path(color_path, transform)),
    })
}

// Trace the alpha boundary only for path effects. The GPU paints the original strike.
fn bitmap_silhouette(image: &ika::gpu::canvas::Bitmap, bounds: draw::Rect) -> Path {
    let pixels = image.pixels();
    let [width, height] = image.size().map(|side| side as usize);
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
        draw::Point::new(
            bounds.min.x + x as f32 * bounds.width() / width as f32,
            bounds.min.y + y as f32 * bounds.height() / height as f32,
        )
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
