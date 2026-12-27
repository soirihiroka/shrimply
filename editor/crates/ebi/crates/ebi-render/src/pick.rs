//! Hit-test the same tessellated commands passed to WebGPU.
use crate::{
    Options, Recording, Renderer, Scene,
    draw::{Command, Image, Payload, Primitive},
};
use ebi_core::Fraction;
use panko::Vec2;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub kind: &'static str,
    pub text: Option<Arc<str>>,
    pub opacity: f32,
    /// Outer to inner container identities, excluding this element.
    pub ancestors: Arc<Vec<String>>,
    /// Full geometry bounds transformed to source canvas pixels, clockwise.
    pub quad: [[f32; 2]; 4],
}

impl Hit {
    pub(crate) fn bytes(&self, seen: &mut HashSet<usize>) -> usize {
        let mut bytes = self.id.len();
        if let Some(text) = &self.text
            && seen.insert(text.as_ptr() as usize)
        {
            bytes += text.len();
        }
        if seen.insert(Arc::as_ptr(&self.ancestors) as usize) {
            bytes += std::mem::size_of_val(self.ancestors.as_ref())
                + std::mem::size_of_val(self.ancestors.as_slice())
                + self.ancestors.iter().map(String::len).sum::<usize>();
        }
        bytes
    }
}

#[derive(Debug, PartialEq)]
pub struct RenderedElement {
    pub id: String,
    pub kind: Option<&'static str>,
    pub text: Option<Arc<str>>,
    pub depth: usize,
    parent: Option<usize>,
    pub opacity: Option<f32>,
    /// Unpremultiplied sRGB stops (RGBA and offset) from the painted geometry.
    pub fill: Box<[[f32; 5]]>,
    pub stroke: Box<[[f32; 5]]>,
    pub quad: [[f32; 2]; 4],
}

impl RenderedElement {
    /// Walk from the immediate parent to the root without visiting siblings.
    pub fn ancestors<'a>(&self, tree: &'a [Self]) -> impl Iterator<Item = &'a Self> {
        std::iter::successors(self.parent, move |&i| tree[i].parent).map(move |i| &tree[i])
    }
}

fn marker(
    root: &str,
    transform: panko::Affine2,
    disc: &ika::draw::Disc,
) -> (String, [[f32; 2]; 4]) {
    let center = Vec2::from_array(disc.center);
    let radius = Vec2::splat(disc.radius);
    let bounds = ika::draw::Rect::new(
        (center - radius).to_array().into(),
        (center + radius).to_array().into(),
    );
    let quad = crate::geometry::corners(bounds)
        .map(|p| transform.transform_point2(Vec2::from_array(p)).to_array());
    (format!("{root}/point/{}", disc.index), quad)
}

