//! Normalize bundled symbolic artwork once for layout and drawing.

use crate::cache::Cache;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconSet {
    #[default]
    #[serde(rename = "adw")]
    Adwaita,
    Fluent,
    Material,
}

impl IconSet {
    pub const NAMES: [&str; 4] = ["adw", "adwaita", "fluent", "material"];

    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "adw" | "adwaita" => Ok(Self::Adwaita),
            "fluent" => Ok(Self::Fluent),
            "material" => Ok(Self::Material),
            _ => Err(format!("unknown icon set '{name}'")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Adwaita => "adw",
            Self::Fluent => "fluent",
            Self::Material => "material",
        }
    }

    fn variants(self) -> &'static [&'static str] {
        match self {
            Self::Adwaita => &["symbolic"],
            Self::Fluent => &["regular", "filled", "light"],
            Self::Material => &[
                "outlined",
                "rounded",
                "sharp",
                "outlined-filled",
                "rounded-filled",
                "sharp-filled",
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Key {
    set: IconSet,
    variant: String,
    name: String,
}

#[derive(Debug)]
pub struct Icon {
    key: Key,
    tree: Arc<usvg::Tree>,
    retained: usize,
    points: usize,
    layers: usize,
}

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Icon {
    pub(super) fn fingerprint(&self) -> String {
        let Key { set, variant, name } = &self.key;
        format!("icon:{}:{variant}:{name}", set.name())
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        self.retained
    }

    pub fn tree(&self) -> &Arc<usvg::Tree> {
        &self.tree
    }

    pub fn dimensions(&self) -> [u32; 2] {
        crate::math::media::svg_dimensions(&self.tree)
    }

    pub(crate) fn drawing_cost(&self) -> (usize, usize) {
        (self.points, self.layers)
    }
}

pub(super) fn load(set: IconSet, variant: Option<&str>, name: &str) -> Result<Arc<Icon>, String> {
    static CACHE: OnceLock<Mutex<Cache<Key, Icon>>> = OnceLock::new();
    let variants = set.variants();
    let variant = variant.unwrap_or(variants[0]);
    if !variants.contains(&variant) {
        return Err(format!(
            "unknown {} icon variant '{variant}'; use {}",
            set.name(),
            variants.join(", ")
        ));
    }
    let name = name.strip_suffix(".svg").unwrap_or(name);
    let name = match set {
        IconSet::Adwaita => name.strip_suffix("-symbolic").unwrap_or(name).to_owned(),
        IconSet::Fluent | IconSet::Material => name.replace('-', "_"),
    };
    let key = Key {
        set,
        variant: variant.to_owned(),
        name,
    };
    let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(4 * 1024 * 1024, 256)));
    let mut cache = cache.lock().expect("icon cache poisoned");
    if let Some(icon) = cache.get(&key) {
        return Ok(icon);
    }
    let name = &key.name;
    let source = match set {
        IconSet::Adwaita => ika::icons::svg(&format!("{name}-symbolic")),
        IconSet::Fluent => ika::icons::fluent_svg(name, variant),
        IconSet::Material => ika::icons::material_svg(name, variant),
    }
    .ok_or_else(|| format!("unknown {} {variant} icon '{name}'", set.name()))?;
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_str(source, &options)
        .map_err(|error| format!("parse icon '{name}': {error}"))?;
    let mut points = 0;
    let layers = inspect(tree.root(), &mut points)
        .ok_or_else(|| format!("icon '{name}' requires SVG artwork beyond symbolic paths"))?;
    if points == 0 {
        return Err(format!("icon '{name}' has no visible vector paths"));
    }
    let retained = source.len() + points * 32;
    let icon = Arc::new(Icon {
        key: key.clone(),
        tree: Arc::new(tree),
        retained,
        points,
        layers,
    });
    cache.insert(key, icon.clone(), retained);
    Ok(icon)
}

fn inspect(group: &usvg::Group, points: &mut usize) -> Option<usize> {
    if super::svg_group_has_effects(group) {
        return None;
    }
    let mut layers = 0;
    for node in group.children() {
        match node {
            usvg::Node::Group(child) => layers = layers.max(inspect(child, points)?),
            usvg::Node::Path(path) if path.is_visible() => {
                let fill = path.fill().map(usvg::Fill::paint);
                let stroke = path.stroke().map(usvg::Stroke::paint);
                if fill
                    .into_iter()
                    .chain(stroke)
                    .any(|paint| !matches!(paint, usvg::Paint::Color(_)))
                {
                    return None;
                }
                *points += path.data().len() * (1 + usize::from(stroke.is_some()));
            }
            usvg::Node::Path(_) => (),
            _ => return None,
        }
    }
    Some(layers + usize::from(group.opacity().get() < 1.))
}

pub(super) fn serialize<S: Serializer>(icon: &Icon, serializer: S) -> Result<S::Ok, S::Error> {
    icon.key.serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Arc<Icon>, D::Error> {
    let Key { set, variant, name } = Key::deserialize(deserializer)?;
    load(set, Some(&variant), &name).map_err(serde::de::Error::custom)
}
