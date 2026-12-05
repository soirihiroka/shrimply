use serde::de::{DeserializeSeed, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub const MAX_TEXTURE_DIMENSION: u32 = 4096;
const CHANNELS: usize = 4;

/// Immutable shared raster. Pixels are straight RGBA8, including continuous alpha.
#[derive(Clone, Debug)]
pub struct Texture {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
    has_partial_alpha: bool,
    revision: u64,
}

impl Texture {
    pub fn new(width: u32, height: u32, pixels: Arc<[u8]>) -> Result<Self, String> {
        let bytes = texture_bytes(width, height)?;
        if pixels.len() != bytes {
            return Err(format!(
                "texture has {} bytes; {width}×{height} RGBA requires {bytes}",
                pixels.len()
            ));
        }
        static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            width,
            height,
            has_partial_alpha: pixels
                .as_chunks::<CHANNELS>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0 && pixel[3] != 255),
            revision: NEXT_REVISION
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                    value.checked_add(1)
                })
                .expect("texture revision counter overflowed"),
            pixels,
        })
    }
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &Arc<[u8]> {
        &self.pixels
    }
    pub fn has_partial_alpha(&self) -> bool {
        self.has_partial_alpha
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl PartialEq for Texture {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
            || (self.width == other.width
                && self.height == other.height
                && self.pixels == other.pixels)
    }
}
impl Eq for Texture {}

impl Serialize for Texture {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (&self.width, &self.height, &self.pixels).serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for Texture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EncodedTexture;
        impl<'de> Visitor<'de> for EncodedTexture {
            type Value = Texture;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("[width, height, RGBA8 pixels]")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Texture, A::Error> {
                let width = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::custom("texture width is missing"))?;
                let height = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::custom("texture height is missing"))?;
                let expected = texture_bytes(width, height).map_err(serde::de::Error::custom)?;
                let pixels = seq
                    .next_element_seed(Pixels(expected))?
                    .ok_or_else(|| serde::de::Error::custom("texture pixels are missing"))?;
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::custom("texture has extra fields"));
                }
                Texture::new(width, height, pixels).map_err(serde::de::Error::custom)
            }
        }
        deserializer.deserialize_tuple(3, EncodedTexture)
    }
}

struct Pixels(usize);
impl<'de> DeserializeSeed<'de> for Pixels {
    type Value = Arc<[u8]>;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Pixels {
    type Value = Arc<[u8]>;
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "exactly {} texture bytes", self.0)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        if seq.size_hint().is_some_and(|length| length != self.0) {
            return Err(serde::de::Error::custom(
                "texture byte count does not match its dimensions",
            ));
        }
        let mut pixels = Vec::new();
        while let Some(pixel) = seq.next_element()? {
            if pixels.len() == self.0 {
                return Err(serde::de::Error::custom(
                    "texture has more pixels than its dimensions permit",
                ));
            }
            pixels.push(pixel);
        }
        if pixels.len() != self.0 {
            return Err(serde::de::Error::custom(
                "texture has fewer pixels than its dimensions require",
            ));
        }
        Ok(pixels.into())
    }
}

/// Validate dimensions before allocating decoded or generated RGBA8 pixels.
pub fn texture_bytes(width: u32, height: u32) -> Result<usize, String> {
    if width == 0 || height == 0 || width > MAX_TEXTURE_DIMENSION || height > MAX_TEXTURE_DIMENSION
    {
        return Err(format!(
            "texture dimensions {width}×{height} must each be 1..={MAX_TEXTURE_DIMENSION}"
        ));
    }
    Ok(width as usize * height as usize * CHANNELS)
}
