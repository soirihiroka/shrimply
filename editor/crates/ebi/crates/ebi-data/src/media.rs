//! Portable still-image decoding and SVG parsing.
use ebi_core::media::Asset;
use std::sync::Arc;

#[cfg(feature = "media")]
pub use portable::{Prepared, decode, prepare, svg};

#[cfg(not(feature = "media"))]
pub fn decode(_: Arc<Vec<u8>>, _: super::Limits) -> Result<Arc<Asset>, String> {
    Err("still-media decoding is unavailable in this build; enable Ebi's media feature".into())
}

#[cfg(feature = "media")]
mod portable {
    use super::{Arc, Asset};
    use crate::Limits;
    #[cfg(target_arch = "wasm32")]
    use ebi_core::cache::Cache;
    use ebi_core::media::{Kind, Source};
    pub use usvg as svg;

    pub enum Prepared {
        Bitmap(Arc<ebi_core::math::texture::Texture>),
        Svg(Arc<ika::svg::Svg>),
        Shader(Arc<ebi_core::math::texture::shader::Image>),
    }

    impl Prepared {
        pub fn dimensions(&self) -> [u32; 2] {
            match self {
                Self::Bitmap(image) => [image.width(), image.height()],
                Self::Shader(image) => image.size,
                Self::Svg(tree) => tree.size().map(|side| side.round().max(1.) as u32),
            }
        }
    }

    pub fn decode(bytes: Arc<Vec<u8>>, limits: Limits) -> Result<Arc<Asset>, String> {
        // Layout can defer pixel decoding for bitmap formats with a header probe.
        if let Some([width, height]) =
            ika::image::codecs::probe_dimensions(&bytes, crate::texture::codec_limits(limits))?
        {
            return Asset::new(Kind::Bitmap, bytes, width, height).map(Arc::new);
        }
        let prepared = encoded(&bytes, None, limits)?;
        let kind = match prepared.as_ref() {
            Prepared::Bitmap(_) => Kind::Bitmap,
            Prepared::Svg(_) => Kind::Svg,
            Prepared::Shader(_) => unreachable!("encoded media cannot decode as a shader"),
        };
        let [width, height] = prepared.dimensions();
        Asset::new(kind, bytes, width, height).map(Arc::new)
    }

    pub fn prepare(asset: &Asset, limits: Limits) -> Result<Arc<Prepared>, String> {
        match asset.source() {
            Source::Encoded(bytes) => encoded(bytes, Some(asset.fingerprint()), limits),
            Source::Icon(icon) => cached(asset.fingerprint().to_owned(), limits, || {
                prepare_svg(icon.tree().clone(), 0, limits)
            }),
            Source::Texture(image) => Ok(Arc::new(Prepared::Bitmap(image.clone()))),
            Source::Shader(image) => Ok(Arc::new(Prepared::Shader(image.clone()))),
            Source::Kernel(_) => Err("an unsized shader requires Image layout".into()),
            Source::Video(_) => Err("video requires a timeline render".into()),
        }
    }

    fn encoded(
        bytes: &[u8],
        fingerprint: Option<&str>,
        limits: Limits,
    ) -> Result<Arc<Prepared>, String> {
        if bytes.len() > limits.max_bytes || limits.max_values == 0 {
            return Err("media exceeds its source budget".into());
        }
        let fingerprint = fingerprint.map_or_else(|| ebi_core::digest(bytes), str::to_owned);
        cached(fingerprint, limits, || {
            if let Some(texture) = crate::texture::decode_bitmap(bytes, limits)? {
                let retained = texture.retained_bytes();
                return Ok((Prepared::Bitmap(texture), retained));
            }
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "expected a supported bitmap or UTF-8 SVG")?;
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
            prepare_svg(Arc::new(tree), bytes.len(), limits)
        })
    }

    fn cached(
        fingerprint: String,
        limits: Limits,
        prepare: impl FnOnce() -> Result<(Prepared, usize), String>,
    ) -> Result<Arc<Prepared>, String> {
        let key = (
            fingerprint,
            limits.max_bytes,
            limits.max_values,
            limits.max_depth,
        );
        let build = || {
            let (value, retained) = prepare()?;
            if retained > limits.max_bytes {
                return Err("prepared media exceeds its byte budget".to_string());
            }
            Ok((Arc::new(value), retained))
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            static CACHE: ebi_core::cache::SharedCache<MediaKey, Prepared> =
                ebi_core::cache::SharedCache::new(Limits::DEFAULT.max_bytes, 256);
            CACHE.get_or_try_insert_with(key, build)
        }
        #[cfg(target_arch = "wasm32")]
        {
            thread_local! {
                static CACHE: std::cell::RefCell<Cache<MediaKey, Prepared>> =
                    std::cell::RefCell::new(Cache::new(Limits::DEFAULT.max_bytes, 256));
            }
            if let Some(prepared) = CACHE.with_borrow_mut(|cache| cache.get(&key)) {
                return Ok(prepared);
            }
            let (prepared, retained) = build()?;
            Ok(CACHE.with_borrow_mut(|cache| {
                if let Some(previous) = cache.get(&key) {
                    return previous;
                }
                cache.insert(key, prepared.clone(), retained);
                prepared
            }))
        }
    }

    type MediaKey = (String, usize, usize, usize);

    fn prepare_svg(
        tree: Arc<svg::Tree>,
        source_bytes: usize,
        limits: Limits,
    ) -> Result<(Prepared, usize), String> {
        let retained = source_bytes.saturating_add(svg_bytes(tree.root(), 0, limits)?);
        let available_bytes = limits
            .max_bytes
            .checked_sub(retained)
            .ok_or("prepared SVG exceeds its byte budget")?;
        let max_pixels = limits.max_values.min(available_bytes / size_of::<u32>());
        let svg = ika::svg::Svg::from_tree(tree, max_pixels)?;
        let decoded = svg.decoded_image_bytes();
        Ok((
            Prepared::Svg(Arc::new(svg)),
            retained.saturating_add(decoded),
        ))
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
