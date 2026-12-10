//! One application registry and one synchronized Pango map per render thread.
#[cfg(feature = "fontconfig")]
pub mod fontconfig;
pub(crate) mod raster;
pub mod shaping;
use crate::{Font, descriptor::validate_family};
use pango::prelude::*;
pub use raster::{RasterizedText, rasterize, rasterize_region};
use std::{cell::RefCell, path::Path, sync::atomic::Ordering};

use crate::changes::{
    APPLICATION_FILES as FILES, APPLICATION_REVISION as REVISION, notify_subscribers,
};
pub use crate::{FontChange, FontEpoch, subscribe};
pub use pangocairo::FontMap as PlatformFontMap;

struct ThreadMap {
    map: pango::FontMap,
    revision: u64,
    registered: usize,
}

thread_local! {
    #[cfg_attr(
        target_os = "android",
        expect(
            clippy::missing_const_for_thread_local,
            reason = "Android's TLS macro helper is flagged even with the const initializer below"
        )
    )]
    static MAP: RefCell<Option<ThreadMap>> = const { RefCell::new(None) };
}

/// File-capable backends also resolve installed native families. Prefer these so
/// downloaded application fonts work on macOS without CoreText add-file errors.
pub fn file_map() -> Result<pango::FontMap, String> {
    [cairo::FontType::FontTypeWin32, cairo::FontType::FontTypeFt]
        .into_iter()
        .find_map(pangocairo::FontMap::for_font_type)
        .ok_or_else(|| "Pango has no backend supporting application font files; install Pango with Fontconfig/FreeType or Win32 support".into())
}

fn with_map<T>(f: impl FnOnce(&ThreadMap) -> T) -> Result<T, String> {
    MAP.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let map = file_map().or_else(|_| {
                pangocairo::FontMap::for_font_type(cairo::FontType::FontTypeQuartz)
                    .ok_or("Pango has no native font backend")
            })?;
            *slot = Some(ThreadMap {
                map,
                revision: u64::MAX,
                registered: 0,
            });
        }
        let state = slot.as_mut().expect("initialized native font map");
        let revision = REVISION.load(Ordering::Acquire);
        if state.revision != revision {
            {
                let files = FILES.read().expect("application font registry lock died");
                for path in &files[state.registered..] {
                    state.map.add_font_file(path).map_err(|error| {
                        format!("could not register font {}: {error}", path.display())
                    })?;
                    state.registered += 1;
                }
            }
            state.revision = revision;
        }
        Ok(f(state))
    })
}

pub fn system_map() -> Result<pango::FontMap, String> {
    with_map(|state| state.map.clone())
}

pub fn system_font_epoch() -> Option<FontEpoch> {
    with_map(|state| FontEpoch {
        revision: state.revision,
        serial: state.map.serial(),
    })
    .ok()
}

pub fn register_application_font(path: impl AsRef<Path>) -> Result<(), String> {
    register_application_fonts([path])
}

