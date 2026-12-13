use hashbrown::HashMap;
use std::sync::Arc;

use shrimply_asset::Asset;

pub use kra_parser::LayerContent;
pub use shrimply_render_core::LayerBlendMode as BlendMode;

pub struct LayeredImage {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<ImageLayer>,
    pub groups: Vec<LayerGroup>,
    pub entries: Vec<LayerEntry>,
}

pub struct ImageLayer {
    pub path: String,
    pub name: String,
    pub parent: Option<u32>,
    pub content: LayerContent,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub clipped: bool,
}

pub struct LayerGroup {
    pub id: u32,
    pub path: String,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: u8,
}

#[derive(Clone, Debug)]
pub struct LayerEntry {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub visible: bool,
    pub group: bool,
}

pub fn load(source: impl Into<Asset>) -> Result<Arc<LayeredImage>, String> {
    let asset = source.into();
    let snapshot = asset.snapshot()?;
    let bytes = snapshot.read()?;
    let extension = asset
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or_else(|| format!("{} has no file extension", asset.display()))?;
    let image = if extension.eq_ignore_ascii_case("psd") {
        psd_parser::parse(&bytes)
            .and_then(from_psd)
            .map_err(|error| format!("could not parse {}: {error}", asset.display()))
    } else if extension.eq_ignore_ascii_case("kra") {
        kra_parser::parse(&bytes)
            .and_then(from_kra)
            .map_err(|error| format!("could not parse {}: {error}", asset.display()))
    } else {
        Err(format!("unsupported layered image extension {extension:?}"))
    }?;
    snapshot.verify_current()?;
    Ok(Arc::new(image))
}

macro_rules! map_groups {
    ($groups:expr) => {
        $groups
            .into_iter()
            .map(|g| LayerGroup {
                id: g.id,
                path: String::new(),
                name: g.name,
                parent: g.parent,
                visible: g.visible,
                opacity: g.opacity,
            })
            .collect()
    };
}

