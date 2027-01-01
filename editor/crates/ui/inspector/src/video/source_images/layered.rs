use super::*;
use hashbrown::HashMap;

const PREFIX: &str = "/content/layers/";

// Keep stored indices stable across reorders. Layers added to the file or
// missing after a reset get consecutive slots after the existing overrides.
fn layer_indices(stored: &[LayerVisibility], layers: &[Layer]) -> (Vec<usize>, bool) {
    let mut paths: HashMap<_, _> = stored
        .iter()
        .enumerate()
        .map(|(i, value)| (value.path.as_str(), i))
        .collect();
    let mut next = stored.len();
    let indices = layers
        .iter()
        .map(|layer| {
            paths.remove(layer.entry.path.as_str()).unwrap_or_else(|| {
                let index = next;
                next += 1;
                index
            })
        })
        .collect();
    let stale = paths
        .values()
        .any(|&i| stored[i].visibility.is_some() || stored[i].transform.is_some());
    (indices, stale)
}

impl Layer {
    fn set_default(&self, stored: &mut LayerVisibility, field: &str) {
        if field == "visibility" {
            stored.visibility = Some(self.visibility.clone());
        } else {
            stored.transform = Some(self.transform.clone());
        }
    }

    fn values<'a>(
        &'a self,
        stored: Option<&'a LayerVisibility>,
    ) -> (uuid::Uuid, &'a TimelineValue<TimelineBool>, &'a Transform) {
        (
            stored.map_or(self.id, |v| v.id),
            stored
                .and_then(|v| v.visibility.as_ref())
                .unwrap_or(&self.visibility),
            stored
                .and_then(|v| v.transform.as_ref())
                .unwrap_or(&self.transform),
        )
    }
}

pub(super) fn controls(
    item: &VideoItem,
    layers: &[Layer],
    runtime: InspectorRuntime,
) -> Vec<InspectorControl> {
    let VideoItemContent::LayeredImage(image) = &item.content else {
        unreachable!("layered image controls")
    };
    let (indices, stale) = layer_indices(&image.layers, layers);
    let mut controls = Vec::new();
    for (row, (layer, index)) in layers.iter().zip(indices).enumerate() {
        let (id, visibility, transform) = layer.values(image.layers.get(index));
        let path = format!("{PREFIX}{index}/visibility");
        let label: String = layer
            .entry
            .name
            .chars()
            .filter(|character| *character != '\0')
            .collect();
        let has_child_layers = layers
            .get(row + 1)
            .is_some_and(|next| next.entry.depth > layer.entry.depth);
        controls.push(
            crate::present::layered_bool(&path, label, visibility, runtime, "visual-bool")
                .target(id)
                .timeline_commits("visual-bool-keyframes", "visual-bool-expression")
                .tree(crate::ControlTree {
                    depth: layer.entry.depth,
                    key: format!("layer:{}", layer.entry.path),
                    has_children: true,
                    default_expanded: has_child_layers,
                }),
        );
        let transform_depth = if has_child_layers {
            controls.push(InspectorControl::tree_heading(
                "Transform",
                format!("layer-transform:{}", layer.entry.path),
                layer.entry.depth + 1,
                false,
            ));
            layer.entry.depth + 2
        } else {
            layer.entry.depth + 1
        };
        let section = crate::present::transform_section(
            format!("{PREFIX}{index}/transform"),
            transform,
            runtime,
            Some(id),
        );
        for control in section.controls {
            controls.push(control.tree_child(transform_depth));
        }
    }
    if stale {
        controls.push(
            InspectorControl::new(
                ControlKind::ReadOnly,
                "",
                "Some layer overrides no longer match the file",
            )
            .read_only(),
        );
    }
    controls
}

fn layer_field(path: &str) -> Result<(usize, &str), String> {
    let (index, field) = path.split_once('/').ok_or("Invalid layer control")?;
    Ok((index.parse().map_err(|_| "Invalid layer index")?, field))
}

impl InspectorController {
    pub(crate) fn reset_image_layer_default(
        &self,
        item: &VideoItem,
        stored: &mut [LayerVisibility],
        path: &str,
    ) -> Result<(), String> {
        let Some(path) = path.strip_prefix(PREFIX) else {
            return Ok(());
        };
        let (index, field) = layer_field(path)?;
        let value = stored.get_mut(index).ok_or("Invalid layer index")?;
        let data = self.visual_sources.borrow_mut().layered(item)?;
        let Data::Layered(layers, _) = &*data else {
            return Err("Source is no longer a layered image".into());
        };
        let layer = layers
            .iter()
            .find(|layer| layer.entry.path == value.path)
            .ok_or("Image layer is no longer available")?;
        layer.set_default(value, field);
        Ok(())
    }

    pub(crate) fn ensure_image_layer_control(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("Layer controls require a video item".into());
        };
        let project = self.project.borrow();
        let item = project
            .video_item(address)
            .ok_or("Layered-image item is no longer available")?;
        let data = self.visual_sources.borrow_mut().layered(item)?;
        let (Data::Layered(layers, _), VideoItemContent::LayeredImage(image)) =
            (&*data, &item.content)
        else {
            return Err("Source is no longer a layered image".into());
        };
        let (index, field) = layer_field(
            control
                .path
                .strip_prefix(PREFIX)
                .ok_or("Invalid layer control")?,
        )?;
        let (indices, _) = layer_indices(&image.layers, layers);
        let row = indices
            .iter()
            .position(|&i| i == index)
            .ok_or("Image layer is no longer available")?;
        let layer = &layers[row];
        let stored = image.layers.get(index);
        let (id, visibility, transform) = layer.values(stored);
        let expected_timeline = match field {
            "visibility" => visibility.id,
            "transform/position" => transform.position.id,
            "transform/anchor" => transform.anchor.id,
            "transform/scale" => transform.scale.id,
            "transform/shear" => transform.shear.id,
            "transform/rotation_degrees" => transform.rotation_degrees.id,
            _ => return Err("Invalid layer control".into()),
        };
        if Some(id) != control.target_id || Some(expected_timeline) != control.timeline_id {
            return Err("Image layers changed; refresh the inspector".into());
        }
        if stored.is_some_and(|v| {
            if field == "visibility" {
                v.visibility.is_some()
            } else {
                v.transform.is_some()
            }
        }) {
            return Ok(());
        }
        drop(project);
        let mut project = self.project.borrow_mut();
        let VideoItemContent::LayeredImage(image) = &mut project
            .video_item_mut(address)
            .expect("validated layered image")
            .content
        else {
            unreachable!("validated source type")
        };
        if index >= image.layers.len() {
            for (source, i) in layers.iter().zip(indices) {
                if i == image.layers.len() {
                    image.layers.push(LayerVisibility {
                        id: source.id,
                        path: source.entry.path.clone(),
                        visibility: None,
                        transform: None,
                    });
                }
            }
        }
        // Unedited fields must continue to follow the source file.
        layer.set_default(&mut image.layers[index], field);
        Ok(())
    }
}
