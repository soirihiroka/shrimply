use hashbrown::HashMap;

use shrimply_asset::AssetSnapshot;

pub use ika::compositing::layers::LayerLayout;
use ika::compositing::layers::LayerPixels;
pub use kra_parser::Animation;
use kra_parser::{Opacity, Transforms};
pub use shrimply_render_core::LayerBlendMode as BlendMode;
use std::sync::Arc;

enum LayerContent {
    Psd(psd_parser::Raster),
    Krita(kra_parser::LayerContent),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cel {
    Still,
    Paint(kra_parser::Cel),
}

pub enum DecodedLayer {
    Pixels(LayerPixels),
    Svg(Option<Arc<ika::svg::Svg>>),
}

impl ImageLayer {
    pub fn cel_at(&self, frame: u32) -> Option<Cel> {
        match &self.content {
            LayerContent::Krita(kra_parser::LayerContent::Paint(raster)) => {
                raster.cel_at(frame).map(Cel::Paint)
            }
            _ => Some(Cel::Still),
        }
    }

    pub fn decode(&self, cel: Cel) -> Result<DecodedLayer, String> {
        match (&self.content, cel) {
            (LayerContent::Psd(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Krita(kra_parser::LayerContent::Paint(raster)), Cel::Paint(key)) => {
                raster.decode(key).map(DecodedLayer::Pixels)
            }
            (LayerContent::Krita(kra_parser::LayerContent::Svg(svg)), Cel::Still) => {
                Ok(DecodedLayer::Svg(svg.clone()))
            }
            _ => Err("cel does not belong to this layer".into()),
        }
    }
}

pub struct LayeredImage {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<ImageLayer>,
    pub groups: Vec<LayerGroup>,
    pub entries: Vec<LayerEntry>,
    pub animation: Option<Animation>,
}

pub struct ImageLayer {
    pub path: String,
    pub name: String,
    pub parent: Option<u32>,
    content: LayerContent,
    pub visible: bool,
    pub opacity: Opacity,
    pub transforms: Transforms,
    pub blend_mode: BlendMode,
    pub clipped: bool,
}

pub struct LayerGroup {
    pub id: u32,
    pub path: String,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: Opacity,
    pub transforms: Transforms,
}

#[derive(Clone, Debug)]
pub struct LayerEntry {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub visible: bool,
    pub group: bool,
}

pub fn load(snapshot: &AssetSnapshot) -> Result<LayeredImage, String> {
    let asset = snapshot.asset();
    let extension = asset
        .extension()
        .and_then(|e| e.to_str())
        .ok_or_else(|| format!("{} has no file extension", asset.display()))?;
    macro_rules! map_groups {
        ($groups:expr, $g:ident => $transforms:expr) => {
            $groups
                .into_iter()
                .map(|$g| LayerGroup {
                    id: $g.id,
                    path: String::new(),
                    name: $g.name,
                    parent: $g.parent,
                    visible: $g.visible,
                    opacity: Opacity::from($g.opacity),
                    transforms: $transforms,
                })
                .collect()
        };
    }
    let parsed = if extension.eq_ignore_ascii_case("psd") {
        psd_parser::parse(&snapshot.read()?).and_then(|doc| {
            let groups = map_groups!(doc.groups, g => Transforms::default());
            let layers = doc
                .layers
                .into_iter()
                .map(|l| {
                    Ok(ImageLayer {
                        path: String::new(),
                        name: l.name,
                        parent: l.parent,
                        content: LayerContent::Psd(l.raster),
                        visible: l.visible,
                        opacity: l.opacity.into(),
                        transforms: Transforms::default(),
                        blend_mode: parse_blend_mode(&l.blend_mode, true)?,
                        clipped: l.clipped,
                    })
                })
                .collect::<Result<_, String>>()?;
            Ok(finalize(doc.width, doc.height, groups, layers, None, None))
        })
    } else if extension.eq_ignore_ascii_case("kra") {
        kra_parser::parse_reader(snapshot.open_reader().map_err(|e| e.to_string())?).and_then(
            |doc| {
                let groups = map_groups!(doc.groups, g => g.transforms);
                let layers = doc
                    .layers
                    .into_iter()
                    .map(|l| {
                        Ok(ImageLayer {
                            path: String::new(),
                            name: l.name,
                            parent: l.parent,
                            content: LayerContent::Krita(l.content),
                            visible: l.visible,
                            opacity: l.opacity,
                            transforms: l.transforms,
                            blend_mode: parse_blend_mode(&l.blend_mode, false)?,
                            clipped: false,
                        })
                    })
                    .collect::<Result<_, String>>()?;
                Ok(finalize(
                    doc.width,
                    doc.height,
                    groups,
                    layers,
                    Some(&doc.nodes),
                    doc.animation,
                ))
            },
        )
    } else {
        return Err(format!("unsupported layered image extension {extension:?}"));
    };
    let image = parsed.map_err(|error| format!("could not parse {}: {error}", asset.display()))?;
    snapshot.verify_current()?;
    Ok(image)
}

fn finalize(
    width: u32,
    height: u32,
    mut groups: Vec<LayerGroup>,
    mut layers: Vec<ImageLayer>,
    nodes: Option<&[kra_parser::Node]>,
    animation: Option<Animation>,
) -> LayeredImage {
    let group_by_id: HashMap<u32, usize> =
        groups.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
    let (mut layer_dups, mut group_dups) = (HashMap::new(), HashMap::new());
    let layer_depths: Vec<usize> = layers
        .iter_mut()
        .map(|l| {
            let (path, depth) = numbered_path(
                &groups,
                &group_by_id,
                &mut layer_dups,
                l.parent,
                &l.name,
                false,
            );
            l.path = path;
            depth
        })
        .collect();
    let group_meta: Vec<(String, usize)> = groups
        .iter()
        .map(|g| {
            numbered_path(
                &groups,
                &group_by_id,
                &mut group_dups,
                g.parent,
                &g.name,
                true,
            )
        })
        .collect();
    let mut group_depths = Vec::with_capacity(groups.len());
    for (group, (path, depth)) in groups.iter_mut().zip(group_meta) {
        group.path = path;
        group_depths.push(depth);
    }

    let entry_of = |path: &String, name: &String, depth, visible, group| LayerEntry {
        path: path.clone(),
        name: name.clone(),
        depth,
        visible,
        group,
    };
    let make_group = |i: usize| {
        let g = &groups[i];
        entry_of(&g.path, &g.name, group_depths[i], g.visible, true)
    };
    let make_layer = |i: usize| {
        let l = &layers[i];
        entry_of(&l.path, &l.name, layer_depths[i], l.visible, false)
    };
    let entries = match nodes {
        Some(nodes) => nodes
            .iter()
            .filter_map(|node| match *node {
                kra_parser::Node::Layer(i) => (i < layers.len()).then(|| make_layer(i)),
                kra_parser::Node::Group(id) => group_by_id.get(&id).copied().map(make_group),
            })
            .collect(),
        None => (0..groups.len())
            .rev()
            .map(make_group)
            .chain((0..layers.len()).rev().map(make_layer))
            .collect(),
    };
    LayeredImage {
        width,
        height,
        layers,
        groups,
        entries,
        animation,
    }
}

fn numbered_path(
    groups: &[LayerGroup],
    group_by_id: &HashMap<u32, usize>,
    duplicates: &mut HashMap<String, u32>,
    mut parent: Option<u32>,
    name: &str,
    is_group: bool,
) -> (String, usize) {
    let mut names = vec![name];
    while let Some(group) = parent
        .and_then(|id| group_by_id.get(&id))
        .map(|&index| &groups[index])
    {
        names.push(group.name.as_str());
        parent = group.parent;
    }
    let depth = names.len() - 1;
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
    (path, depth)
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
            return Err(format!(
                "unsupported {} blend mode {name}",
                if psd { "PSD" } else { "Krita" }
            ));
        }
    })
}
