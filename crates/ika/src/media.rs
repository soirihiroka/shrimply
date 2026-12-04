//! Bounded still-media preparation shared by native renderers and editors.

use crate::{
    image::{Raster, codecs},
    svg::Svg,
};
use shrimply_resource_pipeline::{cache::Cache, fingerprint::digest};
use std::sync::{Arc, Mutex, OnceLock};

pub use crate::image::codecs::{MAX_PIXELS, MAX_SOURCE_BYTES, animation};

const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bitmap,
    Svg,
}

enum Content {
    Bitmap(Raster),
    Svg {
        svg: Arc<Svg>,
        font_epoch: Option<ika_fonts::FontEpoch>,
    },
}

pub struct Prepared {
    content: Content,
    size: [u32; 2],
}

impl Prepared {
    pub fn kind(&self) -> Kind {
        match self.content {
            Content::Bitmap(_) => Kind::Bitmap,
            Content::Svg { .. } => Kind::Svg,
        }
    }

    pub fn dimensions(&self) -> [u32; 2] {
        self.size
    }

    pub fn raster(&self) -> Option<&Raster> {
        match &self.content {
            Content::Bitmap(raster) => Some(raster),
            Content::Svg { .. } => None,
        }
    }

    pub fn svg(&self) -> Option<&Arc<Svg>> {
        match &self.content {
            Content::Bitmap(_) => None,
            Content::Svg { svg, .. } => Some(svg),
        }
    }

    pub fn thumbnail(&self, max_edge: u32) -> Result<Raster, String> {
        let size = panko_geometry::fit_pixel_dimensions(self.size, max_edge);
        match &self.content {
            Content::Bitmap(raster) => raster.resize_linear(size),
            Content::Svg { svg, .. } => svg.rasterize(size),
        }
    }
}

pub fn prepare(bytes: &[u8]) -> Result<Arc<Prepared>, String> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err("image source exceeds its byte budget".into());
    }
    static CACHE: OnceLock<Mutex<Cache<String, Prepared>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_CACHE_BYTES, MAX_ENTRIES)));
    let key = digest(bytes);
    let cached = cache.lock().expect("shared media cache poisoned").get(&key);
    if let Some(prepared) = cached
        && match &prepared.content {
            Content::Bitmap(_) => true,
            Content::Svg { font_epoch, .. } => {
                *font_epoch == ika_fonts::native::system_font_epoch()
            }
        }
    {
        return Ok(prepared);
    }

    let (content, size, retained) = if let Some(raster) = codecs::decode(bytes, MAX_PIXELS)? {
        let size = raster.size();
        let retained = raster.byte_size();
        (Content::Bitmap(raster), size, retained)
    } else {
        let font_epoch = ika_fonts::native::system_font_epoch();
        let svg = Svg::parse(bytes)
            .map_err(|error| format!("image source could not be prepared: {error}"))?;
        let size = svg.natural_size().map(|side| side.ceil() as u32);
        codecs::validate_size(size, MAX_PIXELS)?;
        let retained = bytes.len().saturating_mul(8);
        (
            Content::Svg {
                svg: Arc::new(svg),
                font_epoch,
            },
            size,
            retained,
        )
    };

    let prepared = Arc::new(Prepared { content, size });
    let retained = retained.saturating_add(std::mem::size_of::<Prepared>() + key.len());
    cache
        .lock()
        .expect("shared media cache poisoned")
        .insert(key, prepared.clone(), retained);
    Ok(prepared)
}