impl Recording {
    /// Elements submitted for drawing, with each ancestor listed before its children.
    pub fn element_tree(&self) -> Arc<[RenderedElement]> {
        self.element_tree
            .get_or_init(|| {
                #[derive(Default)]
                struct Node<'a> {
                    id: &'a str,
                    kind: Option<&'static str>,
                    text: Option<&'a Arc<str>>,
                    children: Vec<usize>,
                    markers: Option<(panko::Affine2, &'a [ika::draw::Disc])>,
                    bounds: Option<[Vec2; 2]>,
                    quad: Option<[[f32; 2]; 4]>,
                    opacity: Option<f32>,
                    fill: &'a [[f32; 5]],
                    stroke: &'a [[f32; 5]],
                }

                fn flatten(
                    nodes: &[Node<'_>],
                    parent: usize,
                    parent_row: Option<usize>,
                    out: &mut Vec<RenderedElement>,
                ) {
                    let depth = parent_row.map_or(0, |i| out[i].depth + 1);
                    for &index in &nodes[parent].children {
                        let node = &nodes[index];
                        let quad = node.quad.unwrap_or_else(|| {
                            let [min, max] = node.bounds.expect("rendered element bounds");
                            crate::geometry::corners(crate::geometry::rect([
                                min.x, min.y, max.x, max.y,
                            ]))
                        });
                        let row = out.len();
                        out.push(RenderedElement {
                            id: node.id.to_owned(),
                            kind: node.kind,
                            text: None,
                            depth,
                            parent: parent_row,
                            opacity: node.opacity,
                            fill: node.fill.into(),
                            stroke: node.stroke.into(),
                            quad,
                        });
                        if let Some(text) = node.text {
                            out.push(RenderedElement {
                                id: format!("{}/text", node.id),
                                kind: None,
                                text: Some(Arc::clone(text)),
                                depth: depth + 1,
                                parent: Some(row),
                                opacity: node.opacity,
                                fill: node.fill.into(),
                                stroke: node.stroke.into(),
                                quad,
                            });
                        }
                        flatten(nodes, index, Some(row), out);
                        if let Some((transform, discs)) = node.markers {
                            out.extend(discs.iter().map(|disc| {
                                let (id, quad) = marker(node.id, transform, disc);
                                let [r, g, b, a] = disc.color;
                                RenderedElement {
                                    id,
                                    quad,
                                    kind: Some("Circle"),
                                    text: None,
                                    depth: depth + 1,
                                    parent: Some(row),
                                    opacity: None,
                                    fill: Box::new([[r, g, b, a, 0.]]),
                                    stroke: Box::default(),
                                }
                            }));
                        }
                    }
                }

                let mut nodes = vec![Node::default()];
                let mut indices = HashMap::new();
                Command::visit(&self.commands, &|_| true, &mut |cmd| {
                    let hit = match cmd {
                        Command::Draw(draw) => draw.hit.as_deref(),
                        Command::Canvas { hit, .. } | Command::Mesh(_, _, hit) => {
                            Some(hit.as_ref())
                        }
                        _ => None,
                    };
                    let Some(hit) = hit else {
                        return;
                    };
                    let mut parent = 0;
                    let points = hit.quad.map(Vec2::from_array);
                    let [min, max] = points
                        .into_iter()
                        .fold([points[0]; 2], |[lo, hi], p| [lo.min(p), hi.max(p)]);
                    for id in hit.ancestors.iter().chain(std::iter::once(&hit.id)) {
                        parent = *indices.entry((parent, id.as_str())).or_insert_with(|| {
                            let index = nodes.len();
                            nodes[parent].children.push(index);
                            nodes.push(Node {
                                id,
                                ..Default::default()
                            });
                            index
                        });
                        let bounds = nodes[parent].bounds.get_or_insert([min, max]);
                        *bounds = [bounds[0].min(min), bounds[1].max(max)];
                    }
                    let node = &mut nodes[parent];
                    node.opacity = Some(hit.opacity);
                    if let Command::Draw(draw) = cmd {
                        if let Payload::Discs(discs) = &draw.payload {
                            node.markers = Some((draw.geometry.transform, discs));
                            return;
                        }
                        if draw.stroke_hit {
                            node.stroke = &draw.geometry.brush.stops;
                        } else if !matches!(draw.payload, Payload::Image(_) | Payload::Surface(_)) {
                            node.fill = &draw.geometry.brush.stops;
                        }
                    }
                    node.kind = Some(hit.kind);
                    if hit.text.is_some() {
                        node.text = hit.text.as_ref();
                    }
                    node.quad.get_or_insert(hit.quad);
                });
                let mut elements = Vec::with_capacity(nodes.len() - 1);
                flatten(&nodes, 0, None, &mut elements);
                elements.into()
            })
            .clone()
    }
}

fn hit(
    commands: &[Command],
    point: Vec2,
    tolerance: f32,
    depth_test: bool,
) -> Result<Option<Cow<'_, Hit>>, String> {
    let (mut nearest, mut best_z) = (None, f32::INFINITY);
    for command in commands.iter().rev() {
        let candidate = match command {
            Command::Mesh(..) => None,
            Command::Replay(rec) if !depth_test => {
                hit(&rec.commands, point, tolerance, false)?.map(|h| (h, 0.))
            }
            Command::Layer {
                commands, depth, ..
            } if !depth_test => hit(commands, point, tolerance, *depth)?.map(|h| (h, 0.)),
            Command::Transform {
                transform,
                clip,
                commands,
            } if !depth_test => {
                let inv = transform.inverse();
                if inv.is_finite() {
                    let local = inv.transform_point2(point);
                    if clip.as_ref().is_some_and(|c| !c.contains(local)) {
                        None
                    } else {
                        let m = inv.matrix2;
                        let scale = m.x_axis.length().max(m.y_axis.length());
                        hit(commands, local, tolerance * scale, false)?.map(|h| (h, 0.))
                    }
                } else {
                    None
                }
            }
            Command::Canvas { list, hit } => list
                .depth_at(point)
                .map(|z| (Cow::Borrowed(hit.as_ref()), z)),
            Command::Draw(draw) => {
                let Some((candidate, z, local)) = pick_primitive(draw, point, tolerance) else {
                    continue;
                };
                if !depth_test {
                    let pixels;
                    let image = match &draw.payload {
                        Payload::Image(Image::Bitmap(image)) => Some(image.as_ref()),
                        Payload::Image(Image::Shader(image)) => {
                            pixels = image.pixels()?;
                            Some(pixels.as_ref())
                        }
                        _ => None,
                    };
                    if let Some(image) = image
                        && !draw
                            .geometry
                            .bitmap_pixel(local, [image.width(), image.height()], image.pixels())
                            .is_some_and(|pixel| pixel[3] != 0)
                    {
                        continue;
                    }
                }
                Some((candidate, z))
            }
            _ => None,
        };
        if let Some((candidate, z)) = candidate {
            if !depth_test {
                return Ok(Some(candidate));
            }
            let z = z.clamp(0., 1.);
            if z < best_z {
                (best_z, nearest) = (z, Some(candidate));
            }
        }
    }
    Ok(nearest)
}

