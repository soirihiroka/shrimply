//! Installed and downloaded faces, preserving the exact face in font collections.
use crate::{ShapedText, portable};
#[cfg(not(target_arch = "wasm32"))]
use cairo::freetype::{Library, ffi};
use parley::fontique::{Blob, FamilyInfo, FontInfo, SourceCache};
use skrifa::{FontRef, MetadataProvider, bitmap::BitmapGlyph};

#[derive(Clone, Debug)]
pub struct FontFace {
    data: Blob<u8>,
    index: u32,
}

#[derive(Clone, Debug)]
pub struct FontAxis {
    pub tag: String,
    pub minimum: f32,
    pub default: f32,
    pub maximum: f32,
}

impl FontFace {
    pub fn new(data: Vec<u8>, index: u32, max_bytes: usize) -> Result<Self, String> {
        Self::from_blob(sfnt(data, max_bytes)?.into(), index)
    }

    pub fn installed(name: &str) -> Result<Self, String> {
        let family = installed_family(name).ok_or_else(|| format!("Font {name} is unavailable"))?;
        let default = family
            .default_font()
            .ok_or_else(|| format!("Font {name} has no default face"))?;
        Self::from_source(&mut SourceCache::default(), default)
            .ok_or_else(|| format!("Font {name} has no readable default face"))
    }

    pub fn bytes(&self) -> &[u8] {
        self.data.as_ref()
    }

    pub fn covers(&self, character: char) -> bool {
        self.font().charmap().map(character).is_some()
    }

    pub fn axes(&self) -> Vec<FontAxis> {
        self.font()
            .axes()
            .iter()
            .filter(|axis| !axis.is_hidden())
            .map(|axis| FontAxis {
                tag: axis.tag().to_string(),
                minimum: axis.min_value(),
                default: axis.default_value(),
                maximum: axis.max_value(),
            })
            .collect()
    }

    pub fn specimen_text(&self) -> Option<String> {
        let map = self.font().charmap();
        [
            "Aa", "漢", "あ", "한", "ع", "א", "क", "অ", "ਕ", "ક", "க", "క", "ಕ", "മ", "සි", "ก",
            "ກ", "က", "ក", "Ꭰ", "⠿", "😀", "☎", "∑",
        ]
        .into_iter()
        .find(|sample| sample.chars().all(|c| map.map(c).is_some()))
        .map(str::to_owned)
        .or_else(|| {
            map.mappings()
                .take_while(|(cp, _)| *cp <= 0xffff)
                .filter_map(|(cp, _)| char::from_u32(cp))
                .find(|c| !c.is_control() && !c.is_whitespace())
                .map(|c| c.to_string())
        })
    }

    pub fn specimen_outline(&self, text: &str, size: f32) -> Result<Option<ShapedText>, String> {
        portable::exact_outline(self.font(), text, size)
    }

    pub fn specimen_bitmap(&self, character: char, size: f32) -> Option<BitmapGlyph<'_>> {
        let face = self.font();
        let glyph = face.charmap().map(character)?;
        face.bitmap_strikes()
            .glyph_for_size(skrifa::instance::Size::new(size), glyph)
    }

    fn font(&self) -> FontRef<'_> {
        FontRef::from_index(self.bytes(), self.index).expect("loaded font face")
    }

    fn from_source(cache: &mut SourceCache, font: &FontInfo) -> Option<Self> {
        Self::from_blob(cache.get(font.source())?, font.index()).ok()
    }

    fn from_blob(data: Blob<u8>, index: u32) -> Result<Self, String> {
        FontRef::from_index(data.as_ref(), index).map_err(|e| format!("invalid font: {e}"))?;
        Ok(Self { data, index })
    }
}

pub fn installed_families() -> Vec<String> {
    let mut names: Vec<_> = portable::font_context()
        .collection
        .family_names()
        .map(str::to_owned)
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

pub fn installed_axes(name: &str) -> Vec<FontAxis> {
    let Some(family) = installed_family(name) else {
        return Vec::new();
    };
    let mut cache = SourceCache::default();
    let mut axes = std::collections::BTreeMap::new();
    for font in family.fonts() {
        if let Some(face) = FontFace::from_source(&mut cache, font) {
            for axis in face.axes() {
                axes.entry(axis.tag.clone()).or_insert(axis);
            }
        }
    }
    axes.into_values().collect()
}

fn installed_family(name: &str) -> Option<FamilyInfo> {
    portable::font_context().collection.family_by_name(name)
}

/// Return a browser font's decoded SFNT stream, suitable for native registries.
pub fn sfnt(data: Vec<u8>, max_bytes: usize) -> Result<Vec<u8>, String> {
    const LIMIT_ERR: &str = "decoded web font exceeds the byte limit or has no SFNT stream";
    if data.len() > max_bytes {
        return Err("font exceeds the byte limit".into());
    }
    if !matches!(data.get(..4), Some(b"wOFF" | b"wOF2")) {
        return Ok(data);
    }
    let declared = data
        .get(16..20)
        .map(|b| u32::from_be_bytes(b.try_into().expect("four size bytes")) as usize)
        .ok_or("web font is missing its SFNT size")?;
    if declared == 0 || declared > max_bytes {
        return Err(LIMIT_ERR.into());
    }
    #[cfg(target_arch = "wasm32")]
    return Err("Local font must be an uncompressed SFNT".into());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let library = Library::init().map_err(|e| e.to_string())?;
        let mut face = library
            .new_memory_face2(data.as_slice(), 0)
            .map_err(|e| format!("decode web font: {e}"))?;
        let mut size = 0;
        let load = |raw, ptr, size: &mut _| unsafe {
            ffi::FT_Load_Sfnt_Table(raw, 0, 0, ptr, size) == ffi::FT_Err_Ok
        };
        // FreeType uses table zero to expose the complete decoded stream.
        if !load(face.raw_mut(), std::ptr::null_mut(), &mut size)
            || size == 0
            || size as usize > max_bytes
        {
            return Err(LIMIT_ERR.into());
        }
        let mut decoded = vec![0; size as usize];
        if !load(face.raw_mut(), decoded.as_mut_ptr(), &mut size) || size as usize != decoded.len()
        {
            return Err("could not read the decoded web font".into());
        }
        Ok(decoded)
    }
}
