use half::f16;
use serde::de::{DeserializeSeed, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub const MAX_TEXTURE_DIMENSION: u32 = 4096;
const CHANNELS: usize = 4;

/// Immutable shared raster with display pixels and optional linear RGBA16F samples.
#[derive(Clone, Debug)]
pub struct Texture {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
    linear: Option<Arc<[u8]>>,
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
            linear: None,
        })
    }

    pub fn from_linear(width: u32, height: u32, rgba: &[f32]) -> Result<Self, String> {
        let samples = texture_bytes(width, height)?;
        if rgba.len() != samples {
            return Err("linear texture samples do not match its dimensions".into());
        }
        let mut pixels = Vec::with_capacity(samples);
        let mut linear = Vec::with_capacity(samples * 2);
        let limit = f16::MAX.to_f32();
        for &pixel in rgba.as_chunks::<4>().0 {
            let [r, g, b, a] = pixel.map(|channel| {
                if channel.is_nan() {
                    0.
                } else {
                    channel.clamp(-limit, limit)
                }
            });
            let pixel = [r, g, b, a.clamp(0., 1.)];
            let srgb = panko::Color::from(pixel)
                .linear_to_srgb::<true>()
                .to_array();
            pixels.extend(panko::Color::<u8>::from_srgba(srgb).to_array());
            for channel in pixel {
                linear.extend(f16::from_f32(channel).to_le_bytes());
            }
        }
        let mut texture = Self::new(width, height, pixels.into())?;
        texture.linear = Some(linear.into());
        Ok(texture)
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
    pub fn linear_pixels(&self) -> Option<&[u8]> {
        self.linear.as_deref()
    }
    pub fn retained_bytes(&self) -> usize {
        self.pixels.len() + self.linear.as_deref().map_or(0, <[u8]>::len)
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
                && self.pixels == other.pixels
                && self.linear == other.linear)
    }
}
impl Eq for Texture {}

impl Serialize for Texture {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(linear) = &self.linear {
            (&self.width, &self.height, &self.pixels, linear).serialize(serializer)
        } else {
            (&self.width, &self.height, &self.pixels).serialize(serializer)
        }
    }
}
impl<'de> Deserialize<'de> for Texture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EncodedTexture;
        impl<'de> Visitor<'de> for EncodedTexture {
            type Value = Texture;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("[width, height, RGBA8 pixels, optional linear RGBA16F pixels]")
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
                let linear = seq.next_element_seed(Pixels(expected * 2))?;
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::custom("texture has extra fields"));
                }
                if linear.as_deref().is_some_and(|bytes| {
                    bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .any(|&sample| !f16::from_le_bytes(sample).is_finite())
                }) {
                    return Err(serde::de::Error::custom(
                        "linear texture samples must be finite",
                    ));
                }
                let mut texture =
                    Texture::new(width, height, pixels).map_err(serde::de::Error::custom)?;
                texture.linear = linear;
                Ok(texture)
            }
        }
        deserializer.deserialize_seq(EncodedTexture)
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
