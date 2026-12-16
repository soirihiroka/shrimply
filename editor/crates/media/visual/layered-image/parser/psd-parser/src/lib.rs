use ika_compositing::Region;
use ika_compositing::layers::{LayerLayout, LayerPixels, validate_canvas};
use std::sync::Arc;

pub struct Raster {
    document: Arc<psd::Psd>,
    index: Option<usize>,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        let width = self.document.width() as i32;
        let height = self.document.height() as i32;
        let Some(index) = self.index else {
            return Ok(LayerPixels {
                layout: LayerLayout::Rgba {
                    region: Region::full([width as u32, height as u32]),
                    pitch: width as u32 * 4,
                },
                bytes: self.document.rgba(),
            });
        };
        let layer = self.document.layer_by_idx(index);
        let x = layer.layer_left().clamp(0, width);
        let y = layer.layer_top().clamp(0, height);
        let w = layer.layer_right().saturating_add(1).clamp(x, width) - x;
        let h = layer.layer_bottom().saturating_add(1).clamp(y, height) - y;
        if w == 0 || h == 0 {
            return Ok(LayerPixels {
                layout: LayerLayout::Rgba {
                    region: Region::full([0; 2]),
                    pitch: 4,
                },
                bytes: vec![0; 4],
            });
        }
        // psd exposes only canvas-sized RGBA. Pack the visible rows in place
        // for upload, including layers with no explicit alpha channel.
        // psd 0.3.5 writes raw channels without checking the end of the canvas.
        let last_pixel =
            i64::from(layer.layer_bottom()) * i64::from(width) + i64::from(layer.layer_right());
        let overhang = last_pixel >= i64::from(height) * i64::from(width);
        let mut bytes = if overhang
            && self.document.layers().len() == 1
            && layer.parent_id().is_none()
            && !layer.visible()
            && layer.opacity() == u8::MAX
        {
            self.document.rgba()
        } else {
            if overhang {
                use psd::PsdChannelKind::{Blue, Green, Red, TransparencyMask};
                if [Red, Green, Blue, TransparencyMask]
                    .into_iter()
                    .any(|channel| {
                        matches!(
                            layer.compression(channel),
                            Ok(psd::PsdChannelCompression::RawData)
                        )
                    })
                {
                    return Err(format!(
                        "raw PSD layer {:?} extends past the canvas",
                        layer.name()
                    ));
                }
            }
            layer.rgba()
        };
        let pitch = w as usize * 4;
        if w != width || y != 0 {
            for row in 0..h as usize {
                let start = ((row + y as usize) * width as usize + x as usize) * 4;
                bytes.copy_within(start..start + pitch, row * pitch);
            }
        }
        bytes.truncate(h as usize * pitch);
        Ok(LayerPixels {
            layout: LayerLayout::Rgba {
                region: Region {
                    origin: [x as u32, y as u32],
                    size: [w as u32, h as u32],
                },
                pitch: pitch as u32,
            },
            bytes,
        })
    }
}

pub struct Document {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub groups: Vec<Group>,
}

pub struct Layer {
    pub name: String,
    pub parent: Option<u32>,
    pub raster: Raster,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: String,
    pub clipped: bool,
}

pub struct Group {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: u8,
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    let document = Arc::new(psd::Psd::from_bytes(bytes).map_err(|error| error.to_string())?);
    validate_canvas(document.width(), document.height())?;
    let groups = document
        .group_ids_in_order()
        .iter()
        .filter_map(|id| {
            let group = document.groups().get(id)?;
            Some(Group {
                id: *id,
                name: group.name().to_string(),
                parent: group.parent_id(),
                // psd 0.3.5 exposes the PSD hidden bit through `visible`.
                visible: !group.visible(),
                opacity: group.opacity(),
            })
        })
        .collect();
    let mut layers: Vec<_> = document
        .layers()
        .iter()
        .enumerate()
        .map(|(index, layer)| {
            Layer {
                name: layer.name().to_string(),
                parent: layer.parent_id(),
                raster: Raster {
                    document: document.clone(),
                    index: Some(index),
                },
                // psd 0.3.5 exposes the PSD hidden bit through `visible`.
                visible: !layer.visible(),
                opacity: layer.opacity(),
                blend_mode: format!("{:?}", layer.blend_mode()),
                // PSD stores zero for a clipping base and one for a clipped layer.
                clipped: !layer.is_clipping_mask(),
            }
        })
        .collect();
    if layers.is_empty() {
        layers.push(Layer {
            name: "Background".into(),
            parent: None,
            raster: Raster {
                document: document.clone(),
                index: None,
            },
            visible: true,
            opacity: u8::MAX,
            blend_mode: "Normal".into(),
            clipped: false,
        });
    }
    Ok(Document {
        width: document.width(),
        height: document.height(),
        layers,
        groups,
    })
}
