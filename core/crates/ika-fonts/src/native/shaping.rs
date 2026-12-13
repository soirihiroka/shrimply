//! One native shaping pipeline for editor text, 3D text and headless Ebi.
//! Pango layouts remain on their owning thread; immutable outlines share one
//! byte-bounded cache across threads and renderers.
use super::{PreparedFont, glyph_is_color, prepare, system_font_epoch, valid_pango_dim};
pub use crate::ShapedText;
use crate::{Font, FontEpoch, TextSegment};
use shrimply_resource_pipeline::cache::Cache;
use std::{
    cell::{OnceCell, RefCell},
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    rc::Rc,
    sync::{Arc, Mutex, OnceLock, Weak},
};

pub const MAX_TEXT_BYTES: usize = 1_048_576;
const MAX_SHAPED_BYTES: usize = 64 * 1024 * 1024;
const MAX_SHAPED_ENTRIES: usize = 4096;
const MAX_NATIVE_ENTRIES: usize = 512;
const PANGO_SCALE: f64 = pango::SCALE as f64;

#[derive(Clone)]
struct HashedText {
    text: Arc<str>,
    hash: u64,
}

impl HashedText {
    fn new(text: Arc<str>) -> Result<Self, String> {
        if text.len() > MAX_TEXT_BYTES {
            return Err("text content exceeds its byte budget".into());
        }
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        Ok(Self {
            text,
            hash: hasher.finish(),
        })
    }
}

impl PartialEq for HashedText {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && (Arc::ptr_eq(&self.text, &other.text) || self.text == other.text)
    }
}
impl Eq for HashedText {}
impl Hash for HashedText {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

#[derive(Clone)]
pub struct Options {
    pub size: f64,
    pub weight: i32,
    pub style: pango::Style,
    pub variations: Vec<(String, f32)>,
    pub vertical: bool,
    pub alignment: pango::Alignment,
    pub justify: bool,
    pub tracking: f64,
    pub line_spacing: f64,
    pub width: Option<f64>,
    pub wrap: pango::WrapMode,
}

impl Options {
    pub fn new(size: f64) -> Self {
        Self {
            size,
            weight: 400,
            style: pango::Style::Normal,
            variations: vec![],
            vertical: false,
            alignment: pango::Alignment::Left,
            justify: false,
            tracking: 0.,
            line_spacing: 1.,
            width: None,
            wrap: pango::WrapMode::Word,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum FontKey {
    Asset(usize),
    Family(Arc<[String]>),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    font: FontKey,
    epoch: Option<FontEpoch>,
    text: HashedText,
    size: u64,
    weight: i32,
    style: pango::Style,
    variations: Arc<[(String, u32)]>,
    vertical: bool,
    alignment: pango::Alignment,
    justify: bool,
    tracking: u64,
    line_spacing: u64,
    width: Option<u64>,
    wrap: pango::WrapMode,
}

impl Key {
    fn retained_bytes(&self) -> usize {
        let families = match &self.font {
            FontKey::Family(names) => {
                size_of_val(names.as_ref()) + names.iter().map(String::capacity).sum::<usize>()
            }
            FontKey::Asset(_) => 0,
        };
        2 * size_of::<Self>()
            + self.text.text.len()
            + families
            + size_of_val(self.variations.as_ref())
            + self
                .variations
                .iter()
                .map(|(axis, _)| axis.capacity())
                .sum::<usize>()
    }
}

pub struct Metrics {
    pub bounds: [f64; 4],
    pub advance: f64,
    pub origin: [f64; 2],
    pub missing_glyphs: i32,
    pub color_glyphs: bool,
}

/// One visually ordered outline from a shaped Pango layout. `cluster` is a UTF-8 byte offset.
pub struct GlyphOutline {
    pub cluster: usize,
    pub position: [f64; 2],
    pub advance: f64,
    pub outline: Vec<TextSegment>,
}

pub struct NativeLayout {
    prepared: PreparedFont,
    key: Key,
    pub metrics: Metrics,
    asset: Option<Weak<Vec<u8>>>,
    asset_bytes: usize,
    shaped: OnceCell<Arc<ShapedText>>,
}

thread_local! {
    static LAYOUTS: RefCell<Cache<Key, NativeLayout, Rc<NativeLayout>>> =
        RefCell::new(Cache::new(MAX_SHAPED_BYTES, MAX_NATIVE_ENTRIES));
}

fn outlines() -> &'static Mutex<Cache<Key, ShapedText>> {
    static CACHE: OnceLock<Mutex<Cache<Key, ShapedText>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_SHAPED_BYTES, MAX_SHAPED_ENTRIES)))
}

