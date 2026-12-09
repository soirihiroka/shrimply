//! Retained scene and UI layout in logical coordinates.

pub mod flow;
pub mod graph;
pub mod scroll;
pub mod tree;

use taffy::{Rect, prelude::*};

struct Item {
    position: [f64; 2],
    size: [f64; 2],
}

struct Flow {
    size: [f64; 2],
    items: Vec<Item>,
}

/// Compute flat flex layout without rounding. Each child result uses input order.
fn flex(
    style: Style,
    children: impl ExactSizeIterator<Item = Result<Style, String>>,
    available: Size<AvailableSpace>,
) -> Result<Flow, String> {
    let mut tree: TaffyTree<()> = TaffyTree::with_capacity(children.len() + 1);
    tree.disable_rounding();
    let nodes = children
        .map(|child| tree.new_leaf(child?).map_err(|error| error.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let root = tree
        .new_with_children(style, &nodes)
        .map_err(|error| error.to_string())?;
    tree.compute_layout(root, available)
        .map_err(|error| error.to_string())?;
    let root = tree.layout(root).map_err(|error| error.to_string())?;
    let size = [f64::from(root.size.width), f64::from(root.size.height)];
    let items = nodes
        .into_iter()
        .map(|node| {
            let layout = tree.layout(node).map_err(|error| error.to_string())?;
            let position = [f64::from(layout.location.x), f64::from(layout.location.y)];
            let size = [f64::from(layout.size.width), f64::from(layout.size.height)];
            if position.iter().chain(size.iter()).any(|v| !v.is_finite()) {
                return Err("Taffy layout overflow".into());
            }
            Ok(Item { position, size })
        })
        .collect::<Result<_, String>>()?;
    Ok(Flow { size, items })
}