fn pick_primitive(
    draw: &Primitive,
    point: Vec2,
    tolerance: f32,
) -> Option<(Cow<'_, Hit>, f32, Vec2)> {
    let hit = Cow::Borrowed(draw.hit.as_deref()?);
    let local = draw.geometry.visible_local(point)?;
    if let Payload::Discs(discs) = &draw.payload {
        if !draw.geometry.bounds.contains(local.to_array().into()) {
            return None;
        }
        // Projection omits fully transparent markers. Later discs cover earlier ones.
        let disc = discs
            .iter()
            .rev()
            .find(|d| local.distance_squared(Vec2::from_array(d.center)) <= d.radius * d.radius)?;
        let (id, quad) = marker(&hit.id, draw.geometry.transform, disc);
        let mut ancestors = hit.ancestors.clone();
        Arc::make_mut(&mut ancestors).push(hit.id.clone());
        return Some((
            Cow::Owned(Hit {
                id,
                kind: "Circle",
                text: None,
                opacity: hit.opacity,
                ancestors,
                quad,
            }),
            0.,
            local,
        ));
    }
    if let Payload::Stroke(stroke, width) = &draw.payload {
        let inv = draw.geometry.transform.inverse().matrix2;
        let margin = tolerance * inv.x_axis.length().max(inv.y_axis.length());
        if !draw
            .geometry
            .bounds
            .inflate(margin, margin)
            .contains(local.to_array().into())
        {
            return None;
        }
        return stroke
            .depth_at(local, width * 0.5 + margin)
            .map(|z| (hit, z, local));
    }
    let [x, y, offset] = draw.geometry.depth.unwrap_or_default();
    let tolerance = if draw.stroke_hit { tolerance } else { 0. };
    draw.geometry
        .mesh_contains(point, local, tolerance)
        .then_some((hit, x * local.x + y * local.y + offset, local))
}

impl Renderer {
    /// Source-canvas pixels, using the same shared recording cache as render.
    pub fn pick(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        point: [f32; 2],
        tolerance: f32,
    ) -> Result<Option<Hit>, String> {
        let recording = self.record(scene, time, options)?;
        recording.pick(point, tolerance)
    }
}

impl Recording {
    /// Hit-test the presented sample without evaluating or recording the scene again.
    pub fn pick(&self, point: [f32; 2], tolerance: f32) -> Result<Option<Hit>, String> {
        if point.iter().any(|v| !v.is_finite()) || !tolerance.is_finite() || tolerance < 0. {
            return Err("pick point and nonnegative tolerance must be finite".into());
        }
        if self.width == 0 || self.height == 0 {
            return Err("pick canvas dimensions must be positive".into());
        }
        if point[0] < 0.
            || point[1] < 0.
            || point[0] >= self.width as f32
            || point[1] >= self.height as f32
        {
            return Ok(None);
        }
        hit(&self.commands, Vec2::from_array(point), tolerance, false)
            .map(|hit| hit.map(Cow::into_owned))
    }
}
