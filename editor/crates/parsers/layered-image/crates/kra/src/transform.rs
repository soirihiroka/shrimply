use super::*;
use animation::{Curve, read_channels, read_curve, sample};
use panko::{Mat3, Vec2};

const CHANNELS: [&str; 9] = [
    "transform_pos_x",
    "transform_pos_y",
    "transform_scale_x",
    "transform_scale_y",
    "transform_shear_x",
    "transform_shear_y",
    "transform_rotation_x",
    "transform_rotation_y",
    "transform_rotation_z",
];

#[derive(Default)]
pub struct Transforms(Box<[Mask]>);

struct Mask {
    original: Vec2,
    pivot: Vec2,
    camera_z: f32,
    perspective: Option<Mat3>,
    base: [f32; CHANNELS.len()],
    curves: Box<[(usize, Curve)]>,
}

impl Transforms {
    pub(super) fn read(
        archive: &mut Archive,
        directory: &str,
        node: Element<'_, '_>,
    ) -> Result<Self, String> {
        // Groups store masks among their layers. Paint layers have a masks list.
        node.children()
            .filter(|n| n.has_tag_name("masks") || n.has_tag_name("layers"))
            .flat_map(|list| list.children())
            .filter(|n| n.attribute("nodetype") == Some("transformmask") && is_visible(*n))
            .map(|mask| Mask::read(archive, directory, mask))
            .collect::<Result<_, _>>()
            .map(Self)
    }

    pub(super) fn last_key(&self) -> Option<u32> {
        self.0
            .iter()
            .flat_map(|mask| &mask.curves)
            .filter_map(|(_, keys)| keys.keys().next_back().copied())
            .max()
    }

    pub fn at(&self, frame: u32, parent: Mat3) -> Mat3 {
        // Krita serializes the last applied mask first.
        self.0
            .iter()
            .fold(parent, |matrix, mask| matrix * mask.at(frame))
    }
}

impl Mask {
    fn read(archive: &mut Archive, directory: &str, node: Element<'_, '_>) -> Result<Self, String> {
        let file = required(node, "filename")?;
        let bytes = read_entry(archive, &format!("{directory}/{file}.transformconfig"))?;
        let doc = xml(&bytes)?;
        let data = doc
            .root_element()
            .children()
            .find(|n| n.has_tag_name("data"))
            .ok_or("missing Krita transform data")?;
        let mode = required(data, "mode")?;
        let free = data
            .children()
            .find(|n| n.has_tag_name("free_transform"))
            .ok_or_else(|| format!("unsupported Krita transform mask mode {mode}"))?;
        let child = |name: &str| {
            free.children()
                .find(|n| n.has_tag_name(name))
                .ok_or_else(|| format!("missing Krita transform parameter {name}"))
        };
        let value = |name: &str| number::<f32>(child(name)?, "value");
        let point = |name: &str| {
            let p = child(name)?;
            Ok::<_, String>(Vec2::new(number(p, "x")?, number(p, "y")?))
        };
        let mut curves = Vec::new();
        let perspective = match mode {
            "0" => {
                read_channels(archive, directory, node, |_, name, channel| {
                    if let Some(index) = CHANNELS.iter().position(|&id| id == name) {
                        let keys = read_curve(channel)?;
                        if !keys.is_empty() {
                            curves.push((index, keys));
                        }
                    }
                    Ok(())
                })?;
                None
            }
            "4" => {
                let matrix = child("flattenedPerspectiveTransform")?;
                let mut entries = [0.; 9];
                for (entry, key) in entries.iter_mut().zip([
                    "m11", "m12", "m13", "m21", "m22", "m23", "m31", "m32", "m33",
                ]) {
                    *entry = number(matrix, key)?;
                }
                Some(Mat3::from_cols_array(&entries))
            }
            _ => return Err(format!("unsupported Krita transform mask mode {mode}")),
        };
        let center = point("transformedCenter")?;
        let mask = Self {
            original: point("originalCenter")?,
            pivot: point("rotationCenterOffset")?,
            camera_z: number(child("cameraPos")?, "z")?,
            perspective,
            base: [
                center.x,
                center.y,
                value("scaleX")?,
                value("scaleY")?,
                value("shearX")?,
                value("shearY")?,
                value("aX")?,
                value("aY")?,
                value("aZ")?,
            ],
            curves: curves.into_boxed_slice(),
        };
        if !mask.base.iter().all(|v| v.is_finite())
            || !mask.original.is_finite()
            || !mask.pivot.is_finite()
            || !mask.camera_z.is_finite()
            || perspective.is_some_and(|m| !m.is_finite())
        {
            return Err("invalid Krita transform mask".into());
        }
        Ok(mask)
    }

    fn at(&self, frame: u32) -> Mat3 {
        let mut params = self.base;
        for (index, curve) in &self.curves {
            let value = sample(curve, frame).expect("nonempty transform curve");
            // The config uses radians, while the last three channels store degrees.
            params[*index] = if *index >= CHANNELS.len() - 3 {
                value.to_radians()
            } else {
                value
            };
        }
        let pivot = if self.curves.is_empty() {
            Vec2::ZERO
        } else {
            self.pivot
        };
        math::transform(
            params,
            self.original,
            pivot,
            self.camera_z,
            self.perspective,
        )
    }
}