fn from_psd(document: psd_parser::Document) -> Result<LayeredImage, String> {
    let groups = map_groups!(document.groups);
    let layers = document
        .layers
        .into_iter()
        .map(|l| {
            Ok(ImageLayer {
                path: String::new(),
                name: l.name,
                parent: l.parent,
                content: LayerContent::Rgba(l.rgba),
                visible: l.visible,
                opacity: l.opacity,
                blend_mode: parse_blend_mode(&l.blend_mode, true)?,
                clipped: l.clipped,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(finalize(
        document.width,
        document.height,
        groups,
        layers,
        None,
    ))
}

fn from_kra(document: kra_parser::Document) -> Result<LayeredImage, String> {
    let groups = map_groups!(document.groups);
    let layers = document
        .layers
        .into_iter()
        .map(|l| {
            Ok(ImageLayer {
                path: String::new(),
                name: l.name,
                parent: l.parent,
                content: l.content,
                visible: l.visible,
                opacity: l.opacity,
                blend_mode: parse_blend_mode(&l.blend_mode, false)?,
                clipped: false,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(finalize(
        document.width,
        document.height,
        groups,
        layers,
        Some(&document.nodes),
    ))
}

type Parents<'a> = HashMap<u32, (Option<u32>, &'a str)>;

fn finalize(
    width: u32,
    height: u32,
    mut groups: Vec<LayerGroup>,
    mut layers: Vec<ImageLayer>,
    nodes: Option<&[kra_parser::Node]>,
) -> LayeredImage {
    let parents: Parents<'_> = groups
        .iter()
        .map(|group| (group.id, (group.parent, group.name.as_str())))
        .collect();
    let mut layer_dups = HashMap::new();
    for layer in &mut layers {
        layer.path = numbered_path(&parents, &mut layer_dups, layer.parent, &layer.name, false);
    }
    let mut group_dups = HashMap::new();
    let group_paths: Vec<String> = groups
        .iter()
        .map(|g| numbered_path(&parents, &mut group_dups, g.parent, &g.name, true))
        .collect();
    drop(parents);
    for (group, path) in groups.iter_mut().zip(group_paths) {
        group.path = path;
    }
    let entry_of = |path: &str, name: &str, parent, visible, group| LayerEntry {
        path: path.to_owned(),
        name: name.to_owned(),
        depth: parent_depth(&groups, parent),
        visible,
        group,
    };
    let entries = match nodes {
        Some(nodes) => nodes
            .iter()
            .filter_map(|node| match *node {
                kra_parser::Node::Layer(index) => layers
                    .get(index)
                    .map(|l| entry_of(&l.path, &l.name, l.parent, l.visible, false)),
                kra_parser::Node::Group(id) => groups
                    .iter()
                    .find(|g| g.id == id)
                    .map(|g| entry_of(&g.path, &g.name, g.parent, g.visible, true)),
            })
            .collect(),
        None => groups
            .iter()
            .rev()
            .map(|g| entry_of(&g.path, &g.name, g.parent, g.visible, true))
            .chain(
                layers
                    .iter()
                    .rev()
                    .map(|l| entry_of(&l.path, &l.name, l.parent, l.visible, false)),
            )
            .collect(),
    };
    LayeredImage {
        width,
        height,
        layers,
        groups,
        entries,
    }
}

fn numbered_path(
    parents: &Parents<'_>,
    duplicates: &mut HashMap<String, u32>,
    mut parent: Option<u32>,
    name: &str,
    is_group: bool,
) -> String {
    let mut names = vec![name];
    while let Some((next, name)) = parent.and_then(|id| parents.get(&id)) {
        names.push(name);
        parent = *next;
    }
    names.reverse();
    let mut base = names.join("/");
    if is_group {
        base.push_str("#group");
    }
    let duplicate = duplicates.entry(base.clone()).or_default();
    let path = if is_group && *duplicate == 0 {
        base
    } else {
        format!("{base}#{duplicate}")
    };
    *duplicate += 1;
    path
}

fn parent_depth(groups: &[LayerGroup], mut parent: Option<u32>) -> usize {
    let mut depth = 0;
    while let Some(id) = parent {
        let Some(group) = groups.iter().find(|group| group.id == id) else {
            break;
        };
        depth += 1;
        parent = group.parent;
    }
    depth
}

fn parse_blend_mode(name: &str, psd: bool) -> Result<BlendMode, String> {
    use BlendMode::*;
    let key: String = name
        .chars()
        .filter(|c| !matches!(c, '_' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    Ok(match key.as_str() {
        "passthrough" if psd => PassThrough,
        "normal" => Normal,
        "dissolve" => Dissolve,
        "darken" => Darken,
        "multiply" => Multiply,
        "colorburn" | "burn" => ColorBurn,
        "linearburn" => LinearBurn,
        "darkercolor" => DarkerColor,
        "lighten" => Lighten,
        "screen" => Screen,
        "colordodge" | "dodge" => ColorDodge,
        "lineardodge" | "add" => Add,
        "lightercolor" => LighterColor,
        "overlay" => Overlay,
        "softlight" => SoftLight,
        "hardlight" => HardLight,
        "vividlight" => VividLight,
        "linearlight" => LinearLight,
        "pinlight" => PinLight,
        "hardmix" | "hardmixphotoshop" => HardMix,
        "difference" | "diff" => Difference,
        "exclusion" => Exclusion,
        "subtract" => Subtract,
        "divide" => Divide,
        "reflect" if !psd => Reflect,
        "hue" => Hue,
        "saturation" => Saturation,
        "color" => Color,
        "luminosity" | "luminize" => Luminosity,
        _ => {
            let kind = if psd { "PSD" } else { "Krita" };
            return Err(format!("unsupported {kind} blend mode {name}"));
        }
    })
}
