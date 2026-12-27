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

type Faces = Vec<([u8; 32], Blob<u8>)>;
struct Registry {
    faces: Faces,
    asset_bytes: usize,
}
static FACES: Mutex<Registry> = Mutex::new(Registry {
    faces: Vec::new(),
    asset_bytes: 0,
});
static DEFAULTS: OnceLock<(String, String)> = OnceLock::new();
static LOCALE: Mutex<Option<String>> = Mutex::new(None);
static REVISION: AtomicU64 = AtomicU64::new(0);

#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
static SYSTEM_FONTS: std::sync::LazyLock<FontContext> = std::sync::LazyLock::new(|| {
    FontContext {
        #[cfg(target_os = "linux")]
        collection: linux_fonts(),
        #[cfg(not(target_os = "linux"))]
        collection: Collection::default(),
        // Workers share source bytes and their identity, but have independent layout state.
        source_cache: parley::fontique::SourceCache::new_shared(),
    }
});

#[cfg(all(feature = "system", target_os = "linux"))]
fn linux_fonts() -> Collection {
    use std::{env, path::PathBuf};
    // Read the host's font directories and preferred families without linking
    // libfontconfig, FreeType or a desktop toolkit into the renderer.
    let mut config = fontconfig_parser::FontConfig::default();
    let file = env::var_os("FONTCONFIG_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/etc/fonts/fonts.conf".into());
    let _ = config.merge_config(&file);
    let mut dirs = config
        .dirs
        .into_iter()
        .map(|dir| dir.path)
        .collect::<std::collections::BTreeSet<_>>();
    if dirs.is_empty() {
        dirs.extend([
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ]);
        if let Some(home) = env::home_dir() {
            dirs.insert(home.join(".fonts"));
            dirs.insert(
                env::var_os("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join(".local/share"))
                    .join("fonts"),
            );
        }
    }
    let mut collection = Collection::default();
    collection.load_fonts_from_paths(dirs);
    let sans = ["Noto Sans", "DejaVu Sans", "Liberation Sans"];
    for (generic, name, fallback) in [
        (GenericFamily::SystemUi, "system-ui", sans.as_slice()),
        (GenericFamily::SansSerif, "sans-serif", &sans),
        (
            GenericFamily::Serif,
            "serif",
            &["Noto Serif", "DejaVu Serif", "Liberation Serif"],
        ),
        (
            GenericFamily::Monospace,
            "monospace",
            &["Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono"],
        ),
        (GenericFamily::Emoji, "emoji", &["Noto Color Emoji"]),
    ] {
        let mut names: Vec<_> = config
            .aliases
            .iter()
            .filter(|a| a.alias == name)
            .flat_map(|a| a.prefer.iter().chain(&a.accept))
            .map(String::as_str)
            .collect();
        names.extend_from_slice(fallback);
        set_generic(&mut collection, generic, &names, &[]);
    }
    collection
}

#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
pub fn preload_system_fonts() {
    std::sync::LazyLock::force(&SYSTEM_FONTS);
}

pub(crate) fn font_context() -> FontContext {
    #[cfg(all(feature = "system", not(target_arch = "wasm32")))]
    {
        SYSTEM_FONTS.clone()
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
        revision: REVISION.load(Ordering::Acquire)
            + crate::APPLICATION_REVISION.load(Ordering::Acquire),
        serial: 0,
    }
}

fn register(context: &mut FontContext, data: Blob<u8>) -> Result<(), String> {
    if context.collection.register_fonts(data, None).is_empty() {
        return Err("font resource has no usable family".into());
    }
    Ok(())
}

pub fn register_font_faces(faces: &[Arc<Vec<u8>>], max_bytes: Option<usize>) -> Result<(), String> {
    let mut registered = FACES.lock().expect("font registry poisoned");
    let mut isolated = isolated_fonts();
    let mut total = registered.asset_bytes;
    let mut new = Vec::new();
    for bytes in faces {
        let key = shrimply_resource_pipeline::fingerprint::digest_bytes(bytes);
        if registered
            .faces
            .iter()
            .chain(&new)
            .any(|(known, _)| known == &key)
        {
            continue;
        }
        if let Some(limit) = max_bytes {
            total = total
                .checked_add(bytes.len())
                .filter(|size| *size <= limit)
                .ok_or("registered font assets exceed the font byte budget")?;
        }
        let data = Blob::new(bytes.clone());
        register(&mut isolated, data.clone())?;
        new.push((key, data));
    }
    if !new.is_empty() {
        registered.faces.extend(new);
        registered.asset_bytes = total;
        REVISION.fetch_add(1, Ordering::Release);
        drop(registered);
        crate::notify_subscribers();
    }
    Ok(())
}

pub fn configure_default_families(sans: &str, monospace: &str) {
    DEFAULTS.get_or_init(|| {
        REVISION.fetch_add(1, Ordering::Release);
        (sans.to_owned(), monospace.to_owned())
    });
}

fn normalize_bcp47(locale: &str) -> Option<String> {
    let tag = locale.trim().replace('_', "-");
    if tag.is_empty() {
        return None;
    }
    let lower = tag.to_ascii_lowercase();
    if lower == "zh-cn" || lower == "zh-sg" {
        return Some("zh-Hans".to_owned());
    }
    if lower == "zh-tw" || lower == "zh-hk" || lower == "zh-mo" {
        return Some("zh-Hant".to_owned());
    }
    Some(tag)
}

/// Set the default BCP-47 locale used for OpenType `locl` glyph selection and CJK fallback.
pub fn configure_locale(locale: &str) {
    let normalized = normalize_bcp47(locale);
    let mut slot = LOCALE.lock().expect("font locale poisoned");
    if *slot != normalized {
        *slot = normalized;
        REVISION.fetch_add(1, Ordering::Release);
    }
}

pub(crate) fn effective_locale(text: &str) -> Option<String> {
    let configured = LOCALE.lock().expect("font locale poisoned").clone();
    if let Some(ref tag) = configured {
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("ja") || lower.starts_with("zh") || lower.starts_with("ko") {
            return configured;
        }
    }
    for ch in text.chars() {
        match ch {
            '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => return Some("ja".to_owned()),
            '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' => {
                return Some("ko".to_owned());
            }
            _ => {}
        }
    }
    configured
}

#[cfg(target_arch = "wasm32")]
pub fn configure_web_fonts(sans: &str, monospace: &str) {
    configure_default_families(sans, monospace);
}

fn usable_family_id(collection: &mut Collection, family: &str) -> Option<FamilyId> {
    let id = collection.family_id(family)?;
    collection
        .family(id)
        .filter(|info| !info.fonts().is_empty())
        .map(|_| id)
}

fn set_generic(
    collection: &mut Collection,
    generic: GenericFamily,
    names: &[&str],
    extra: &[FamilyId],
) -> bool {
    let mut ids = Vec::new();
    for name in names {
        if let Some(id) = usable_family_id(collection, name)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    for &id in extra {
        if collection.family(id).is_some_and(|i| !i.fonts().is_empty()) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return false;
    }
    collection.set_generic_families(generic, ids.into_iter());
    true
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
        for (_, data) in &faces.faces[self.faces..] {
            register(&mut self.fonts, data.clone())?;
            self.faces += 1;
        }
        drop(faces);
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.host_directories_loaded
                && let Some(directories) = crate::SYSTEM_DIRECTORIES.get()
            {
                self.fonts.collection.load_fonts_from_paths(directories);
                self.host_directories_loaded = true;
            }
            let files = crate::APPLICATION_FILES
                .read()
                .expect("application font registry poisoned");
            for file in &files[self.files..] {
                register(&mut self.fonts, file.data.clone())?;
                self.files += 1;
            }
        }
        let collection = &mut self.fonts.collection;
        #[cfg(target_arch = "wasm32")]
        if let Some(id) = collection.family_id("Noto Sans JP") {
            for tag in [*b"Hani", *b"Hira", *b"Kana", *b"Zyyy"] {
                let script = parley::fontique::Script::from_bytes(tag);
                collection.set_fallbacks(script, [id].into_iter());
                collection.set_fallbacks((script, "ja"), [id].into_iter());
            }
        }
        let defaults = DEFAULTS.get();
        if let Some((sans, _)) = defaults {
            set_generic(collection, GenericFamily::SystemUi, &[sans.as_str()], &[]);
            set_generic(collection, GenericFamily::Serif, &[sans.as_str()], &[]);
        }
        let mut sans = vec![Font::DEFAULT_SANS_SERIF_FAMILY];
        if let Some((fallback, _)) = defaults {
            sans.push(fallback.as_str());
        }
        let existing_sans: Vec<_> = collection
            .generic_families(GenericFamily::SansSerif)
            .collect();
        set_generic(collection, GenericFamily::SansSerif, &sans, &existing_sans);
        let mut mono = vec![Font::DEFAULT_MONOSPACE_FAMILY];
        if let Some((_, fallback)) = defaults {
            mono.push(fallback.as_str());
        }
        let existing_mono: Vec<_> = collection
            .generic_families(GenericFamily::Monospace)
            .collect();
        if !set_generic(collection, GenericFamily::Monospace, &mono, &existing_mono)
            && let Some(id) = [
                "Droid Sans Mono",
                "DejaVu Sans Mono",
                "Roboto Mono",
                "Cutive Mono",
            ]
            .into_iter()
            .find_map(|fallback| usable_family_id(collection, fallback))
        {
            collection.set_generic_families(GenericFamily::Monospace, [id].into_iter());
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

pub fn family_list(families: &[String]) -> FontFamily<'static> {
    let names: Vec<_> = families
        .iter()
        .filter_map(|name| FontFamilyName::parse(name).map(FontFamilyName::into_owned))
        .collect();
    FontFamily::List(names.into())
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
        || options.width.is_some_and(|w| !w.is_finite() || w < 0.)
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
                (&mut context.fonts, family_list(families))
            }
        };
        build_checked_layout(
            fonts,
            scratch,
            text,
            Some(family),
            options,
            style,
            "no font is available to shape this text",
        )
    })
}

