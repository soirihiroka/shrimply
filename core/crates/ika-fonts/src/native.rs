//! One application registry and one synchronized Pango map per render thread.
#[cfg(feature = "fontconfig")]
pub mod fontconfig;
pub(crate) mod raster;
pub mod shaping;

use crate::{
    APPLICATION_FILES as FILES, APPLICATION_REVISION as REVISION, Font, FontEpoch,
    notify_subscribers, validate_family,
};
use pango::prelude::*;
pub use raster::{RasterizedText, rasterize_region};
use std::{cell::RefCell, io::Write, path::Path, sync::atomic::Ordering};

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

fn file_map() -> Result<pango::FontMap, String> {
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
            let files = FILES.read().expect("application font registry lock died");
            for path in &files[state.registered..] {
                state
                    .map
                    .add_font_file(path)
                    .map_err(|e| format!("could not register font {}: {e}", path.display()))?;
                state.registered += 1;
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

/// Validate the whole family before publishing any of its files.
pub fn register_application_fonts<P: AsRef<Path>>(
    paths: impl IntoIterator<Item = P>,
) -> Result<(), String> {
    let mut paths = paths
        .into_iter()
        .map(|p| {
            p.as_ref()
                .canonicalize()
                .map_err(|e| format!("could not open font {}: {e}", p.as_ref().display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    {
        let mut files = FILES.write().expect("application font registry lock died");
        paths.sort();
        paths.dedup();
        paths.retain(|p| !files.contains(p));
        if paths.is_empty() {
            return Ok(());
        }
        let map = file_map()?;
        for path in &paths {
            map.add_font_file(path)
                .map_err(|e| format!("could not register font {}: {e}", path.display()))?;
        }
        files.extend(paths);
        REVISION.fetch_add(1, Ordering::Release);
    }
    system_map()?;
    notify_subscribers();
    Ok(())
}

pub(super) fn valid_pango_dim(value: f64, allow_zero: bool) -> bool {
    value.is_finite()
        && (if allow_zero { value >= 0. } else { value > 0. })
        && value * f64::from(pango::SCALE) <= f64::from(i32::MAX)
}

pub(super) fn face_family_name(face: &ttf_parser::Face<'_>, ids: &[u16]) -> Option<String> {
    ids.iter().find_map(|&id| {
        face.names()
            .into_iter()
            .filter(|name| name.name_id == id)
            .find_map(|name| name.to_string())
    })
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

/// A private asset map keeps bundled files isolated from installed faces with
/// the same name. Its temporary file lives as long as the layout can use it.
pub struct PreparedFont {
    pub layout: pango::Layout,
    _asset: Option<tempfile::NamedTempFile>,
}

pub fn prepare(font: &Font, size: f64) -> Result<PreparedFont, String> {
    font.validate()?;
    if !valid_pango_dim(size, false) {
        return Err("font size exceeds Pango layout range".into());
    }
    let mut description = pango::FontDescription::new();
    description.set_absolute_size(size * f64::from(pango::SCALE));
    match font {
        Font::Family(families) => {
            let mut names = Vec::with_capacity(families.len() + 1);
            for family in families.iter().map(String::as_str) {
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
            Ok(PreparedFont {
                layout: layout_for(&system_map()?, &description, true),
                _asset: None,
            })
        }
        Font::Asset(bytes) => {
            let face = ttf_parser::Face::parse(bytes, 0)
                .map_err(|e| format!("invalid font resource: {e}"))?;
            let mut builder = tempfile::Builder::new();
            builder.suffix(".ttf");
            let mut file = match crate::font_cache_directory() {
                Some(dir) => builder.tempfile_in(dir),
                None => builder.tempfile(),
            }
            .map_err(|e| e.to_string())?;
            file.write_all(bytes)
                .and_then(|()| file.flush())
                .map_err(|e| e.to_string())?;
            let map = file_map()?;
            map.add_font_file(file.path())
                .map_err(|e| format!("Pango could not load font asset: {e}"))?;
            let family = face_family_name(
                &face,
                &[
                    ttf_parser::name_id::TYPOGRAPHIC_FAMILY,
                    ttf_parser::name_id::FAMILY,
                ],
            )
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
            Ok(PreparedFont {
                layout: layout_for(&map, &description, false),
                _asset: Some(file),
            })
        }
    }
}

pub fn glyph_is_color(glyph: &pango::GlyphInfo) -> bool {
    const COLOR_BIT: u32 = 1 << 1;
    // PangoGlyphVisAttr's C bitfield storage exposed by pango-rs.
    unsafe { (*glyph.as_ptr()).attr.is_cluster_start & COLOR_BIT != 0 }
}
