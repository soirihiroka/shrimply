use crate::draw::{self, PathMeasure};
use panko::DVec2;
use quick_xml::escape::escape;
use std::fmt::Write;
use usvg::roxmltree::Node;

use super::{NAMESPACE, length, local_property};

pub(super) struct TextPath {
    measure: PathMeasure,
    pub(super) start: f64,
}

impl TextPath {
    pub(super) fn new(node: Node<'_, '_>, font_size: f64) -> Result<Self, String> {
        let href = node
            .attributes()
            .find(|attr| attr.name() == "href")
            .and_then(|attr| attr.value().strip_prefix('#'))
            .ok_or("SVG textPath requires a local path reference")?;
        let source = node
            .document()
            .descendants()
            .find(|element| element.attribute("id") == Some(href))
            .ok_or("SVG textPath references missing geometry")?;
        let name = source.tag_name().name();
        if !source.has_tag_name((NAMESPACE, name))
            || !matches!(
                name,
                "path" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "rect"
            )
        {
            return Err("SVG textPath requires a basic shape or path".into());
        }
        let mut svg = format!(
            "<svg xmlns=\"{NAMESPACE}\" width=\"1\" height=\"1\"><{name} id=\"text-path\" stroke=\"black\""
        );
        for property in [
            "d",
            "points",
            "x",
            "y",
            "x1",
            "y1",
            "x2",
            "y2",
            "cx",
            "cy",
            "r",
            "rx",
            "ry",
            "width",
            "height",
            "transform",
        ] {
            if let Some(value) = local_property(source, property) {
                if value.contains('%') {
                    return Err("SVG textPath source percentage geometry is unsupported".into());
                }
                write!(svg, " {property}=\"{}\"", escape(value)).expect("write path geometry");
            }
        }
        svg.push_str("/></svg>");
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
            .map_err(|error| format!("SVG textPath: {error}"))?;
        let Some(usvg::Node::Path(path)) = tree.node_by_id("text-path") else {
            return Err("SVG textPath has no measurable geometry".into());
        };
        let geometry = draw::transform_path(
            draw::svg::path(path.data()),
            draw::svg::transform(path.abs_transform()),
        );
        let measure = PathMeasure::new(&geometry, 0.05)?;
        let offset = node
            .attribute("startOffset")
            .map(|value| value.trim().parse::<svgtypes::Length>())
            .transpose()
            .map_err(|error| format!("SVG textPath startOffset: {error}"))?
            .unwrap_or_default();
        let start = length(offset, font_size, f64::from(measure.length()))?;
        Ok(Self { measure, start })
    }

    pub(super) fn sample(&self, position: DVec2, advance: f64) -> Option<(DVec2, f64)> {
        let center = advance * 0.5;
        let (point, tangent) = self.measure.sample((position.x + center) as f32)?;
        let [x, y] = point.to_array().map(f64::from);
        let [tx, ty] = tangent.to_array().map(f64::from);
        let tangent = DVec2::new(tx, ty);
        Some((
            DVec2::new(x, y) - tangent * center + tangent.perp() * position.y,
            tangent.to_angle(),
        ))
    }
}