fn build_checked_layout<B: Brush>(
    fonts: &mut FontContext,
    context: &mut LayoutContext<B>,
    text: &str,
    family: Option<FontFamily<'_>>,
    options: LayoutOptions,
    style: impl FnOnce(&mut RangedBuilder<'_, B>),
    unavailable_error: &str,
) -> Result<Layout<B>, String> {
    let mut builder = context.ranged_builder(fonts, text, 1., true);
    if let Some(family) = family {
        builder.push_default(StyleProperty::FontFamily(family));
    }
    if let Some(tag) = effective_locale(text)
        && let Ok(lang) = parley::style::Language::parse(&tag)
    {
        builder.push_default(StyleProperty::Locale(Some(lang)));
    }
    builder.push_default(StyleProperty::FontSize(options.size));
    style(&mut builder);
    if let Some(wrap) = options.overflow_wrap {
        builder.push_default(StyleProperty::OverflowWrap(wrap));
    }
    let mut layout = builder.build(text);
    layout.break_all_lines(options.width);
    if !text.trim().is_empty() && !layout.lines().any(|line| line.runs().next().is_some()) {
        return Err(unavailable_error.into());
    }
    Ok(layout)
}

#[cfg(feature = "system")]
pub fn system_outlines(
    text: &str,
    size: f32,
    max_bytes: usize,
) -> Result<Arc<crate::ShapedText>, String> {
    let options = LayoutOptions {
        size,
        width: None,
        overflow_wrap: None,
        max_bytes,
    };
    #[cfg(not(target_arch = "wasm32"))]
    let shaped = {
        thread_local! {
            static SYSTEM: RefCell<(FontContext, LayoutContext<()>)> =
                RefCell::new((font_context(), LayoutContext::default()));
        }
        if !size.is_finite() || size <= 0. || text.len() > max_bytes {
            return Err("text size or source exceeds the glyph layout budget".into());
        }
        SYSTEM.with_borrow_mut(|(fonts, context)| {
            build_checked_layout(
                fonts,
                context,
                text,
                None,
                options,
                |_| {},
                "no system font is available to shape this text",
            )
        })?
    };
    #[cfg(target_arch = "wasm32")]
    let shaped = layout(&Font::default(), text, options, |_| {})?;
    super::outlines(&shaped, max_bytes)
}
