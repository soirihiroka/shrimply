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
    Asciinema,
    Inochi2D,
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Fit ("media fit") {
        #[default]
        Fill => "fill",
        Cover => "cover",
        Contain => "contain",
    }
}

/// A path through the normalized SVG tree, relative to its document root.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SvgPart {
    pub path: Box<[usize]>,
    pub exclude: bool,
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
    Asciinema(Arc<Asciinema>),
    Inochi2D(Arc<Inochi2D>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inochi2D {
    pub bytes: Arc<Vec<u8>>,
    pub physics: bool,
    pub keys: Box<[ParameterKey]>,
    pub switches: Box<[PhysicsSwitch]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParameterKey {
    pub at: crate::Fraction,
    pub name: Box<str>,
    pub value: panko::Vec2,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsSwitch {
    pub at: crate::Fraction,
    pub node: Box<str>,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Video {
    pub revision: String,
    pub duration: crate::Fraction,
    pub offset: crate::Fraction,
    pub rate: crate::Fraction,
    pub repeat: bool,
    #[serde(skip)]
    pub source: Option<ika::video::Source>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asciinema {
    pub bytes: Arc<Vec<u8>>,
    #[serde(default)]
    bytes_fingerprint: String,
    pub duration: crate::Fraction,
    pub offset: crate::Fraction,
    pub rate: crate::Fraction,
    pub repeat: bool,
    pub style: ika::asciinema::Style,
}

impl Asciinema {
    pub fn style_key(style: &ika::asciinema::Style) -> impl Serialize + '_ {
        let font = style.font.as_ref().map(|f| match f {
            ika::fonts::Font::Asset(b) => (Some(crate::digest(b)), None),
            ika::fonts::Font::Family(names) => (None, Some(names)),
        });
        (
            style.theme,
            font,
            style.font_size.to_bits(),
            style.line_height.to_bits(),
            style.padding.to_bits(),
            style.show_cursor,
            style.cursor_style,
            style.cursor_blink,
        )
    }

    pub fn recording(&self) -> Result<Arc<ika::asciinema::Recording>, String> {
        recording(&self.bytes_fingerprint, &self.bytes)
    }
}

fn recording(key: &String, bytes: &[u8]) -> Result<Arc<ika::asciinema::Recording>, String> {
    static RECORDINGS: crate::cache::SharedCache<String, ika::asciinema::Recording> =
        crate::cache::SharedCache::new(crate::reactive::MAX_REACTIVE_BYTES, 64);
    if let Some(hit) = RECORDINGS.get(key) {
        return Ok(hit);
    }
    let parsed = Arc::new(ika::asciinema::Recording::parse(bytes)?);
    let bytes = parsed.retained_bytes();
    Ok(RECORDINGS.insert(key.clone(), parsed, bytes))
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
    pub fn from_puppet(puppet: Arc<Inochi2D>) -> Result<Self, String> {
        if !puppet.bytes.starts_with(b"TRNSRTS\0") {
            return Err("Expected an Inochi2D .inp or .inx file".into());
        }
        let fingerprint = crate::digest_json(&(
            crate::digest(&puppet.bytes),
            puppet.physics,
            &puppet.keys,
            &puppet.switches,
        ))?;
        // Square layout viewport. The renderer fits the rest bounds without stretching the rig.
        Ok(Self {
            kind: Kind::Inochi2D,
            source: Source::Inochi2D(puppet),
            fingerprint,
            width: 1024,
            height: 1024,
        })
    }
    pub fn from_video(
        video: impl Into<Arc<Video>>,
        [width, height]: [u32; 2],
    ) -> Result<Self, String> {
        let video = video.into();
        if width == 0 || height == 0 || video.duration <= crate::Fraction::from(0) {
            return Err("video requires positive dimensions and duration".into());
        }
        let fingerprint = crate::digest_json(&video)?;
        Ok(Self {
            kind: Kind::Video,
            source: Source::Video(video),
            fingerprint,
            width,
            height,
        })
    }
    pub fn from_asciinema(
        bytes: Arc<Vec<u8>>,
        offset: crate::Fraction,
        rate: crate::Fraction,
        repeat: bool,
        style: ika::asciinema::Style,
    ) -> Result<Self, String> {
        let bytes_fingerprint = crate::digest(&bytes);
        let recording = recording(&bytes_fingerprint, &bytes)?;
        let [width, height] = recording
            .estimated_size(&style)
            .map(|side| side.round().max(1.) as u32);
        let duration = recording.duration_fraction();
        let fingerprint = crate::digest_json(&(
            &bytes_fingerprint,
            duration,
            offset,
            rate,
            repeat,
            Asciinema::style_key(&style),
        ))?;
        let asciinema = Arc::new(Asciinema {
            bytes_fingerprint,
            bytes,
            duration,
            offset,
            rate,
            repeat,
            style,
        });
        Ok(Self {
            kind: Kind::Asciinema,
            source: Source::Asciinema(asciinema),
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
        struct Raw {
            kind: Kind,
            source: Source,
            width: u32,
            height: u32,
        }
        let raw = Raw::deserialize(deserializer)?;
        let asset = match raw.source {
            Source::Encoded(bytes) => Self::new(raw.kind, bytes, raw.width, raw.height)
                .map_err(serde::de::Error::custom)?,
            Source::Icon(icon) => Self::icon(icon),
            Source::Texture(texture) => Self::from_texture(texture),
            Source::Kernel(kernel) => Self::from_kernel(kernel),
            Source::Shader(_) => unreachable!("renderer-only shader"),
            Source::Inochi2D(puppet) => {
                Self::from_puppet(puppet).map_err(serde::de::Error::custom)?
            }
            Source::Video(video) => Self::from_video(video, [raw.width, raw.height])
                .map_err(serde::de::Error::custom)?,
            Source::Asciinema(ac) => Self::from_asciinema(
                ac.bytes.clone(),
                ac.offset,
                ac.rate,
                ac.repeat,
                ac.style.clone(),
            )
            .map_err(serde::de::Error::custom)?,
        };
        if (raw.kind, raw.width, raw.height) != (asset.kind, asset.width, asset.height) {
            return Err(serde::de::Error::custom(
                "media dimensions or kind disagree with its source",
            ));
        }
        Ok(asset)
    }
}
