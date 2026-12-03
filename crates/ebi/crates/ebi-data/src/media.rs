//! Portable still-image decoding and SVG parsing.
use ebi_core::media::Asset;
use std::sync::Arc;

#[cfg(feature = "media")]
pub use portable::{Prepared, prepare, svg};

pub fn decode(bytes: Arc<Vec<u8>>, limits: super::Limits) -> Result<Arc<Asset>, String> {
    #[cfg(feature = "media")]
    {
        portable::decode(bytes, limits)
    }
    #[cfg(not(feature = "media"))]
    {
        let _ = (bytes, limits);
        Err("still-media decoding is unavailable in this build; enable Ebi's media feature".into())
    }
}

#[cfg(feature = "media")]
mod portable {
    use super::Asset;
    use crate::Limits;
    use ebi_core::{
        cache::Cache,
        media::{Kind, Source},
    };
    use std::sync::{Arc, Mutex, OnceLock};
    pub use usvg as svg;

    pub enum Prepared {
        Bitmap(Arc<ebi_core::math::texture::Texture>),
        Svg(Box<svg::Tree>),
        Shader(Arc<ebi_core::math::texture::shader::Image>),
    }

    impl Prepared {
        pub fn dimensions(&self) -> [u32; 2] {
            match self {
                Self::Bitmap(image) => [image.width(), image.height()],
                Self::Shader(image) => image.size,
                Self::Svg(tree) => [
                    tree.size().width().round().max(1.) as u32,
                    tree.size().height().round().max(1.) as u32,
                ],
            }
        }
    }

    pub(super) fn decode(bytes: Arc<Vec<u8>>, limits: Limits) -> Result<Arc<Asset>, String> {
        if bytes.len() > limits.max_bytes || limits.max_values == 0 {
            return Err("media exceeds its source budget".into());
        }
        let (kind, [width, height]) = match image::guess_format(&bytes) {
            Ok(format @ (image::ImageFormat::Png | image::ImageFormat::Jpeg)) => {
                // Layout needs intrinsic size. Decode the pixels once, when a renderer uses them.
                let (width, height) =
                    image::ImageReader::with_format(std::io::Cursor::new(bytes.as_slice()), format)
                        .into_dimensions()
                        .map_err(|error| format!("image dimensions: {error}"))?;
                let rgba = ebi_core::math::texture::texture_bytes(width, height)?;
                if rgba > limits.max_bytes || rgba / 4 > limits.max_values {
                    return Err("decoded bitmap exceeds its byte or pixel budget".into());
                }
                (Kind::Bitmap, [width, height])
            }
            Ok(format) => {
                return Err(format!(
                    "Ebi media supports static PNG, JPEG or SVG, not {format:?}"
                ));
            }
            Err(_) => {
                let fingerprint = ebi_core::digest(&bytes);
                (
                    Kind::Svg,
                    encoded(&bytes, &fingerprint, limits)?.dimensions(),
                )
            }
        };
        Asset::new(kind, bytes, width, height).map(Arc::new)
    }

    pub fn prepare(asset: &Asset, limits: Limits) -> Result<Arc<Prepared>, String> {
        match asset.source() {
            Source::Encoded(bytes) => encoded(bytes, asset.fingerprint(), limits),
            Source::Texture(image) => Ok(Arc::new(Prepared::Bitmap(image.clone()))),
            Source::Shader(image) => Ok(Arc::new(Prepared::Shader(image.clone()))),
            Source::Kernel(_) => Err("an unsized shader requires Image layout".into()),
        }
    }

    fn encoded(bytes: &[u8], fingerprint: &str, limits: Limits) -> Result<Arc<Prepared>, String> {
        if bytes.len() > limits.max_bytes || limits.max_values == 0 {
            return Err("media exceeds its source budget".into());
        }
        type Key = (String, usize, usize, usize);
        static CACHE: OnceLock<Mutex<Cache<Key, Prepared>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(Limits::default().max_bytes, 256)));
        let key = (
            fingerprint.to_owned(),
            limits.max_bytes,
            limits.max_values,
            limits.max_depth,
        );
        if let Some(prepared) = cache.lock().expect("media cache poisoned").get(&key) {
            return Ok(prepared);
        }
        let (value, retained) = if image::guess_format(bytes).is_ok() {
            let texture = crate::texture::decode(bytes, limits)?;
            let retained = texture.pixels().len();
            (Prepared::Bitmap(texture), retained)
        } else {
            let text = std::str::from_utf8(bytes).map_err(|_| "expected PNG, JPEG or UTF-8 SVG")?;
            let mut options = svg::Options::default();
            options.image_href_resolver.resolve_string = Box::new(|_, _| None);
            let xml =
                svg::roxmltree::Document::parse(text).map_err(|error| format!("SVG: {error}"))?;
            if xml
                .descendants()
                .any(|node| node.has_tag_name(("http://www.w3.org/2000/svg", "text")))
            {
                return Err("SVG text must be converted to paths before loading".into());
            }
            let tree =
                svg::Tree::from_xmltree(&xml, &options).map_err(|error| format!("SVG: {error}"))?;
            let retained = bytes
                .len()
                .saturating_add(svg_bytes(tree.root(), 0, limits)?);
            (Prepared::Svg(Box::new(tree)), retained)
        };
        let prepared = Arc::new(value);
        if retained > limits.max_bytes {
            return Err("prepared media exceeds its byte budget".into());
        }
        let mut cache = cache.lock().expect("media cache poisoned");
        if let Some(previous) = cache.get(&key) {
            return Ok(previous);
        }
        cache.insert(key, prepared.clone(), retained);
        Ok(prepared)
    }

    fn svg_bytes(group: &svg::Group, depth: usize, limits: Limits) -> Result<usize, String> {
        if depth > limits.max_depth {
            return Err("SVG exceeds its depth limit".into());
        }
        let mut retained = std::mem::size_of::<svg::Group>();
        for node in group.children() {
            let size = match node {
                svg::Node::Group(group) => svg_bytes(group, depth + 1, limits)?,
                svg::Node::Path(path) => std::mem::size_of::<svg::Path>() + path.data().len() * 32,
                svg::Node::Image(image) => match image.kind() {
                    svg::ImageKind::SVG(tree) => svg_bytes(tree.root(), depth + 1, limits)?,
                    svg::ImageKind::PNG(bytes)
                    | svg::ImageKind::JPEG(bytes)
                    | svg::ImageKind::GIF(bytes)
                    | svg::ImageKind::WEBP(bytes) => bytes.len(),
                },
                svg::Node::Text(_) => {
                    return Err("SVG text must be converted to paths before loading".into());
                }
            };
            retained = retained
                .checked_add(size)
                .ok_or("SVG byte count overflow")?;
            if retained > limits.max_bytes {
                return Err("prepared SVG exceeds its byte budget".into());
            }
        }
        Ok(retained)
    }
}
