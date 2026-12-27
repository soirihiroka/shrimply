use ebi_runtime::ebi_render::inochi2d::{Parameter, Pose, Puppet};
use panko::Vec2;
use shrimply_compute_client::face::Channels;

pub(super) struct Mapping(Vec<Box<str>>);
impl Mapping {
    pub fn new(model: &Puppet) -> Result<Self, String> {
        let mapping = Self(
            model
                .parameters
                .iter()
                .map(|p| {
                    p.name
                        .chars()
                        .filter(char::is_ascii_alphanumeric)
                        .map(|c| c.to_ascii_lowercase())
                        .collect::<String>()
                        .into_boxed_str()
                })
                .collect(),
        );
        if !mapping
            .0
            .iter()
            .any(|name| channel(name, &Channels::default()).is_some())
        {
            return Err(
                "No supported head, eye, brow or mouth parameters in this Inochi2D model".into(),
            );
        }
        Ok(mapping)
    }

    pub fn pose(
        &self,
        puppet: &Puppet,
        face: Option<Channels>,
        previous: &[Vec2],
        strength: f32,
    ) -> Pose {
        puppet
            .parameters
            .iter()
            .zip(&self.0)
            .zip(previous)
            .map(|((param, name), &last)| {
                let target =
                    face.and_then(|f| channel(name, &f))
                        .map_or(param.defaults, |(value, unit)| {
                            let v = remap(param, value, unit);
                            param.defaults.lerp(v, strength)
                        });
                last.lerp(
                    target,
                    if face.is_none() {
                        0.18
                    } else if name.contains("blink") {
                        0.9
                    } else {
                        0.6
                    },
                )
            })
            .collect()
    }
}

fn remap(p: &Parameter, value: Vec2, unit: bool) -> Vec2 {
    let ratio = if unit {
        value
    } else {
        value * 0.5 + Vec2::splat(0.5)
    };
    p.min + (p.max - p.min) * ratio.clamp(Vec2::ZERO, Vec2::ONE)
}

fn channel(name: &str, face: &Channels) -> Option<(Vec2, bool)> {
    let [yaw, pitch, roll] = face.head;
    let [jaw, wide] = face.mouth;
    let side = |[l, r]: [f32; 2]| {
        if name.contains("left") || name.ends_with('l') {
            l
        } else if name.contains("right") || name.ends_with('r') {
            r
        } else {
            (l + r) * 0.5
        }
    };
    let signed = |x| Some((Vec2::new(x, 0.), false));
    let unit = |x| Some((Vec2::new(x, 0.), true));
    match name {
        "headyawpitch" | "headxy" | "headrotation" | "headangle" => {
            Some((Vec2::new(yaw, pitch), false))
        }
        "headyaw" | "headx" | "anglex" => signed(yaw),
        "headpitch" | "heady" | "angley" => signed(pitch),
        "headroll" | "headz" | "anglez" => signed(roll),
        "bodyyawpitch" | "bodyxy" => Some((Vec2::new(yaw, pitch) * 0.35, false)),
        "bodyroll" => signed(roll * 0.35),
        "mouthshape" | "mouth" => Some((Vec2::new((wide + 1.) * 0.5, 1. - jaw), true)),
        "mouthopen" | "jawopen" | "mouthopeny" => unit(jaw),
        "mouthwidth" | "mouthform" | "smile" => signed(wide),
        _ if name.contains("brow") && !name.contains("physics") => signed(side(face.brow)),
        _ if name.contains("blink") => unit(side(face.blink)),
        _ if name.contains("eye") && name.contains("open") => unit(1. - side(face.blink)),
        _ if name.contains("eye")
            && (name.contains("move") || name.contains("gaze") || name.contains("look")) =>
        {
            Some((face.gaze.into(), false))
        }
        _ => None,
    }
}
