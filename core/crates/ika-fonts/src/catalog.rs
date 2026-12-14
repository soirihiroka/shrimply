//! Installed and downloaded faces, preserving the exact face in font collections.
use crate::{ShapedText, portable};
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

/// Return a decoded SFNT stream for raw SFNT or WOFF 1.0 fonts without C libraries.
pub fn sfnt(data: Vec<u8>, max_bytes: usize) -> Result<Vec<u8>, String> {
    if data.len() > max_bytes {
        return Err("font exceeds the byte limit".into());
    }
    match data.get(..4) {
        Some(b"wOFF") => decode_woff1(&data, max_bytes),
        Some(b"wOF2") => Err("Local font must be an uncompressed SFNT or WOFF1".into()),
        _ => Ok(data),
    }
}

#[cfg(feature = "catalog")]
fn decode_woff1(data: &[u8], max_bytes: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const HEADER_LEN: usize = 44;
    const ENTRY_LEN: usize = 20;
    let be_u16 = |o: usize| u16::from_be_bytes(data[o..o + 2].try_into().unwrap());
    let be_u32 = |o: usize| u32::from_be_bytes(data[o..o + 4].try_into().unwrap());
    if data.len() < HEADER_LEN {
        return Err("WOFF font header is truncated".into());
    }
    let flavor = be_u32(4);
    let num_tables = be_u16(12) as usize;
    let total_sfnt = be_u32(16) as usize;
    if num_tables == 0 || total_sfnt == 0 || total_sfnt > max_bytes {
        return Err("decoded web font exceeds the byte limit or has no SFNT stream".into());
    }
    let dir_end = HEADER_LEN
        .checked_add(num_tables * ENTRY_LEN)
        .filter(|&end| end <= data.len())
        .ok_or("WOFF table directory is truncated")?;
    let mut out = Vec::with_capacity(total_sfnt);
    let entry_selector = (num_tables as u16).ilog2() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    let range_shift = (num_tables as u16) * 16 - search_range;
    out.extend_from_slice(&flavor.to_be_bytes());
    out.extend_from_slice(&(num_tables as u16).to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());
    let records_start = out.len();
    out.resize(records_start + num_tables * 16, 0);
    let _ = dir_end;
    for i in 0..num_tables {
        let e = HEADER_LEN + i * ENTRY_LEN;
        let offset = be_u32(e + 4) as usize;
        let comp_len = be_u32(e + 8) as usize;
        let orig_len = be_u32(e + 12) as usize;
        let checksum = &data[e + 16..e + 20];
        let src = offset
            .checked_add(comp_len)
            .and_then(|end| data.get(offset..end))
            .ok_or("WOFF table payload is out of bounds")?;
        let sfnt_offset = out.len();
        if sfnt_offset.saturating_add(orig_len) > max_bytes {
            return Err("decoded web font exceeds the byte limit".into());
        }
        if comp_len == orig_len {
            out.extend_from_slice(src);
        } else if comp_len < orig_len {
            let mut dec = flate2::read::ZlibDecoder::new(src).take(orig_len as u64 + 1);
            let read = dec
                .read_to_end(&mut out)
                .map_err(|err| format!("decode WOFF table: {err}"))?;
            if read != orig_len {
                return Err("WOFF table decompressed length mismatch".into());
            }
        } else {
            return Err("invalid WOFF table lengths".into());
        }
        while out.len() % 4 != 0 {
            out.push(0);
        }
        let rec = records_start + i * 16;
        out[rec..rec + 4].copy_from_slice(&data[e..e + 4]);
        out[rec + 4..rec + 8].copy_from_slice(checksum);
        out[rec + 8..rec + 12].copy_from_slice(&(sfnt_offset as u32).to_be_bytes());
        out[rec + 12..rec + 16].copy_from_slice(&(orig_len as u32).to_be_bytes());
    }
    Ok(out)
}

#[cfg(not(feature = "catalog"))]
fn decode_woff1(_data: &[u8], _max_bytes: usize) -> Result<Vec<u8>, String> {
    Err("Local font must be an uncompressed SFNT".into())
}
