//! Taffy measures text using Parley layout; Skrifa supplies the renderer's outlines.
use super::{Font, Fraction, ShapedText, TextSegment, bounds};
use ebi_core::{Element, Geometry, math::to_f64, text::Recipe};
use parley::{
    FontContext, FontFamily, FontFamilyName, FontStyle, FontWeight, Layout, LayoutContext,
    PositionedLayoutItem, StyleProperty,
    fontique::{Blob, Collection, CollectionOptions, GenericFamily},
    style::OverflowWrap,
};
use skrifa::{
    FontRef, MetadataProvider,
    instance::Size,
    outline::{DrawSettings, OutlinePen},
};
use std::{
    cell::RefCell,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

type Faces = Vec<(String, Arc<Vec<u8>>)>;
static FACES: Mutex<Faces> = Mutex::new(Vec::new());
static DEFAULTS: OnceLock<(String, String)> = OnceLock::new();
static REVISION: AtomicU64 = AtomicU64::new(0);

struct Context {
    fonts: FontContext,
    layout: LayoutContext<()>,
    faces: usize,
    #[cfg(not(target_arch = "wasm32"))]
    files: usize,
    epoch: Option<shrimply_fonts::FontEpoch>,
}

thread_local! {
    static CONTEXT: RefCell<Context> = RefCell::new(Context {
        fonts: FontContext::new(),
        layout: LayoutContext::new(),
        faces: 0,
        #[cfg(not(target_arch = "wasm32"))]
        files: 0,
        epoch: None,
    });
}

pub(super) fn epoch() -> shrimply_fonts::FontEpoch {
    shrimply_fonts::FontEpoch {
        revision: REVISION.load(Ordering::Acquire) + shrimply_fonts::application_font_revision(),
        serial: 0,
    }
}

fn register(context: &mut FontContext, bytes: Arc<Vec<u8>>) -> Result<(), String> {
    if context
        .collection
        .register_fonts(Blob::new(bytes), None)
        .is_empty()
    {
        return Err("font resource has no usable family".into());
    }
    Ok(())
}

pub fn register_font_faces(faces: &[Arc<Vec<u8>>]) -> Result<(), String> {
    let mut registered = FACES.lock().expect("font registry poisoned");
    let mut isolated = isolated_fonts();
    let mut total = registered
        .iter()
        .map(|(_, bytes)| bytes.len())
        .sum::<usize>();
    let mut new = Vec::new();
    for bytes in faces {
        let key = ebi_core::digest(bytes);
        if registered
            .iter()
            .chain(&new)
            .any(|(known, _)| known == &key)
        {
            continue;
        }
        total = total
            .checked_add(bytes.len())
            .filter(|size| *size <= crate::Limits::default().max_bytes)
            .ok_or("registered font assets exceed the font byte budget")?;
        register(&mut isolated, bytes.clone())?;
        new.push((key, bytes.clone()));
    }
    if !new.is_empty() {
        registered.extend(new);
        REVISION.fetch_add(1, Ordering::Release);
        drop(registered);
        shrimply_fonts::notify_subscribers();
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn configure_web_fonts(
    sans: &str,
    monospace: &str,
    faces: &[Arc<Vec<u8>>],
) -> Result<(), String> {
    register_font_faces(faces)?;
    for family in [sans, monospace] {
        if !family_available(family)? {
            return Err(format!("font files do not contain {family}"));
        }
    }
    if DEFAULTS
        .set((sans.to_owned(), monospace.to_owned()))
        .is_ok()
    {
        REVISION.fetch_add(1, Ordering::Release);
    }
    Ok(())
}

pub fn family_available(family: &str) -> Result<bool, String> {
    CONTEXT.with_borrow_mut(|context| {
        context.sync()?;
        Ok(context.fonts.collection.family_id(family).is_some())
    })
}

fn isolated_fonts() -> FontContext {
    FontContext {
        collection: Collection::new(CollectionOptions {
            system_fonts: false,
            ..Default::default()
        }),
        source_cache: Default::default(),
    }
}

impl Context {
    fn sync(&mut self) -> Result<(), String> {
        let epoch = epoch();
        if self.epoch == Some(epoch) {
            return Ok(());
        }
        let faces = FACES.lock().expect("font registry poisoned");
        for (_, bytes) in &faces[self.faces..] {
            register(&mut self.fonts, bytes.clone())?;
            self.faces += 1;
        }
        drop(faces);
        #[cfg(not(target_arch = "wasm32"))]
        for path in shrimply_fonts::application_font_files(self.files) {
            register(
                &mut self.fonts,
                Arc::new(std::fs::read(path).map_err(|error| error.to_string())?),
            )?;
            self.files += 1;
        }
        if let Some((sans, monospace)) = DEFAULTS.get() {
            for (generic, family) in [
                (GenericFamily::SansSerif, sans),
                (GenericFamily::SystemUi, sans),
                (GenericFamily::Serif, sans),
                (GenericFamily::Monospace, monospace),
            ] {
                if let Some(id) = self.fonts.collection.family_id(family) {
                    self.fonts
                        .collection
                        .set_generic_families(generic, [id].into_iter());
                }
            }
        }
        self.epoch = Some(epoch);
        Ok(())
    }
}

pub(super) fn validate(bytes: &[u8]) -> Result<(), String> {
    FontRef::from_index(bytes, 0)
        .map(|_| ())
        .map_err(|error| format!("invalid font: {error}"))
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum FontKey {
    Asset(usize),
    Family(Arc<[String]>, shrimply_fonts::FontEpoch),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ShapeKey {
    font: FontKey,
    text: String,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
}

type Shapes = ebi_core::cache::Cache<ShapeKey, (Font, Arc<ShapedText>)>;

pub(super) fn shape(
    font: &Font,
    text: &str,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
) -> Result<Arc<ShapedText>, String> {
    static CACHE: OnceLock<Mutex<Shapes>> = OnceLock::new();
    let max_bytes = crate::Limits::default().max_bytes;
    if text.len() > max_bytes {
        return Err("text exceeds its source byte budget".into());
    }
    let cache =
        CACHE.get_or_init(|| Mutex::new(ebi_core::cache::Cache::new(64 * 1024 * 1024, 2048)));
    let key = ShapeKey {
        font: match font {
            Font::Asset(bytes) => FontKey::Asset(Arc::as_ptr(bytes) as usize),
            Font::Family(names) => FontKey::Family(names.clone(), epoch()),
        },
        text: text.to_owned(),
        size,
        weight,
        italic,
        recipe,
    };
    if let Some(entry) = cache.lock().expect("font shape cache poisoned").get(&key) {
        return Ok(entry.1.clone());
    }
    let shape = outlines(&paragraph_layout(
        font,
        text,
        size,
        weight,
        italic,
        recipe,
        &mut [],
    )?)?;
    let retained = text.len()
        + std::mem::size_of_val(shape.outline.as_slice())
        + match font {
            Font::Asset(bytes) => bytes.len(),
            Font::Family(names) => names.iter().map(String::len).sum(),
        };
    let mut cache = cache.lock().expect("font shape cache poisoned");
    if let Some(entry) = cache.get(&key) {
        return Ok(entry.1.clone());
    }
    cache.insert(key, Arc::new((font.clone(), shape.clone())), retained);
    Ok(shape)
}

fn paragraph_layout(
    font: &Font,
    text: &str,
    size: Fraction,
    weight: Fraction,
    italic: bool,
    recipe: Option<Recipe>,
    carets: &mut [usize],
) -> Result<Layout<()>, String> {
    let max_bytes = crate::Limits::default().max_bytes;
    let width = recipe
        .and_then(|recipe| recipe.width)
        .map(to_f64)
        .transpose()?;
    // Parley shapes tabs as missing glyphs. Plain text uses eight-column tab
    // stops. Code measures its own tab widths before calling the same layout.
    const TEXT_TAB_SIZE: usize = 8;
    let expanded;
    let displayed = if text.contains('\t') {
        let mut line_column = 0;
        let mut output = String::with_capacity(text.len());
        let mut tabs = Vec::new();
        for (offset, character) in text.char_indices() {
            if character == '\t' {
                let columns = ebi_core::text::tab_columns(TEXT_TAB_SIZE, line_column);
                if output.len() + columns > max_bytes {
                    return Err("tab expansion exceeds the text byte budget".into());
                }
                if !carets.is_empty() {
                    tabs.push((offset, columns - 1));
                }
                output.extend(std::iter::repeat_n(' ', columns));
                line_column += columns;
            } else {
                output.push(character);
                if matches!(character, '\n' | '\r') {
                    line_column = 0;
                } else {
                    line_column += 1;
                }
            }
        }
        for caret in carets {
            *caret += tabs
                .iter()
                .take_while(|(at, _)| *at < *caret)
                .map(|(_, extra)| *extra)
                .sum::<usize>();
        }
        expanded = output;
        &expanded
    } else {
        text
    };
    let weight = FontWeight::new(to_f64(weight)? as f32);
    layout(font, displayed, size, width, recipe, |builder| {
        builder.push_default(StyleProperty::FontWeight(weight));
        if italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
    })
}

pub(crate) fn layout(
    font: &Font,
    text: &str,
    size: Fraction,
    width: Option<f64>,
    recipe: Option<Recipe>,
    style: impl FnOnce(&mut parley::RangedBuilder<'_, ()>),
) -> Result<Layout<()>, String> {
    font.validate()?;
    let size = to_f64(size)? as f32;
    let width = width.map(|width| width as f32);
    if !size.is_finite()
        || size <= 0.
        || width.is_some_and(|width| !width.is_finite() || width < 0.)
    {
        return Err("text size or wrapping width is outside Parley's layout range".into());
    }
    if text.len() > crate::Limits::default().max_bytes {
        return Err("text exceeds its source byte budget".into());
    }
    CONTEXT.with_borrow_mut(|context| {
        let mut asset_fonts;
        let (fonts, family) = match font {
            Font::Asset(bytes) => {
                asset_fonts = isolated_fonts();
                let registered = asset_fonts
                    .collection
                    .register_fonts(Blob::new(bytes.clone()), None);
                let family = registered
                    .first()
                    .and_then(|(id, _)| asset_fonts.collection.family_name(*id))
                    .ok_or("font asset has no usable family")?
                    .to_owned();
                (&mut asset_fonts, FontFamily::named(&family).into_owned())
            }
            Font::Family(families) => {
                context.sync()?;
                let names = families
                    .iter()
                    .filter_map(|name| FontFamilyName::parse(name).map(FontFamilyName::into_owned))
                    .collect::<Vec<_>>();
                (&mut context.fonts, FontFamily::List(names.into()))
            }
        };
        let mut builder = context.layout.ranged_builder(fonts, text, 1., true);
        builder.push_default(StyleProperty::FontFamily(family));
        builder.push_default(StyleProperty::FontSize(size));
        style(&mut builder);
        if let Some(recipe) = recipe {
            let wrap = match recipe.overflow_wrap {
                ebi_core::text::OverflowWrap::Normal => OverflowWrap::Normal,
                ebi_core::text::OverflowWrap::BreakWord => OverflowWrap::BreakWord,
                ebi_core::text::OverflowWrap::Anywhere => OverflowWrap::Anywhere,
            };
            builder.push_default(StyleProperty::OverflowWrap(wrap));
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(width);
        if !text.trim().is_empty() && !layout.lines().any(|line| line.runs().next().is_some()) {
            return Err("no font is available to shape this text".into());
        }
        Ok(layout)
    })
}

pub(crate) fn caret_element(
    layout: &Layout<()>,
    cursor: &ebi_core::text::Cursor,
    (id, index): (&str, usize),
    offset: usize,
    row: Option<(f64, f64, f64)>,
) -> Result<Element, String> {
    use ebi_core::{Geometry, Number, Unit, math, text::CursorShape};
    use parley::{Affinity, Cursor};
    let caret = Cursor::from_byte_index(layout, offset, Affinity::Downstream);
    let bounds = caret.geometry(layout, 0.);
    let (left, top, height) = row.unwrap_or((
        0.,
        bounds.y0 - f64::from(first_baseline(layout)),
        bounds.y1 - bounds.y0,
    ));
    let cluster = caret.downstream_cluster(layout);
    let width = match cursor.width {
        Some(width) => width,
        None if cursor.shape == CursorShape::Bar => 2.into(),
        None => {
            let advance = cluster.as_ref().map(|cluster| f64::from(cluster.advance()));
            math::from_f64(
                advance
                    .filter(|width| *width > 0.)
                    .unwrap_or(height / 2.)
                    .max(1.),
            )?
        }
    };
    let x = match cursor.shape {
        CursorShape::Bar => bounds.x0 - math::to_f64(width)? / 2.,
        CursorShape::Block if cluster.is_some_and(|cluster| cluster.is_rtl()) => {
            bounds.x0 - math::to_f64(width)?
        }
        CursorShape::Block => bounds.x0,
    };
    let mut element = crate::code::view::element(
        format!("{id}/@cursor/{index}"),
        Arc::new(Geometry::Box {
            children: Default::default(),
            radius: cursor.radius.into(),
        }),
        [left + x, top],
        cursor.color.clone(),
        1.into(),
    );
    element.layout.width = Some(Number {
        value: width,
        unit: Unit::Length,
    });
    element.layout.height = Some(Number {
        value: math::from_f64(height.max(1.))?,
        unit: Unit::Length,
    });
    Ok(element)
}

fn first_baseline(layout: &Layout<()>) -> f32 {
    layout
        .lines()
        .next()
        .map_or(0., |line| line.metrics().baseline)
}

fn outlines(layout: &Layout<()>) -> Result<Arc<ShapedText>, String> {
    let baseline = first_baseline(layout);
    let advance = f64::from(layout.full_width());
    let mut pen = Pen {
        outline: Vec::new(),
        offset: [0.; 2],
        skew: 0.,
        current: [0.; 2],
        bounds: [
            0.,
            f64::from(-baseline),
            advance,
            f64::from(layout.height() - baseline),
        ],
    };
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyphs) = item else {
                continue;
            };
            let run = glyphs.run();
            let font = run.font();
            let synthesis = run.synthesis();
            pen.skew = synthesis
                .skew()
                .map_or(0., |angle| angle.to_radians().tan());
            let face = FontRef::from_index(font.data.as_ref(), font.index)
                .map_err(|error| format!("text font: {error}"))?;
            let outlines = face.outline_glyphs();
            let coords: Vec<_> = run
                .normalized_coords()
                .iter()
                .map(|coord| skrifa::instance::NormalizedCoord::from_bits(coord.to_bits()))
                .collect();
            let settings = || DrawSettings::unhinted(Size::new(run.font_size()), coords.as_slice());
            for glyph in glyphs.positioned_glyphs() {
                if glyph.id == 0 {
                    return Err("font has a missing glyph; supply an Ebi Font asset with the necessary glyphs".into());
                }
                let outline = outlines
                    .get(glyph.id.into())
                    .ok_or("color/bitmap glyphs require an outline font for Ebi Text")?;
                pen.offset = [f64::from(glyph.x), f64::from(glyph.y - baseline)];
                outline
                    .draw(settings(), &mut pen)
                    .map_err(|error| format!("glyph outline: {error}"))?;
                if synthesis.embolden() {
                    // Overlapping nonzero-filled contours give single-face fonts a bolder stroke.
                    pen.offset[0] += f64::from(run.font_size()) / 24.;
                    outline
                        .draw(settings(), &mut pen)
                        .map_err(|error| format!("bold glyph outline: {error}"))?;
                }
                if pen.outline.len()
                    > crate::Limits::default().max_bytes / std::mem::size_of::<TextSegment>()
                {
                    return Err("text exceeds its glyph outline byte budget".into());
                }
            }
        }
    }
    Ok(Arc::new(ShapedText::from_outlines(
        pen.bounds,
        pen.outline,
        advance,
        [0., f64::from(-baseline)],
    )))
}

struct Pen {
    outline: Vec<TextSegment>,
    current: [f64; 2],
    offset: [f64; 2],
    skew: f32,
    bounds: [f64; 4],
}

impl Pen {
    fn point(&mut self, x: f32, y: f32) -> [f64; 2] {
        let point = [
            self.offset[0] + f64::from(x + self.skew * y),
            self.offset[1] - f64::from(y),
        ];
        for (axis, value) in point.into_iter().enumerate() {
            self.bounds[axis] = self.bounds[axis].min(value);
            self.bounds[axis + 2] = self.bounds[axis + 2].max(value);
        }
        point
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Move(self.current));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Line(self.current));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let control = self.point(cx, cy);
        let end = self.point(x, y);
        let cubic = |point: [f64; 2]| {
            std::array::from_fn(|axis| point[axis] + (control[axis] - point[axis]) * (2. / 3.))
        };
        self.outline
            .push(TextSegment::Curve(cubic(self.current), cubic(end), end));
        self.current = end;
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let a = self.point(ax, ay);
        let b = self.point(bx, by);
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Curve(a, b, self.current));
    }
    fn close(&mut self) {
        self.outline.push(TextSegment::Close);
    }
}

pub(super) fn resolve_pending(element: &mut Element) -> Result<(), String> {
    resolve_text(element)?;
    let Geometry::Text {
        edit: Some(edit), ..
    } = element.geometry.as_ref()
    else {
        return Ok(());
    };
    let fragments = crate::code::view::text_edit_fragments(element, edit)?;
    let edited_bounds = fragments
        .iter()
        .filter_map(|fragment| match fragment.geometry.as_ref() {
            Geometry::Text { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .reduce(ebi_core::verify::Bounds::union);
    let Geometry::Text {
        edit: Some(edit),
        bounds,
        ..
    } = Arc::make_mut(&mut element.geometry)
    else {
        unreachable!("resolved text edit");
    };
    let empty = ebi_core::Vec2::zero(ebi_core::Unit::Length);
    *bounds = edited_bounds.unwrap_or(ebi_core::verify::Bounds {
        min: empty,
        max: empty,
    });
    Arc::make_mut(edit).fragments = fragments;
    Ok(())
}

pub(crate) fn resolve_text(element: &mut Element) -> Result<f64, String> {
    let recipe = element.layout.text.recipe(false);
    let Geometry::Text {
        text,
        font,
        size,
        outline,
        bounds: current,
        pending,
        ..
    } = Arc::make_mut(&mut element.geometry)
    else {
        return Err("native text resolution requires Text geometry".into());
    };
    let style = &mut element.layout.text;
    let weight = style.font_weight();
    let (shaped, cursor_elements) = if style.cursors.is_empty() {
        let normalized = normalized_text(text, recipe.white_space)?;
        (
            shape(font, &normalized, *size, weight, false, Some(recipe))?,
            Default::default(),
        )
    } else {
        let mut source = ebi_core::code::view::SourceIndex::new(text);
        let mut locations: Vec<_> = style
            .cursors
            .iter()
            .enumerate()
            .filter_map(|(index, cursor)| {
                let at = source.at(cursor.line, cursor.column).ok()?;
                Some((at, index))
            })
            .collect();
        locations.sort_unstable();
        let mut next = 0;
        let mut offsets = Vec::with_capacity(locations.len());
        let displayed =
            ebi_core::text::normalize_with(text, recipe.white_space, |original, byte| {
                while locations.get(next).is_some_and(|(at, _)| *at <= original) {
                    offsets.push(byte);
                    next += 1;
                }
            });
        offsets.resize(locations.len(), displayed.len());
        let layout = paragraph_layout(
            font,
            &displayed,
            *size,
            weight,
            false,
            Some(recipe),
            &mut offsets,
        )?;
        let cursors = locations
            .into_iter()
            .zip(offsets)
            .map(|((_, index), offset)| {
                caret_element(
                    &layout,
                    &style.cursors[index],
                    (&element.id, index),
                    offset,
                    None,
                )
            })
            .collect::<Result<_, _>>()?;
        (outlines(&layout)?, cursors)
    };
    style.resolved = Some(recipe);
    style.cursor_elements = cursor_elements;
    *current = bounds(&shaped);
    *outline = shaped.outline.clone();
    *pending = false;
    Ok(shaped.advance)
}

fn normalized_text(
    source: &Arc<str>,
    mode: ebi_core::text::WhiteSpace,
) -> Result<Arc<str>, String> {
    use ebi_core::{cache::Cache, text};
    type Normalized = Cache<(usize, text::WhiteSpace), (Arc<str>, Arc<str>)>;
    static CACHE: OnceLock<Mutex<Normalized>> = OnceLock::new();
    let max_bytes = crate::Limits::default().max_bytes;
    let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(max_bytes, 256)));
    let key = (Arc::as_ptr(source) as *const () as usize, mode);
    if let Some(entry) = cache
        .lock()
        .expect("text normalization cache poisoned")
        .get(&key)
    {
        return Ok(entry.1.clone());
    }
    let normalized: Arc<str> = text::normalize_plain(source, mode).into();
    let bytes = std::mem::size_of_val(&key) + source.len() + normalized.len();
    if bytes > max_bytes {
        return Err("normalized text exceeds its retained byte budget".into());
    }
    cache
        .lock()
        .expect("text normalization cache poisoned")
        .insert(key, Arc::new((source.clone(), normalized.clone())), bytes);
    Ok(normalized)
}

#[cfg(all(test, feature = "native-text"))]
mod normalization_tests {
    use super::*;
    #[test]
    fn label_width_changes_share_normalization_without_allocating_source_maps() {
        let source: Arc<str> = "  A   paragraph\nwith source spaces  ".into();
        let first = normalized_text(&source, ebi_core::text::WhiteSpace::Normal).unwrap();
        assert_eq!(first.as_ref(), "A paragraph with source spaces");
        for _ in 0..20 {
            assert!(Arc::ptr_eq(
                &first,
                &normalized_text(&source, ebi_core::text::WhiteSpace::Normal).unwrap()
            ));
        }
        let preserved = normalized_text(&source, ebi_core::text::WhiteSpace::PreWrap).unwrap();
        assert_ne!(first.as_ref(), preserved.as_ref());
    }
}
