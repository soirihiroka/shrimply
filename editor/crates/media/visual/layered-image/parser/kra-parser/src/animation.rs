use super::*;
use crate::math::{Interpolation, OpacityKey};
use panko_core::{Fraction, Time};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub struct Animation {
    pub fps: Fraction,
    pub start: u32,
    pub end: u32,
    pub current: u32,
}

impl Animation {
    pub(super) fn read(
        archive: &mut Archive,
        name: &str,
        image: Element<'_, '_>,
        last: u32,
    ) -> Result<Self, String> {
        // KisKraLoader reads the legacy block first, then the separate index.
        let mut fps = 24u32;
        let mut start = 0;
        let mut end = None;
        let mut current = 0;
        let index = read_optional_entry(archive, &format!("{name}/animation/index.xml"))?;
        let index = index.as_deref().map(xml).transpose()?;
        for root in image
            .children()
            .filter(|n| n.has_tag_name("animation"))
            .chain(index.iter().map(|doc| doc.root_element()))
        {
            for node in root.children() {
                match node.tag_name().name() {
                    "framerate" => fps = number(node, "value")?,
                    "currentTime" => current = number(node, "value")?,
                    "range" if node.has_attribute("from") => {
                        start = number(node, "from")?;
                        end = node
                            .attribute("to")
                            .map(|_| number(node, "to"))
                            .transpose()?;
                    }
                    _ => {}
                }
            }
        }
        let end = end.unwrap_or(last.max(start));
        if fps == 0 || end < start {
            return Err(format!(
                "invalid Krita playback range {start}..={end} at {fps} fps"
            ));
        }
        Ok(Self {
            fps: Fraction::from(fps),
            start,
            end,
            current,
        })
    }

    pub fn duration(self) -> Time {
        panko_core::time_from_frame(u64::from(self.end - self.start) + 1, self.fps)
            .expect("validated Krita playback range")
    }

    pub fn frame_at(self, time: Time) -> u32 {
        self.start
            + time
                .as_frame(self.fps)
                .min(u64::from(self.end - self.start)) as u32
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub struct Cel {
    data: usize,
    default_pixel: Option<usize>,
    offset: IVec2,
}

impl Cel {
    pub(super) fn new(archive: &Archive, path: &str, offset: IVec2) -> Result<Self, String> {
        Ok(Self {
            data: archive
                .index_for_name(path)
                .ok_or_else(|| format!("missing {path}"))?,
            default_pixel: archive.index_for_name(&format!("{path}.defaultpixel")),
            offset,
        })
    }
}

pub struct Raster {
    pub(super) archive: Arc<Mutex<Archive>>,
    pub(super) size: UVec2,
    pub(super) spec: PixelSpec,
    pub(super) transform: Option<Arc<moxcms::Transform8BitExecutor>>,
    pub(super) frames: BTreeMap<u32, Cel>,
}

impl Raster {
    pub fn cel_at(&self, frame: u32) -> Option<Cel> {
        self.frames.range(..=frame).next_back().map(|(_, cel)| *cel)
    }

    pub fn decode(&self, cel: Cel) -> Result<Vec<u8>, String> {
        let mut archive = self.archive.lock().expect("Krita archive lock poisoned");
        let mut default_pixel = vec![0; self.spec.pixel_size()];
        if let Some(index) = cel.default_pixel {
            let mut file = archive.by_index(index).map_err(|e| e.to_string())?;
            if file.size() != default_pixel.len() as u64 {
                return Err("invalid Krita default pixel size".into());
            }
            file.read_exact(&mut default_pixel)
                .map_err(|e| e.to_string())?;
        }
        let file = archive.by_index(cel.data).map_err(|e| e.to_string())?;
        decode_tiles(BufReader::new(file), self, cel.offset, &default_pixel)
    }
}

pub struct Opacity {
    base: u8,
    keys: BTreeMap<u32, OpacityKey>,
}

impl From<u8> for Opacity {
    fn from(base: u8) -> Self {
        Self {
            base,
            keys: BTreeMap::new(),
        }
    }
}

impl Opacity {
    pub fn at(&self, frame: u32) -> u8 {
        let Some((&start, key)) = self.keys.range(..=frame).next_back() else {
            return self
                .keys
                .first_key_value()
                .map_or(self.base, |(_, key)| math::opacity(key.value));
        };
        let next = self.keys.range(frame..).next();
        let value = match next {
            Some((&end, next)) if start < frame => {
                key.interpolate(next, frame - start, end - start)
            }
            _ => key.value,
        };
        math::opacity(value)
    }
}

pub(super) struct Channels {
    pub opacity: Opacity,
    pub content: BTreeMap<u32, Cel>,
}

impl Channels {
    pub fn last_key(&self) -> Option<u32> {
        self.content
            .keys()
            .next_back()
            .max(self.opacity.keys.keys().next_back())
            .copied()
    }

    pub fn read(
        archive: &mut Archive,
        directory: &str,
        node: Element<'_, '_>,
    ) -> Result<Self, String> {
        let base = node
            .attribute("opacity")
            .map(|_| number(node, "opacity"))
            .transpose()?
            .unwrap_or(u8::MAX);
        let mut result = Self {
            opacity: base.into(),
            content: BTreeMap::new(),
        };
        let Some(file) = node.attribute("keyframes") else {
            return Ok(result);
        };
        let bytes = read_entry(archive, &format!("{directory}/{file}"))?;
        let doc = xml(&bytes)?;
        // A repeated filename is a clone of the original cel, including its offset.
        let mut cels = HashMap::new();
        for channel in doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("channel"))
        {
            let name = required(channel, "name")?;
            for key in channel.children().filter(|n| n.has_tag_name("keyframe")) {
                let time = number(key, "time")?;
                match name {
                    "content" => {
                        let file = required(key, "frame")?;
                        let cel = match cels.entry(file) {
                            std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                            std::collections::hash_map::Entry::Vacant(entry) => {
                                let path = format!("{directory}/{file}");
                                let offset = key
                                    .children()
                                    .find(|n| n.has_tag_name("offset"))
                                    .map(position)
                                    .transpose()?
                                    .unwrap_or_default();
                                *entry.insert(Cel::new(archive, &path, offset)?)
                            }
                        };
                        result.content.insert(time, cel);
                    }
                    "opacity" => {
                        result.opacity.keys.insert(time, opacity_key(key)?);
                    }
                    _ => {}
                }
            }
        }
        Ok(result)
    }
}

fn opacity_key(key: Element<'_, '_>) -> Result<OpacityKey, String> {
    let tangent = |name: &str| {
        let Some(n) = key.children().find(|n| n.has_tag_name(name)) else {
            return Ok::<_, String>(panko::Vec2::ZERO);
        };
        Ok(panko::Vec2::new(number(n, "x")?, number(n, "y")?))
    };
    let interpolation = match key.attribute("interpolation").unwrap_or("linear") {
        "constant" => Interpolation::Constant,
        "linear" => Interpolation::Linear,
        "bezier" => Interpolation::Bezier,
        other => {
            return Err(format!("unsupported Krita interpolation {other}"));
        }
    };
    let value = number::<f32>(key, "value")?;
    let left = tangent("leftTangent")?;
    let right = tangent("rightTangent")?;
    if !value.is_finite() || !left.is_finite() || !right.is_finite() {
        return Err("invalid Krita opacity keyframe".into());
    }
    Ok(OpacityKey {
        value: value.clamp(0., 100.),
        interpolation,
        left,
        right,
    })
}
