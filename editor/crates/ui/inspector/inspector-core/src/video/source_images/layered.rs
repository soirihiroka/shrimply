use super::*;
const PREFIX: &str = "/content/layers/";

fn normalized(item: &VideoItem, layers: &[Layer]) -> Vec<LayerVisibility> {
    let VideoItemContent::LayeredImage(image) = &item.content else {
        unreachable!("layered image controls")
    };
    let mut values = image.layers.clone();
    for layer in layers {
        if let Some(stored) = values
            .iter_mut()
            .find(|value| value.path == layer.entry.path)
        {
            if stored.visibility.is_none() {
                stored.visibility = layer.default.visibility.clone();
            }
            if stored.transform.is_none() {
                stored.transform = layer.default.transform.clone();
            }
        } else {
            values.push(layer.default.clone());
        }
    }
    values
}

pub(super) fn controls(
    item: &VideoItem,
    layers: &[Layer],
    runtime: InspectorRuntime,
) -> Vec<InspectorControl> {
    let values = normalized(item, layers);
    let mut controls = Vec::new();
    for (row, layer) in layers.iter().enumerate() {
        let (index, value) = values
            .iter()
            .enumerate()
            .find(|(_, value)| value.path == layer.entry.path)
            .expect("normalized image layer");
        let visibility = value.visibility.as_ref().expect("layer visibility default");
        let transform = value.transform.as_ref().expect("layer transform default");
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
                .target(value.id)
                .timeline_commits("visual-bool-keyframes", "visual-bool-expression")
                .tree(crate::ControlTree {
                    depth: layer.entry.depth,
                    key: format!("layer:{}", layer.entry.path),
                    has_children: true,
                    default_expanded: has_child_layers,
                }),
        );
        let transform_depth = if has_child_layers {
            controls.push(
                InspectorControl::new(ControlKind::ReadOnly, "", "Transform")
                    .read_only()
                    .tree(crate::ControlTree {
                        depth: layer.entry.depth + 1,
                        key: format!("layer-transform:{}", layer.entry.path),
                        has_children: true,
                        default_expanded: false,
                    }),
            );
            layer.entry.depth + 2
        } else {
            layer.entry.depth + 1
        };
        let section = crate::present::transform_section(
            format!("{PREFIX}{index}/transform"),
            transform,
            runtime,
            Some(value.id),
        );
        for control in section.controls {
            controls.push(control.tree(crate::ControlTree {
                depth: transform_depth,
                key: String::new(),
                has_children: false,
                default_expanded: false,
            }));
        }
    }
    if values.iter().any(|value| {
        (value.visibility.is_some() || value.transform.is_some())
            && !layers.iter().any(|layer| layer.entry.path == value.path)
    }) {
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

pub(super) fn ensure(
    controller: &InspectorController,
    target: &InspectorTarget,
    control: &InspectorControl,
) -> Result<(), String> {
    let InspectorTarget::Item(address) = target else {
        return Err("Layer controls require a video item".into());
    };
    let project = controller.project.borrow();
    let item = project
        .video_item(address)
        .ok_or("Layered-image item is no longer available")?;
    let data = controller.visual_sources.borrow_mut().layered(item)?;
    let Data::Layered(layers, _, _) = &*data else {
        return Err("Source is no longer a layered image".into());
    };
    let values = normalized(item, layers);
    let (index, field) = control
        .path
        .strip_prefix(PREFIX)
        .and_then(|path| path.split_once('/'))
        .ok_or("Invalid layer control")?;
    let layer = values
        .get(index.parse::<usize>().map_err(|_| "Invalid layer index")?)
        .ok_or("Image layer is no longer available")?;
    let expected_timeline = match field {
        "visibility" => layer.visibility.as_ref().map(|value| value.id),
        "transform/position" => layer.transform.as_ref().map(|t| t.position.id),
        "transform/anchor" => layer.transform.as_ref().map(|t| t.anchor.id),
        "transform/scale" => layer.transform.as_ref().map(|t| t.scale.id),
        "transform/shear" => layer.transform.as_ref().map(|t| t.shear.id),
        "transform/rotation_degrees" => layer.transform.as_ref().map(|t| t.rotation_degrees.id),
        _ => None,
    };
    if expected_timeline.is_none()
        || !layers.iter().any(|source| source.entry.path == layer.path)
        || Some(layer.id) != control.target_id
        || expected_timeline != control.timeline_id
    {
        return Err("Image layers changed; refresh the inspector".into());
    }
    drop(project);
    let mut project = controller.project.borrow_mut();
    let VideoItemContent::LayeredImage(image) = &mut project
        .video_item_mut(address)
        .expect("validated layered image")
        .content
    else {
        unreachable!("validated source type")
    };
    image.layers = values;
    Ok(())
}
