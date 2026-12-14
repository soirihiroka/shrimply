use rayon::prelude::*;

pub struct Document {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub groups: Vec<Group>,
}

pub struct Layer {
    pub name: String,
    pub parent: Option<u32>,
    pub rgba: Vec<u8>,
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
    let document = psd::Psd::from_bytes(bytes).map_err(|error| error.to_string())?;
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
    let layers = document
        .layers()
        .par_iter()
        .map(|layer| {
            let mut rgba = layer.rgba();
            let width = document.width() as usize;
            if width > 0 {
                let row_bytes = width * 4;
                let top = layer.layer_top();
                let bottom = layer.layer_bottom();
                let keep_start = i64::from(layer.layer_left()).clamp(0, width as i64) as usize;
                let keep_end = (i64::from(layer.layer_right()) + 1).clamp(0, width as i64) as usize;
                if keep_start >= keep_end {
                    rgba.fill(0);
                } else {
                    let left_bytes = keep_start * 4;
                    let right_bytes = keep_end * 4;
                    for (y, row) in rgba.chunks_exact_mut(row_bytes).enumerate() {
                        let y = y as i32;
                        if y < top || y > bottom {
                            row.fill(0);
                        } else {
                            row[..left_bytes].fill(0);
                            row[right_bytes..].fill(0);
                        }
                    }
                }
            }
            Layer {
                name: layer.name().to_string(),
                parent: layer.parent_id(),
                rgba,
                // psd 0.3.5 exposes the PSD hidden bit through `visible`.
                visible: !layer.visible(),
                opacity: layer.opacity(),
                blend_mode: format!("{:?}", layer.blend_mode()),
                // PSD stores zero for a clipping base and one for a clipped layer.
                clipped: !layer.is_clipping_mask(),
            }
        })
        .collect();
    Ok(Document {
        width: document.width(),
        height: document.height(),
        layers,
        groups,
    })
}
