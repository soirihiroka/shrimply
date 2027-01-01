use hashbrown::HashMap;
use std::sync::Arc;

pub use ika::compositing::layers::LayerLayout;
use ika::compositing::layers::LayerPixels;
use kra_parser::{Opacity, Transforms};
use shrimply_asset::{AssetSnapshot, LayeredFormat, media_extension};
pub use shrimply_layered_image_common::{Animation, BlendMode, Node};
use shrimply_layered_image_common::{Document, parse_blend_mode};

enum LayerContent {
    Aseprite(ase_parser::Raster),
    Clip(clip_parser::Raster),
    Exr(exr_parser::Raster),
    Krita(kra_parser::LayerContent),
    Ora(ora_parser::Raster),
    Pdn(pdn_parser::Raster),
    Procreate(procreate_parser::Raster),
    Psd(psd_parser::Raster),
    Sai(sai_parser::Content),
    Tiff(tiff_parser::Raster),
    Xcf(xcf_parser::Raster),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cel {
    Still,
    SaiArtwork(Option<ika::fonts::FontEpoch>),
    Paint(kra_parser::Cel),
    Aseprite(ase_parser::Cel),
}

pub enum DecodedLayer {
    Pixels(LayerPixels),
    Vector(VectorLayer),
}

#[derive(Clone)]
pub enum VectorLayer {
    Svg(Option<Arc<ika::svg::Svg>>),
    Sai(Arc<sai_parser::Artwork>),
}

impl ImageLayer {
    pub fn cel_at(&self, frame: u32) -> Option<Cel> {
        match &self.content {
            LayerContent::Krita(kra_parser::LayerContent::Paint(raster)) => {
                raster.cel_at(frame).map(Cel::Paint)
            }
            LayerContent::Aseprite(raster) => raster.cel_at(frame).map(Cel::Aseprite),
            LayerContent::Sai(sai_parser::Content::Vector(art)) => {
                Some(Cel::SaiArtwork(art.font_epoch()))
            }
            _ => Some(Cel::Still),
        }
    }

