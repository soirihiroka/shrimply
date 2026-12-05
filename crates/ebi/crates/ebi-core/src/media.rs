//! Immutable encoded media or shared raster pixels; native objects live in the renderer cache.
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod icon;
pub use icon::{Icon, IconSet};

pub fn svg_group_has_effects(group: &usvg::Group) -> bool {
    group.clip_path().is_some()
        || group.mask().is_some()
        || !group.filters().is_empty()
        || group.blend_mode() != usvg::BlendMode::Normal
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Bitmap,
    Svg,
    Video,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Fill,
    Cover,
    Contain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Encoded(Arc<Vec<u8>>),
    Icon(#[serde(with = "icon")] Arc<Icon>),
    Texture(Arc<crate::math::texture::Texture>),
    /// Render-only sampling state. Prepared and serialized scenes use ordinary media.
    #[serde(skip)]
    Shader(Arc<crate::math::texture::shader::Image>),
    Kernel(Arc<crate::math::texture::shader::Kernel>),
    Video(Arc<Video>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Video {
    pub revision: String,
    pub duration: crate::Fraction,
    pub offset: crate::Fraction,
    pub rate: crate::Fraction,
    pub repeat: bool,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    pub source: Option<ika::video::Source>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Asset {
    pub kind: Kind,
    source: Source,
    #[serde(skip)]
    fingerprint: String,
    pub width: u32,
    pub height: u32,
}
impl Asset {
    pub fn from_video(
        video: impl Into<Arc<Video>>,
        [width, height]: [u32; 2],
    ) -> Result<Self, String> {
        let video = video.into();
        if width == 0 || height == 0 || video.duration <= crate::Fraction::from(0) {
            return Err("video requires positive dimensions and duration".into());
        }
        let fingerprint = crate::digest(&serde_json::to_vec(&video).map_err(|e| e.to_string())?);
        Ok(Self {
            kind: Kind::Video,
            source: Source::Video(video),
            fingerprint,
            width,
            height,
        })
    }
    pub fn new(kind: Kind, bytes: Arc<Vec<u8>>, width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("media intrinsic dimensions must be positive".into());
        }
        let fingerprint = crate::digest(&bytes);
        Ok(Self {
            kind,
            source: Source::Encoded(bytes),
            fingerprint,
            width,
            height,
        })
    }
    pub fn from_texture(texture: Arc<crate::math::texture::Texture>) -> Self {
        Self {
            kind: Kind::Bitmap,
            width: texture.width(),
            height: texture.height(),
            fingerprint: format!("texture:{}", texture.revision()),
            source: Source::Texture(texture),
        }
    }
    pub fn from_icon(set: IconSet, variant: Option<&str>, name: &str) -> Result<Self, String> {
        Ok(Self::icon(icon::load(set, variant, name)?))
    }

    fn icon(icon: Arc<Icon>) -> Self {
        let [width, height] = icon.dimensions();
        Self {
            kind: Kind::Svg,
            fingerprint: icon.fingerprint(),
            source: Source::Icon(icon),
            width,
            height,
        }
    }

    pub fn source(&self) -> &Source {
        &self.source
    }
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    pub fn from_kernel(kernel: Arc<crate::math::texture::shader::Kernel>) -> Self {
        Self {
            kind: Kind::Bitmap,
            fingerprint: kernel.fingerprint([0, 0]),
            source: Source::Kernel(kernel),
            width: 0,
            height: 0,
        }
    }
    pub(crate) fn from_shader(shader: Arc<crate::math::texture::shader::Image>) -> Self {
        let [width, height] = shader.size;
        Self {
            kind: Kind::Bitmap,
            fingerprint: shader.kernel.fingerprint(shader.size),
            source: Source::Shader(shader),
            width,
            height,
        }
    }
}
impl<'de> Deserialize<'de> for Asset {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Source {
            kind: Kind,
            source: super::media::Source,
            width: u32,
            height: u32,
        }
        let source = Source::deserialize(deserializer)?;
        match source.source {
            super::media::Source::Encoded(bytes) => {
                Self::new(source.kind, bytes, source.width, source.height)
                    .map_err(serde::de::Error::custom)
            }
            super::media::Source::Icon(icon) => {
                if source.kind != Kind::Svg || [source.width, source.height] != icon.dimensions() {
                    return Err(serde::de::Error::custom(
                        "icon dimensions or kind disagree with its bundled source",
                    ));
                }
                Ok(Self::icon(icon))
            }
            super::media::Source::Texture(texture) => {
                if source.kind != Kind::Bitmap
                    || [source.width, source.height] != [texture.width(), texture.height()]
                {
                    return Err(serde::de::Error::custom(
                        "texture media dimensions or kind disagree with its pixel source",
                    ));
                }
                Ok(Self::from_texture(texture))
            }
            super::media::Source::Kernel(kernel) => {
                if source.kind != Kind::Bitmap || source.width != 0 || source.height != 0 {
                    return Err(serde::de::Error::custom(
                        "an unsized shader has no intrinsic dimensions",
                    ));
                }
                Ok(Self::from_kernel(kernel))
            }
            super::media::Source::Shader(_) => unreachable!("renderer-only shader"),
            super::media::Source::Video(video) => {
                if source.kind != Kind::Video {
                    return Err(serde::de::Error::custom("invalid video asset kind"));
                }
                Self::from_video(video, [source.width, source.height])
                    .map_err(serde::de::Error::custom)
            }
        }
    }
}
