//! Shared horizontal Parley layout and live font registration.

use crate::{Font, FontEpoch};
use parley::{
    Brush, FontContext, FontFamily, FontFamilyName, Layout, LayoutContext, RangedBuilder,
    StyleProperty,
    fontique::{Blob, Collection, CollectionOptions, FamilyId, GenericFamily},
    style::OverflowWrap,
};
use std::{
    cell::RefCell,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

type Faces = Vec<([u8; 32], Arc<Vec<u8>>)>;
static FACES: Mutex<Faces> = Mutex::new(Vec::new());
static DEFAULTS: OnceLock<(String, String)> = OnceLock::new();
static REVISION: AtomicU64 = AtomicU64::new(0);

// Fontique clones the system font database by Arc. Keep queries, application
// font registrations, generic overrides and source caches local to each thread.
#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
static SYSTEM_FONTS: std::sync::LazyLock<Collection> =
    std::sync::LazyLock::new(Collection::default);

#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
pub fn preload_system_fonts() {
    std::sync::LazyLock::force(&SYSTEM_FONTS);
}

pub(crate) fn font_context() -> FontContext {
    #[cfg(all(feature = "system", not(target_arch = "wasm32")))]
    {
        FontContext {
            collection: SYSTEM_FONTS.clone(),
            source_cache: Default::default(),
        }
    }
    #[cfg(any(not(feature = "system"), target_arch = "wasm32"))]
    {
        FontContext::new()
    }
}

struct Context {
    fonts: FontContext,
    faces: usize,
    #[cfg(not(target_arch = "wasm32"))]
    files: usize,
    #[cfg(not(target_arch = "wasm32"))]
    host_directories_loaded: bool,
    epoch: Option<FontEpoch>,
}

thread_local! {
    static LAYOUT: RefCell<LayoutContext<()>> = RefCell::default();
    static CONTEXT: RefCell<Context> = RefCell::new(Context {
        fonts: font_context(),
        faces: 0,
        #[cfg(not(target_arch = "wasm32"))]
        files: 0,
        #[cfg(not(target_arch = "wasm32"))]
        host_directories_loaded: false,
        epoch: None,
    });
}

pub fn epoch() -> FontEpoch {
    FontEpoch {
        revision: REVISION.load(Ordering::Acquire) + crate::application_font_revision(),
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

pub fn register_font_faces(faces: &[Arc<Vec<u8>>], max_bytes: usize) -> Result<(), String> {
    let mut registered = FACES.lock().expect("font registry poisoned");
    let mut isolated = isolated_fonts();
    let mut total = registered
        .iter()
        .map(|(_, bytes)| bytes.len())
        .sum::<usize>();
    let mut new = Vec::new();
    for bytes in faces {
        let key = shrimply_resource_pipeline::fingerprint::digest_bytes(bytes);
        if registered
            .iter()
            .chain(&new)
            .any(|(known, _)| known == &key)
        {
            continue;
        }
        total = total
            .checked_add(bytes.len())
            .filter(|size| *size <= max_bytes)
            .ok_or("registered font assets exceed the font byte budget")?;
        register(&mut isolated, bytes.clone())?;
        new.push((key, bytes.clone()));
    }
    if !new.is_empty() {
        registered.extend(new);
        REVISION.fetch_add(1, Ordering::Release);
        drop(registered);
        crate::notify_subscribers();
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn configure_web_fonts(sans: &str, monospace: &str) {
    DEFAULTS.get_or_init(|| {
        REVISION.fetch_add(1, Ordering::Release);
        (sans.to_owned(), monospace.to_owned())
    });
}

fn usable_family_id(collection: &mut Collection, family: &str) -> Option<FamilyId> {
    let id = collection.family_id(family)?;
    collection
        .family(id)
        .filter(|info| !info.fonts().is_empty())
        .map(|_| id)
}

pub fn family_available(family: &str) -> Result<bool, String> {
    CONTEXT.with_borrow_mut(|context| {
        context.sync()?;
        Ok(usable_family_id(&mut context.fonts.collection, family).is_some())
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
        if !self.host_directories_loaded
            && let Some(directories) = crate::system_font_directories()
        {
            self.fonts.collection.load_fonts_from_paths(directories);
            self.host_directories_loaded = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        for path in crate::application_font_files(self.files) {
            register(
                &mut self.fonts,
                Arc::new(std::fs::read(path).map_err(|error| error.to_string())?),
            )?;
            self.files += 1;
        }
        if let Some((sans, _)) = DEFAULTS.get() {
            for (generic, family) in [
                (GenericFamily::SystemUi, sans),
                (GenericFamily::Serif, sans),
            ] {
                if let Some(id) = usable_family_id(&mut self.fonts.collection, family) {
                    self.fonts
                        .collection
                        .set_generic_families(generic, [id].into_iter());
                }
            }
        }
        let collection = &mut self.fonts.collection;
        let sans = [
            usable_family_id(collection, Font::DEFAULT_SANS_SERIF_FAMILY),
            DEFAULTS
                .get()
                .and_then(|(fallback, _)| usable_family_id(collection, fallback)),
        ];
        if sans.iter().any(Option::is_some) {
            collection.set_generic_families(GenericFamily::SansSerif, sans.into_iter().flatten());
        }
        let mut mono = Vec::new();
        for family in [
            Some(Font::DEFAULT_MONOSPACE_FAMILY),
            DEFAULTS.get().map(|(_, fallback)| fallback.as_str()),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(id) = usable_family_id(collection, family)
                && !mono.contains(&id)
            {
                mono.push(id);
            }
        }
        let existing_mono: Vec<_> = collection
            .generic_families(GenericFamily::Monospace)
            .collect();
        for id in existing_mono {
            if collection
                .family(id)
                .is_some_and(|info| !info.fonts().is_empty())
                && !mono.contains(&id)
            {
                mono.push(id);
            }
        }
        if mono.is_empty() {
            for fallback in [
                "Droid Sans Mono",
                "DejaVu Sans Mono",
                "Roboto Mono",
                "Cutive Mono",
            ] {
                if let Some(id) = usable_family_id(collection, fallback) {
                    mono.push(id);
                    break;
                }
            }
        }
        if !mono.is_empty() {
            collection.set_generic_families(GenericFamily::Monospace, mono.into_iter());
        }
        self.epoch = Some(epoch);
        Ok(())
    }
}

/// Size, wrapping and source budget supplied by the caller.
#[derive(Clone, Copy)]
pub struct LayoutOptions {
    pub size: f32,
    pub width: Option<f32>,
    pub overflow_wrap: Option<OverflowWrap>,
    pub max_bytes: usize,
}

pub fn layout(
    font: &Font,
    text: &str,
    options: LayoutOptions,
    style: impl FnOnce(&mut RangedBuilder<'_, ()>),
) -> Result<Layout<()>, String> {
    LAYOUT.with_borrow_mut(|context| layout_with(context, font, text, options, style))
}

/// Shape styled text with caller-owned layout scratch and the shared font registry.
pub fn layout_with<B: Brush>(
    scratch: &mut LayoutContext<B>,
    font: &Font,
    text: &str,
    options: LayoutOptions,
    style: impl FnOnce(&mut RangedBuilder<'_, B>),
) -> Result<Layout<B>, String> {
    font.validate()?;
    if !options.size.is_finite()
        || options.size <= 0.
        || options
            .width
            .is_some_and(|width| !width.is_finite() || width < 0.)
    {
        return Err("text size or wrapping width is outside Parley's layout range".into());
    }
    if text.len() > options.max_bytes {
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
        let layout = build_layout(fonts, scratch, text, Some(family), options, style);
        if unavailable(&layout, text) {
            return Err("no font is available to shape this text".into());
        }
        Ok(layout)
    })
}

fn build_layout<B: Brush>(
    fonts: &mut FontContext,
    context: &mut LayoutContext<B>,
    text: &str,
    family: Option<FontFamily<'_>>,
    options: LayoutOptions,
    style: impl FnOnce(&mut RangedBuilder<'_, B>),
) -> Layout<B> {
    let mut builder = context.ranged_builder(fonts, text, 1., true);
    if let Some(family) = family {
        builder.push_default(StyleProperty::FontFamily(family));
    }
    builder.push_default(StyleProperty::FontSize(options.size));
    style(&mut builder);
    if let Some(wrap) = options.overflow_wrap {
        builder.push_default(StyleProperty::OverflowWrap(wrap));
    }
    let mut layout = builder.build(text);
    layout.break_all_lines(options.width);
    layout
}

fn unavailable<B: Brush>(layout: &Layout<B>, text: &str) -> bool {
    !text.trim().is_empty() && !layout.lines().any(|line| line.runs().next().is_some())
}

#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
pub fn system_outlines(
    text: &str,
    font_size: f32,
    max_bytes: usize,
) -> Result<Arc<crate::ShapedText>, String> {
    thread_local! {
        static SYSTEM: RefCell<(FontContext, LayoutContext<()>)> = RefCell::new((font_context(),LayoutContext::default()));
    }
    if !font_size.is_finite() || font_size <= 0. || text.len() > max_bytes {
        return Err("text size or source exceeds the glyph layout budget".into());
    }
    SYSTEM.with_borrow_mut(|(fonts, context)| {
        let options = LayoutOptions {
            size: font_size,
            width: None,
            overflow_wrap: None,
            max_bytes,
        };
        let layout = build_layout(fonts, context, text, None, options, |_| {});
        if unavailable(&layout, text) {
            return Err("no system font is available to shape this text".into());
        }
        super::outlines(&layout, max_bytes)
    })
}

#[cfg(all(feature = "system", target_arch = "wasm32"))]
pub fn system_outlines(
    text: &str,
    size: f32,
    max_bytes: usize,
) -> Result<Arc<crate::ShapedText>, String> {
    let shaped = layout(
        &Font::default(),
        text,
        LayoutOptions {
            size,
            width: None,
            overflow_wrap: None,
            max_bytes,
        },
        |_| {},
    )?;
    super::outlines(&shaped, max_bytes)
}