    pub fn decode(&self, cel: Cel) -> Result<DecodedLayer, String> {
        match (&self.content, cel) {
            (LayerContent::Krita(kra_parser::LayerContent::Paint(raster)), Cel::Paint(key)) => {
                raster.decode(key).map(DecodedLayer::Pixels)
            }
            (LayerContent::Krita(kra_parser::LayerContent::Svg(svg)), Cel::Still) => {
                Ok(DecodedLayer::Vector(VectorLayer::Svg(svg.clone())))
            }
            (LayerContent::Aseprite(raster), Cel::Aseprite(key)) => {
                raster.decode(key).map(DecodedLayer::Pixels)
            }
            (LayerContent::Clip(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Exr(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Ora(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Pdn(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Procreate(raster), Cel::Still) => {
                raster.decode().map(DecodedLayer::Pixels)
            }
            (LayerContent::Psd(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Sai(sai_parser::Content::Raster(raster)), Cel::Still) => {
                raster.decode().map(DecodedLayer::Pixels)
            }
            (LayerContent::Sai(sai_parser::Content::Vector(art)), Cel::SaiArtwork(_)) => {
                Ok(DecodedLayer::Vector(VectorLayer::Sai(art.clone())))
            }
            (LayerContent::Tiff(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
            (LayerContent::Xcf(raster), Cel::Still) => raster.decode().map(DecodedLayer::Pixels),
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
    pub nodes: Vec<Node>,
    pub retained_bytes: usize,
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
    pub blend_mode: BlendMode,
    pub clipped: bool,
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

pub fn is_layered_raster(snapshot: &AssetSnapshot) -> Result<bool, String> {
    let open = || snapshot.open_reader().map_err(|e| e.to_string());
    match format_of(snapshot) {
        Some(LayeredFormat::Exr) => exr_parser::is_multilayer(open()?),
        Some(LayeredFormat::Tiff) => tiff_parser::is_layered(open()?),
        _ => Ok(false),
    }
}

fn format_of(snapshot: &AssetSnapshot) -> Option<LayeredFormat> {
    LayeredFormat::from_extension(&media_extension(snapshot.path())?.to_ascii_lowercase())
}

const fn assert_send_sync<T: Send + Sync>() {}
const _: () = assert_send_sync::<LayeredImage>();

pub fn load(snapshot: &AssetSnapshot) -> Result<LayeredImage, String> {
    fn convert<R>(doc: Document<R>, wrap: fn(R) -> LayerContent) -> Result<LayeredImage, String> {
        let groups = doc
            .groups
            .into_iter()
            .map(|g| LayerGroup {
                blend_mode: g.blend_mode,
                clipped: g.clipped,
                path: String::new(),
                name: g.name,
                parent: g.parent,
                visible: g.visible,
                opacity: g.opacity.into(),
                transforms: Transforms::default(),
            })
            .collect();
        let layers = doc
            .layers
            .into_iter()
            .map(|l| ImageLayer {
                path: String::new(),
                name: l.name,
                parent: l.parent,
                content: wrap(l.raster),
                visible: l.visible,
                opacity: l.opacity.into(),
                transforms: Transforms::default(),
                blend_mode: l.blend_mode,
                clipped: l.clipped,
            })
            .collect();
        finalize(
            doc.width,
            doc.height,
            groups,
            layers,
            doc.nodes,
            doc.animation,
            doc.retained_bytes,
        )
    }

    let asset = snapshot.path();
    let reader = snapshot.open_reader().map_err(|e| e.to_string())?;
    use LayeredFormat::*;
    let parsed = match format_of(snapshot) {
        Some(Psd) => psd_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Psd)),
        Some(Ora) => ora_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Ora)),
        Some(Xcf) => xcf_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Xcf)),
        Some(Pdn) => pdn_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Pdn)),
        Some(Clip) => {
            clip_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Clip))
        }
        Some(Procreate) => {
            procreate_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Procreate))
        }
        Some(Exr) => exr_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Exr)),
        Some(Tiff) => {
            tiff_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Tiff))
        }
        Some(Sai) => sai_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Sai)),
        Some(Aseprite) => {
            ase_parser::parse_reader(reader).and_then(|d| convert(d, LayerContent::Aseprite))
        }
        Some(Krita) => kra_parser::parse_reader(reader).and_then(|doc| {
            let groups = doc
                .groups
                .into_iter()
                .map(|g| LayerGroup {
                    blend_mode: g.blend_mode,
                    clipped: false,
                    path: String::new(),
                    name: g.name,
                    parent: g.parent,
                    visible: g.visible,
                    opacity: g.opacity,
                    transforms: g.transforms,
                })
                .collect();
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
                        blend_mode: parse_blend_mode(&l.blend_mode, "Krita")?,
                        clipped: false,
                    })
                })
                .collect::<Result<_, String>>()?;
            finalize(
                doc.width,
                doc.height,
                groups,
                layers,
                doc.nodes,
                doc.animation,
                0,
            )
        }),
        None => return Err(format!("unsupported layered image {}", asset.display())),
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
    nodes: Vec<Node>,
    animation: Option<Animation>,
    retained_bytes: usize,
) -> Result<LayeredImage, String> {
    let mut retained_bytes = retained_bytes
        .saturating_add(groups.len() * size_of::<LayerGroup>())
        .saturating_add(nodes.len() * (size_of::<Node>() + size_of::<LayerEntry>()));
    let mut paths = HashMap::<String, (bool, bool, usize)>::new();
    let mut entries = Vec::with_capacity(nodes.len());
    let mut ancestors = Vec::new();
    let mut prefix = String::new();
    let mut clipped_above = false;
    for &node in &nodes {
        let (parent, name, visible, clipped, path) = match node {
            Node::Layer(i) => {
                let l = &mut layers[i];
                (l.parent, &l.name, l.visible, l.clipped, &mut l.path)
            }
            Node::Group(id) => {
                let g = &mut groups[id as usize];
                (g.parent, &g.name, g.visible, g.clipped, &mut g.path)
            }
        };
        // Bottom-up compositing needs each group's children to be contiguous.
        while ancestors.last().map(|&(id, _, _)| id) != parent {
            let (_, len, was_clipped) = ancestors
                .pop()
                .ok_or("non-contiguous layered image group")?;
            prefix.truncate(len);
            clipped_above = was_clipped;
        }
        let group = matches!(node, Node::Group(_));
        let suffix = if group { "#group" } else { "" };
        let base = format!("{prefix}{name}{suffix}");
        // A layer named "A#group" and a group named "A" share a base. Keep
        // their original first paths and number duplicates in one namespace.
        let (seen_group, seen_layer, duplicate) = paths.entry(base.clone()).or_default();
        let seen = if group { seen_group } else { seen_layer };
        *path = if *seen {
            *duplicate += 1;
            format!("{base}#{duplicate}")
        } else if group {
            base
        } else {
            format!("{base}#0")
        };
        *seen = true;
        // The inspector and the renderer each own a copy of the name and path.
        retained_bytes = retained_bytes.saturating_add(2 * (name.len() + path.len()));
        entries.push(LayerEntry {
            path: path.clone(),
            name: name.clone(),
            depth: ancestors.len(),
            visible,
            group,
        });
        if let Node::Group(id) = node {
            ancestors.push((id, prefix.len(), clipped));
            prefix.push_str(name);
            prefix.push('/');
            // A clipping chain needs one alpha surface for the whole group.
            let blend = &mut groups[id as usize].blend_mode;
            if (clipped || clipped_above) && *blend == BlendMode::PassThrough {
                *blend = BlendMode::Normal;
            }
            clipped_above = false;
        } else {
            clipped_above = clipped;
        }
    }
    Ok(LayeredImage {
        width,
        height,
        layers,
        groups,
        entries,
        nodes,
        retained_bytes,
        animation,
    })
}