fn asset_alive(asset: &Option<Weak<Vec<u8>>>) -> bool {
    asset.as_ref().is_none_or(|a| a.strong_count() > 0)
}

fn cached_outline(key: &Key) -> Option<Arc<ShapedText>> {
    outlines()
        .lock()
        .expect("native outline cache poisoned")
        .get(key)
        .filter(|s| asset_alive(&s.asset))
}

fn recording_canvas() -> Result<cairo::Context, String> {
    let surface =
        cairo::RecordingSurface::create(cairo::Content::Alpha, None).map_err(|e| e.to_string())?;
    cairo::Context::new(&surface).map_err(|e| e.to_string())
}

fn union_bounds(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

macro_rules! for_each_run {
    ($layout:expr, |$runs:ident, $run:ident| $body:block) => {{
        let mut $runs = $layout.iter();
        loop {
            if let Some($run) = $runs.run_readonly() $body
            if !$runs.next_run() {
                break;
            }
        }
    }};
}

fn build_key(font: &Font, text: Arc<str>, options: &Options) -> Result<Key, String> {
    if !valid_pango_dim(options.size, false)
        || options.width.is_some_and(|w| !valid_pango_dim(w, true))
        || !options.tracking.is_finite()
        || !options.line_spacing.is_finite()
        || options.line_spacing <= 0.
        || options.line_spacing > f64::from(f32::MAX)
    {
        return Err("native text size, spacing and tracking must be finite with positive size and line spacing".into());
    }
    let mut variations: Vec<_> = options
        .variations
        .iter()
        .filter(|(axis, _)| axis != "wght" && axis != "ital")
        .map(|(axis, value)| (axis.clone(), value.to_bits()))
        .collect();
    if variations.iter().any(|(axis, bits)| {
        axis.len() != 4
            || !axis.bytes().all(|b| b.is_ascii_graphic())
            || !f32::from_bits(*bits).is_finite()
    }) {
        return Err(
            "font variation axes require four printable ASCII characters and finite values".into(),
        );
    }
    variations.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    variations.dedup_by(|a, b| a.0 == b.0);
    Ok(Key {
        font: match font {
            Font::Asset(bytes) => FontKey::Asset(Arc::as_ptr(bytes) as usize),
            Font::Family(names) => FontKey::Family(names.clone()),
        },
        epoch: matches!(font, Font::Family(_))
            .then(system_font_epoch)
            .flatten(),
        text: HashedText::new(text)?,
        size: options.size.to_bits(),
        weight: options.weight.clamp(1, 1000),
        style: options.style,
        variations: variations.into(),
        vertical: options.vertical,
        alignment: options.alignment,
        justify: options.justify,
        tracking: options.tracking.to_bits(),
        line_spacing: options.line_spacing.to_bits(),
        width: options.width.map(f64::to_bits),
        wrap: options.wrap,
    })
}

/// The shared immutable outline artifact; hits allocate no Pango layout or path.
pub fn shape(font: &Font, text: &str, options: &Options) -> Result<Arc<ShapedText>, String> {
    let key = build_key(font, text.into(), options)?;
    if let Some(shaped) = cached_outline(&key) {
        return Ok(shaped);
    }
    Ok(layout_with_key(font, options, key)?.shaped()?.clone())
}

/// Native layout evidence for editor glyph masks and color glyphs.
pub fn layout(font: &Font, text: &str, options: &Options) -> Result<Rc<NativeLayout>, String> {
    layout_with_key(font, options, build_key(font, text.into(), options)?)
}

fn layout_with_key(
    font: &Font,
    options: &Options,
    mut key: Key,
) -> Result<Rc<NativeLayout>, String> {
    if let Some(native) = LAYOUTS
        .with_borrow_mut(|cache| cache.get(&key))
        .filter(|n| asset_alive(&n.asset))
    {
        return Ok(native);
    }
    let prepared = prepare(font, options.size)?;
    let layout = &prepared.layout;
    let mut description = layout
        .font_description()
        .ok_or("native text has no font description")?;
    description.set_color(pango::FontColor::DontCare);
    description.set_weight(pango::Weight::__Unknown(key.weight));
    description.set_style(key.style);
    let variations: Vec<_> = key
        .variations
        .iter()
        .map(|(axis, bits)| format!("{axis}={}", f32::from_bits(*bits)))
        .chain(std::iter::once(format!("wght={}", key.weight)))
        .chain((key.style == pango::Style::Italic).then(|| "ital=1".to_string()))
        .collect();
    description.set_variations(Some(&variations.join(",")));
    layout.set_font_description(Some(&description));
    let attrs = layout.attributes().unwrap_or_default();
    if options.width.is_some() {
        attrs.insert(pango::AttrInt::new_insert_hyphens(false));
    }
    if options.tracking != 0. {
        let tracking = options.tracking * PANGO_SCALE;
        if tracking.abs() > f64::from(i32::MAX) {
            return Err("text tracking exceeds Pango's range".into());
        }
        attrs.insert(pango::AttrInt::new_letter_spacing(tracking.round() as i32));
    }
    layout.set_attributes(Some(&attrs));
    if let Some(width) = options.width {
        layout.set_width((width * PANGO_SCALE).round() as i32);
        layout.set_wrap(options.wrap);
    }
    if options.line_spacing != 1. {
        layout.set_line_spacing(options.line_spacing as f32);
    }
    let canvas = recording_canvas()?;
    if options.vertical {
        canvas.rotate(std::f64::consts::FRAC_PI_2);
    }
    let context = layout.context();
    pangocairo::functions::update_context(&canvas, &context);
    context.set_base_gravity(if options.vertical {
        pango::Gravity::East
    } else {
        pango::Gravity::South
    });
    context.set_gravity_hint(pango::GravityHint::Natural);
    layout.context_changed();
    layout.set_text(&key.text.text);
    let (_, natural) = layout.extents();
    if options.width.is_none() && (options.alignment != pango::Alignment::Left || options.justify) {
        layout.set_width(natural.width().max(1));
    }
    layout.set_alignment(options.alignment);
    layout.set_justify(options.justify);
    layout.set_justify_last_line(options.justify);
    let baseline = f64::from(layout.baseline()) / PANGO_SCALE;
    let origin = if options.vertical {
        [baseline, 0.]
    } else {
        [0., -baseline]
    };
    let (ink, logical) = layout.extents();
    let rect = |r: &pango::Rectangle| {
        let [x, y, w, h] =
            [r.x(), r.y(), r.width(), r.height()].map(|v| f64::from(v) / PANGO_SCALE);
        if options.vertical {
            [-y - h + origin[0], x, -y + origin[0], x + w]
        } else {
            [x, y + origin[1], x + w, y + h + origin[1]]
        }
    };
    let bounds = union_bounds(rect(&ink), rect(&logical));
    if bounds.iter().any(|v| !v.is_finite()) {
        return Err("Pango text bounds overflow".into());
    }
    let mut color_glyphs = false;
    for_each_run!(layout, |runs, run| {
        color_glyphs |= run.glyph_string().glyph_info().iter().any(glyph_is_color);
    });
    let metrics = Metrics {
        bounds,
        origin,
        advance: f64::from(natural.width()) / PANGO_SCALE,
        missing_glyphs: layout.unknown_glyphs_count(),
        color_glyphs,
    };
    let (asset, asset_bytes) = match font {
        Font::Asset(bytes) => (Some(Arc::downgrade(bytes)), bytes.len()),
        Font::Family(_) => (None, 0),
    };
    if key.epoch.is_some() {
        key.epoch = system_font_epoch();
    }
    let native = Rc::new(NativeLayout {
        prepared,
        key: key.clone(),
        metrics,
        asset,
        asset_bytes,
        shaped: OnceCell::new(),
    });
    let retained = native.retained_bytes(0);
    LAYOUTS.with_borrow_mut(|cache| cache.insert(key, native.clone(), retained));
    Ok(native)
}

impl NativeLayout {
    pub fn layout(&self) -> &pango::Layout {
        &self.prepared.layout
    }

    fn retained_bytes(&self, outline_len: usize) -> usize {
        size_of::<Self>()
            + self.key.retained_bytes()
            + self.asset_bytes
            + self.key.text.text.len().saturating_mul(128)
            + outline_len * size_of::<TextSegment>()
    }

    /// Read horizontal glyph outlines when a caller needs to position individual clusters.
    pub fn glyph_outlines(&self) -> Result<Vec<GlyphOutline>, String> {
        if self.key.vertical || self.metrics.color_glyphs {
            return Err("individual outlines require horizontal non-color glyphs".into());
        }
        let canvas = recording_canvas()?;
        let layout = self.layout();
        let mut single = pango::GlyphString::new();
        single.set_size(1);
        let mut out = Vec::new();
        let mut bytes = 0;
        for_each_run!(layout, |runs, run| {
            let item = run.item();
            let font = item.analysis().font();
            let glyphs = run.glyph_string();
            let (_, logical) = runs.run_extents();
            let mut x = f64::from(logical.x()) / PANGO_SCALE;
            let y = f64::from(runs.run_baseline() - layout.baseline()) / PANGO_SCALE;
            for (glyph, &cluster) in glyphs.glyph_info().iter().zip(glyphs.log_clusters()) {
                canvas.new_path();
                canvas.move_to(0., 0.);
                single.glyph_info_mut()[0] = *glyph;
                pangocairo::functions::glyph_string_path(&canvas, &font, &mut single);
                let outline = extract_outline(&canvas)?;
                bytes += size_of::<GlyphOutline>() + outline.len() * size_of::<TextSegment>();
                if bytes > MAX_SHAPED_BYTES {
                    return Err(
                        "individual glyph outlines exceed the native outline byte budget".into(),
                    );
                }
                let advance = f64::from(glyph.geometry().width()) / PANGO_SCALE;
                out.push(GlyphOutline {
                    cluster: (item.offset() + cluster) as usize,
                    position: [x, y],
                    advance,
                    outline,
                });
                x += advance;
            }
        });
        Ok(out)
    }

    /// Outlines are produced lazily only when a renderer asks for them.
    pub fn shaped(&self) -> Result<&Arc<ShapedText>, String> {
        if self.shaped.get().is_none() {
            let shaped = match cached_outline(&self.key) {
                Some(existing) => existing,
                None => {
                    let canvas = recording_canvas()?;
                    let baseline = if self.key.vertical {
                        canvas.rotate(std::f64::consts::FRAC_PI_2);
                        self.metrics.origin[0]
                    } else {
                        -self.metrics.origin[1]
                    };
                    canvas.move_to(0., -baseline);
                    pangocairo::functions::layout_path(&canvas, self.layout());
                    canvas.identity_matrix();
                    let (l, t, r, b) = canvas.path_extents().map_err(|e| e.to_string())?;
                    let outline = extract_outline(&canvas)?;
                    let shaped = Arc::new(ShapedText {
                        bounds: union_bounds([l, t, r, b], self.metrics.bounds),
                        outline: Arc::new(outline),
                        origin: self.metrics.origin,
                        advance: self.metrics.advance,
                        missing_glyphs: self.metrics.missing_glyphs,
                        color_glyphs: self.metrics.color_glyphs,
                        asset: self.asset.clone(),
                    });
                    let bytes = size_of::<ShapedText>()
                        + self.key.retained_bytes()
                        + shaped.outline.len() * size_of::<TextSegment>();
                    if bytes > MAX_SHAPED_BYTES {
                        return Err("shaped text exceeds the native outline byte budget".into());
                    }
                    let mut cache = outlines().lock().expect("native outline cache poisoned");
                    match cache.get(&self.key).filter(|s| asset_alive(&s.asset)) {
                        Some(existing) => existing,
                        None => {
                            cache.insert(self.key.clone(), shaped.clone(), bytes);
                            shaped
                        }
                    }
                }
            };
            let retained = self.retained_bytes(shaped.outline.len());
            LAYOUTS.with_borrow_mut(|cache| {
                if let Some(native) = cache.get(&self.key) {
                    cache.insert(self.key.clone(), native, retained);
                }
            });
            self.shaped
                .set(shaped)
                .map_err(|_| "native outline initialized twice")?;
        }
        Ok(self.shaped.get().expect("initialized native outline"))
    }
}

fn extract_outline(canvas: &cairo::Context) -> Result<Vec<TextSegment>, String> {
    Ok(canvas
        .copy_path()
        .map_err(|e| e.to_string())?
        .iter()
        .map(|segment| match segment {
            cairo::PathSegment::MoveTo(p) => TextSegment::Move([p.0, p.1]),
            cairo::PathSegment::LineTo(p) => TextSegment::Line([p.0, p.1]),
            cairo::PathSegment::CurveTo(a, b, c) => {
                TextSegment::Curve([a.0, a.1], [b.0, b.1], [c.0, c.1])
            }
            cairo::PathSegment::ClosePath => TextSegment::Close,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variation_key_clones_share_and_charge_their_immutable_payload() {
        let font = Font::default();
        let plain = build_key(&font, "same text".into(), &Options::new(18.)).unwrap();
        let mut options = Options::new(18.);
        options.variations = vec![("wdth".into(), 90.), ("opsz".into(), 24.)];
        let varied = build_key(&font, "same text".into(), &options).unwrap();
        let indexed = varied.clone();
        assert!(Arc::ptr_eq(&varied.variations, &indexed.variations));
        let payload = size_of_val(varied.variations.as_ref())
            + varied
                .variations
                .iter()
                .map(|(a, _)| a.len())
                .sum::<usize>();
        assert!(varied.retained_bytes() >= plain.retained_bytes() + payload);
    }

    #[test]
    fn constrained_wrap_never_fabricates_hyphens() {
        let font = Font::default();
        let text = "A".repeat(100);
        let mut options = Options::new(14.);
        options.width = Some(80.);
        options.wrap = pango::WrapMode::WordChar;
        let native = layout(&font, &text, &options).unwrap();
        let mut glyphs = 0;
        for_each_run!(native.layout(), |runs, run| {
            glyphs += run.glyph_string().glyph_info().len();
        });
        assert_eq!(
            glyphs,
            text.len(),
            "emergency line breaks must not insert visible hyphens"
        );
        assert!(native.layout().line_count() > 1);
        assert!(Arc::ptr_eq(
            native.shaped().unwrap(),
            layout(&font, &text, &options).unwrap().shaped().unwrap()
        ));
    }

    #[test]
    fn cache_keys_hash_fixed_metadata_and_measurement_defers_outlines() {
        #[derive(Default)]
        struct Counter(usize);
        impl Hasher for Counter {
            fn finish(&self) -> u64 {
                self.0 as u64
            }
            fn write(&mut self, bytes: &[u8]) {
                self.0 += bytes.len();
            }
        }
        let font = Font::default();
        let options = Options::new(14.);
        let short = build_key(&font, Arc::from("small"), &options).unwrap();
        let large = build_key(&font, Arc::from("a".repeat(50_000)), &options).unwrap();
        let (mut a, mut b) = (Counter::default(), Counter::default());
        short.hash(&mut a);
        large.hash(&mut b);
        assert_eq!(a.0, b.0, "source hashing must not depend on byte length");
        assert!(short == build_key(&font, Arc::from("small"), &options).unwrap());
        let native = layout(&font, "only metrics are needed", &options).unwrap();
        assert!(native.metrics.advance > 0.);
        assert!(
            native.shaped.get().is_none(),
            "measurement must build no unused outline"
        );
        assert!(!native.shaped().unwrap().outline.is_empty());
        assert!(native.shaped.get().is_some());
        let first = HashedText::new(Arc::from("shared across views")).unwrap();
        let mut collision = HashedText::new(Arc::from("different contents")).unwrap();
        collision.hash = first.hash;
        assert!(
            first != collision,
            "hash collisions must still compare contents"
        );
    }
}