/// Validate the whole family before publishing any of its files. Failed font
/// activation can then release its temporary directory and be retried safely.
pub fn register_application_fonts<P: AsRef<Path>>(
    paths: impl IntoIterator<Item = P>,
) -> Result<(), String> {
    let mut paths = paths
        .into_iter()
        .map(|path| {
            path.as_ref().canonicalize().map_err(|error| {
                format!("could not open font {}: {error}", path.as_ref().display())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    {
        let mut files = FILES.write().expect("application font registry lock died");
        paths.sort();
        paths.dedup();
        paths.retain(|path| !files.contains(path));
        if paths.is_empty() {
            return Ok(());
        }
        let map = file_map()?;
        for path in &paths {
            map.add_font_file(path)
                .map_err(|error| format!("could not register font {}: {error}", path.display()))?;
        }
        files.extend(paths);
        REVISION.fetch_add(1, Ordering::Release);
    }
    system_map()?;
    notify_subscribers();
    Ok(())
}

/// Ordered CSS-style family fallback shared by editor text, 3D text, and Ebi.
pub fn set_families<'a>(
    description: &mut pango::FontDescription,
    families: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut names = Vec::new();
    for family in families {
        validate_family(family)?;
        if family.eq_ignore_ascii_case(Font::DEFAULT_FAMILY) {
            names.push(Font::DEFAULT_SANS_SERIF_FAMILY);
        }
        names.push(family);
    }
    if names.is_empty() {
        names.extend([Font::DEFAULT_SANS_SERIF_FAMILY, Font::DEFAULT_FAMILY]);
    }
    description.set_family(&names.join(","));
    Ok(())
}

pub fn layout(description: &pango::FontDescription) -> Result<pango::Layout, String> {
    Ok(layout_for(&system_map()?, description, true))
}

pub fn ui_layout(
    map: &pango::FontMap,
    text: &str,
    size: f32,
    width: Option<f32>,
) -> Result<pango::Layout, String> {
    let mut description = pango::FontDescription::new();
    description.set_family("system-ui,sans-serif");
    description.set_absolute_size(f64::from(size) * f64::from(pango::SCALE));
    ui_paragraph(map, text, &description, width)
}

pub fn typographic_layout(
    map: &pango::FontMap,
    text: &str,
    style: &crate::typography::TextStyle,
    width: Option<f32>,
) -> Result<pango::Layout, String> {
    use crate::typography::{FontStyle, FontWeight};
    let mut description = pango::FontDescription::new();
    description.set_family(style.families.native_names());
    description.set_absolute_size(f64::from(style.size) * f64::from(pango::SCALE));
    description.set_weight(match style.weight {
        FontWeight::Thin => pango::Weight::Thin,
        FontWeight::ExtraLight => pango::Weight::Ultralight,
        FontWeight::Light => pango::Weight::Light,
        FontWeight::Normal => pango::Weight::Normal,
        FontWeight::Medium => pango::Weight::Medium,
        FontWeight::Semibold => pango::Weight::Semibold,
        FontWeight::Bold => pango::Weight::Bold,
        FontWeight::ExtraBold => pango::Weight::Ultrabold,
        FontWeight::Black => pango::Weight::Heavy,
    });
    description.set_style(match style.style {
        FontStyle::Normal => pango::Style::Normal,
        FontStyle::Italic => pango::Style::Italic,
        FontStyle::Oblique => pango::Style::Oblique,
    });
    let layout = ui_paragraph(map, text, &description, width)?;
    if style.tracking != 0.0 {
        let attributes = layout.attributes().unwrap_or_default();
        attributes.insert(pango::AttrInt::new_letter_spacing(
            (style.tracking * pango::SCALE as f32).round() as i32,
        ));
        layout.set_attributes(Some(&attributes));
    }
    Ok(layout)
}

fn ui_paragraph(
    map: &pango::FontMap,
    text: &str,
    description: &pango::FontDescription,
    width: Option<f32>,
) -> Result<pango::Layout, String> {
    let layout = layout_for(map, description, true);
    let context = layout.context();
    context.set_language(None);
    let mut options = cairo::FontOptions::new().map_err(|error| error.to_string())?;
    options.set_antialias(cairo::Antialias::Gray);
    options.set_hint_style(cairo::HintStyle::Slight);
    options.set_hint_metrics(cairo::HintMetrics::Off);
    pangocairo::functions::context_set_font_options(&context, Some(&options));
    layout.set_text(text);
    if let Some(width) = width {
        layout.set_width((width.max(1.0) * pango::SCALE as f32) as i32);
        layout.set_height(-1);
        layout.set_ellipsize(pango::EllipsizeMode::End);
    }
    Ok(layout)
}

fn layout_for(
    map: &pango::FontMap,
    description: &pango::FontDescription,
    fallback: bool,
) -> pango::Layout {
    let context = map.create_context();
    context.set_round_glyph_positions(false);
    context.set_language(Some(&pango::Language::from_string("und")));
    let layout = pango::Layout::new(&context);
    layout.set_font_description(Some(description));
    let attrs = pango::AttrList::new();
    attrs.insert(pango::AttrInt::new_fallback(fallback));
    layout.set_attributes(Some(&attrs));
    layout
}

pub fn validate_asset(bytes: &[u8]) -> Result<(), String> {
    typeface(bytes).map(|_| ())
}

fn typeface(bytes: &[u8]) -> Result<ttf_parser::Face<'_>, String> {
    ttf_parser::Face::parse(bytes, 0).map_err(|error| format!("invalid font resource: {error}"))
}

/// A private asset map keeps bundled files isolated from installed faces with
/// the same name. Its temporary file lives as long as the layout can use it.
pub struct PreparedFont {
    pub layout: pango::Layout,
    _asset: Option<tempfile::NamedTempFile>,
}

pub fn prepare(font: &Font, size: f64) -> Result<PreparedFont, String> {
    use std::io::Write;
    font.validate()?;
    if !size.is_finite() || size <= 0. || size * f64::from(pango::SCALE) > f64::from(i32::MAX) {
        return Err("font size exceeds Pango layout range".into());
    }
    let mut description = pango::FontDescription::new();
    description.set_absolute_size(size * f64::from(pango::SCALE));
    let mut asset = None;
    let layout = match font {
        Font::Family(families) => {
            set_families(&mut description, families.iter().map(String::as_str))?;
            layout(&description)?
        }
        Font::Asset(bytes) => {
            let face = typeface(bytes)?;
            let mut builder = tempfile::Builder::new();
            builder.suffix(".ttf");
            let mut file = match crate::font_cache_directory() {
                Some(directory) => builder.tempfile_in(directory),
                None => builder.tempfile(),
            }
            .map_err(|error| error.to_string())?;
            file.write_all(bytes).map_err(|error| error.to_string())?;
            file.flush().map_err(|error| error.to_string())?;
            let map = file_map()?;
            map.add_font_file(file.path())
                .map_err(|error| format!("Pango could not load font asset: {error}"))?;
            let family = [
                ttf_parser::name_id::TYPOGRAPHIC_FAMILY,
                ttf_parser::name_id::FAMILY,
            ]
            .into_iter()
            .find_map(|id| {
                face.names()
                    .into_iter()
                    .filter(|name| name.name_id == id)
                    .find_map(|name| name.to_string())
            })
            .ok_or("font asset has no Unicode family name")?;
            description.set_family(&family);
            description.set_stretch(pango::Stretch::__Unknown(
                i32::from(face.width().to_number()) - 1,
            ));
            description.set_weight(pango::Weight::__Unknown(i32::from(
                face.weight().to_number(),
            )));
            description.set_style(match face.style() {
                ttf_parser::Style::Normal => pango::Style::Normal,
                ttf_parser::Style::Italic => pango::Style::Italic,
                ttf_parser::Style::Oblique => pango::Style::Oblique,
            });
            let layout = layout_for(&map, &description, false);
            asset = Some(file);
            layout
        }
    };
    Ok(PreparedFont {
        layout,
        _asset: asset,
    })
}

pub fn glyph_is_color(glyph: &pango::GlyphInfo) -> bool {
    const COLOR_BIT: u32 = 1 << 1;
    // PangoGlyphVisAttr's C bitfield storage exposed by pango-rs.
    unsafe { (*glyph.as_ptr()).attr.is_cluster_start & COLOR_BIT != 0 }
}
