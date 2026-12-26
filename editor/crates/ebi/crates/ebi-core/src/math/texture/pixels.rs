use half::f16;
use serde::de::{DeserializeSeed, Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, OnceLock, atomic::AtomicU64};

pub const MAX_TEXTURE_DIMENSION: u32 = 4096;

/// Immutable shared raster with display pixels and optional linear RGBA16F samples.
#[derive(Clone, Debug)]
pub struct Texture {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
    linear: Option<Arc<[u8]>>,
    has_partial_alpha: OnceLock<bool>,
    is_opaque: OnceLock<bool>,
    fingerprint: OnceLock<String>,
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
        static NEXT_REVISION: AtomicU64 = AtomicU64::new(0);
        Ok(Self {
            width,
            height,
            has_partial_alpha: OnceLock::new(),
            is_opaque: OnceLock::new(),
            fingerprint: OnceLock::new(),
            revision: crate::next_revision(&NEXT_REVISION),
            pixels,
            linear: None,
        })
    }

    pub fn from_linear(width: u32, height: u32, rgba: &[f32]) -> Result<Self, String> {
        let samples = texture_bytes(width, height)?;
        if rgba.len() != samples {
            return Err("linear texture samples do not match its dimensions".into());
        }
        Self::from_linear_pixels(width, height, rgba.as_chunks::<4>().0.iter().copied())
    }

    pub(super) fn from_linear_pixels(
        width: u32,
        height: u32,
        rgba: impl Iterator<Item = [f32; 4]>,
    ) -> Result<Self, String> {
        let samples = texture_bytes(width, height)?;
        let (mut pixels, mut linear) =
            (Vec::with_capacity(samples), Vec::with_capacity(samples * 2));
        let limit = f16::MAX.to_f32();
        for px in rgba {
            let [r, g, b, a] = px.map(|c| {
                if c.is_nan() {
                    0.
                } else {
                    c.clamp(-limit, limit)
                }
            });
            let px = [r, g, b, a.clamp(0., 1.)];
            let srgb = panko::Color::from(px).linear_to_srgb::<true>().to_array();
            pixels.extend(panko::Color::<u8>::from_srgba(srgb).to_array());
            linear.extend(px.into_iter().flat_map(|c| f16::from_f32(c).to_le_bytes()));
        }
        let mut texture = Self::new(width, height, pixels.into())?;
        texture.linear = Some(linear.into());
        Ok(texture)
    }

    /// Copy both representations verbatim for operations that only change pixel indices.
    pub(super) fn remap(
        &self,
        [width, height]: [u32; 2],
        fill: [u8; 4],
        at: impl Fn(u32, u32) -> Option<[u32; 2]>,
    ) -> Result<Self, String> {
        let bytes = texture_bytes(width, height)?;
        let mut pixels = Vec::with_capacity(bytes);
        let mut linear = self.linear.as_ref().map(|_| Vec::with_capacity(bytes * 2));
        let display = self.pixels.as_chunks::<4>().0;
        let source = self.linear.as_ref().map(|v| v.as_chunks::<8>().0);
        let fill_linear = panko::Color::<u8>::from(fill)
            .to_linear()
            .to_array()
            .map(|c| f16::from_f32(c).to_le_bytes());
        for y in 0..height {
            for x in 0..width {
                let i = at(x, y).map(|[u, v]| (v * self.width + u) as usize);
                pixels.extend_from_slice(i.map_or(&fill, |i| &display[i]));
                if let (Some(src), Some(dst)) = (source, &mut linear) {
                    dst.extend_from_slice(i.map_or(fill_linear.as_flattened(), |i| &src[i]));
                }
            }
        }
        let mut texture = Self::new(width, height, pixels.into())?;
        texture.linear = linear.map(Arc::from);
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
        *self.has_partial_alpha.get_or_init(|| {
            self.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] != 0 && p[3] != 255)
        })
    }
    pub fn is_opaque(&self) -> bool {
        *self.is_opaque.get_or_init(|| match &self.linear {
            Some(linear) => linear
                .as_chunks::<8>()
                .0
                .iter()
                .all(|p| f16::from_le_bytes([p[6], p[7]]) >= f16::ONE),
            None => self.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
        })
    }
    pub fn fingerprint(&self) -> &str {
        self.fingerprint.get_or_init(|| {
            use std::io::Write;
            let mut hasher = shrimply_resource_pipeline::fingerprint::Writer::default();
            let _ = hasher.write_all(&self.width.to_le_bytes());
            let _ = hasher.write_all(&self.height.to_le_bytes());
            let _ = hasher.write_all(&self.pixels);
            if let Some(linear) = &self.linear {
                let _ = hasher.write_all(&[1u8]);
                let _ = hasher.write_all(linear);
            } else {
                let _ = hasher.write_all(&[0u8]);
            }
            hasher.finish()
        })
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

std::thread_local! {
    static FINGERPRINT_SERIALIZE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn with_fingerprint_serialization<R>(f: impl FnOnce() -> R) -> R {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            FINGERPRINT_SERIALIZE.with(|flag| flag.set(self.0));
        }
    }
    let previous = FINGERPRINT_SERIALIZE.with(|flag| flag.replace(true));
    let _reset = Reset(previous);
    f()
}

impl Serialize for Texture {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if FINGERPRINT_SERIALIZE.with(std::cell::Cell::get) {
            return (&self.width, &self.height, self.fingerprint()).serialize(serializer);
        }
        if let Some(linear) = &self.linear {
            (&self.width, &self.height, &self.pixels, linear).serialize(serializer)
        } else {
            (&self.width, &self.height, &self.pixels).serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Texture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ExactBytes(usize);
        impl<'de> DeserializeSeed<'de> for ExactBytes {
            type Value = Arc<[u8]>;
            fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
                let bytes = crate::bounded_arc_seq(d, self.0, "texture pixels")?;
                (bytes.len() == self.0).then_some(bytes).ok_or_else(|| {
                    Error::custom("texture byte count does not match its dimensions")
                })
            }
        }
        struct TextureVisitor;
        impl<'de> Visitor<'de> for TextureVisitor {
            type Value = Texture;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("[width, height, RGBA8 pixels, optional linear RGBA16F pixels]")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Texture, A::Error> {
                let width = seq
                    .next_element()?
                    .ok_or_else(|| Error::custom("texture width is missing"))?;
                let height = seq
                    .next_element()?
                    .ok_or_else(|| Error::custom("texture height is missing"))?;
                let expected = texture_bytes(width, height).map_err(Error::custom)?;
                let pixels = seq
                    .next_element_seed(ExactBytes(expected))?
                    .ok_or_else(|| Error::custom("texture pixels are missing"))?;
                let linear = seq.next_element_seed(ExactBytes(expected * 2))?;
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(Error::custom("texture has extra fields"));
                }
                if linear.as_deref().is_some_and(|b| {
                    b.as_chunks::<2>()
                        .0
                        .iter()
                        .any(|&s| !f16::from_le_bytes(s).is_finite())
                }) {
                    return Err(Error::custom("linear texture samples must be finite"));
                }
                let mut texture = Texture::new(width, height, pixels).map_err(Error::custom)?;
                texture.linear = linear;
                Ok(texture)
            }
        }
        deserializer.deserialize_seq(TextureVisitor)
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
    Ok(width as usize * height as usize * 4)
}
