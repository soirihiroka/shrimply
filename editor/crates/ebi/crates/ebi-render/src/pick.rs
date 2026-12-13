//! Hit-test the same tessellated commands passed to WebGPU.
use crate::{
    Options, Recording, Renderer, Scene,
    draw::{Command, Image, Primitive},
};
use ebi_core::Fraction;
use panko::Vec2;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub kind: &'static str,
    /// Outer to inner container identities, excluding this element.
    pub ancestors: Vec<String>,
    /// Full geometry bounds transformed to source canvas pixels, clockwise.
    pub quad: [[f32; 2]; 4],
}

impl Hit {
    pub(crate) fn bytes(&self) -> usize {
        self.id.len() + self.ancestors.iter().map(String::len).sum::<usize>()
    }
}

#[derive(Debug, PartialEq)]
pub struct RenderedElement {
    pub id: String,
    pub kind: Option<&'static str>,
    pub depth: usize,
    pub quad: [[f32; 2]; 4],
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
                    children: Vec<usize>,
                    bounds: Option<[Vec2; 2]>,
                    quad: Option<[[f32; 2]; 4]>,
                }

                fn visit<'a>(commands: &'a [Command], emit: &mut impl FnMut(&'a Hit)) {
                    for command in commands {
                        match command {
                            Command::Draw(draw) => {
                                if let Some(hit) = draw.hit.as_deref() {
                                    emit(hit);
                                }
                            }
                            Command::Canvas { hit, .. } | Command::Mesh(_, _, hit) => emit(hit),
                            Command::Layer { commands, .. } => visit(commands, emit),
                            Command::Replay(recording) => visit(&recording.commands, emit),
                        }
                    }
                }

                fn flatten(
                    nodes: &[Node<'_>],
                    parent: usize,
                    depth: usize,
                    out: &mut Vec<RenderedElement>,
                ) {
                    for &index in &nodes[parent].children {
                        let node = &nodes[index];
                        out.push(RenderedElement {
                            id: node.id.to_owned(),
                            kind: node.kind,
                            depth,
                            quad: node.quad.unwrap_or_else(|| {
                                let [min, max] = node.bounds.expect("rendered element bounds");
                                [
                                    min.to_array(),
                                    [max.x, min.y],
                                    max.to_array(),
                                    [min.x, max.y],
                                ]
                            }),
                        });
                        flatten(nodes, index, depth + 1, out);
                    }
                }

                let mut nodes = vec![Node::default()];
                let mut indices = HashMap::new();
                visit(&self.commands, &mut |hit| {
                    let mut parent = 0;
                    let points = hit.quad.map(Vec2::from_array);
                    let [min, max] = points
                        .into_iter()
                        .fold([points[0]; 2], |[min, max], point| {
                            [min.min(point), max.max(point)]
                        });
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
                    nodes[parent].kind = Some(hit.kind);
                    nodes[parent].quad.get_or_insert(hit.quad);
                });
                let mut elements = Vec::with_capacity(nodes.len() - 1);
                flatten(&nodes, 0, 0, &mut elements);
                elements.into()
            })
            .clone()
    }
}

fn hit(commands: &[Command], point: Vec2, tolerance: f32) -> Result<Option<&Hit>, String> {
    for command in commands.iter().rev() {
        let candidate = match command {
            Command::Mesh(..) => None,
            Command::Replay(recording) => hit(&recording.commands, point, tolerance)?,
            Command::Canvas { list, hit } => list.depth_at(point).map(|_| hit.as_ref()),
            Command::Layer {
                commands, depth, ..
            } => {
                if *depth {
                    hit_depth(commands, point, tolerance)
                } else {
                    hit(commands, point, tolerance)?
                }
            }
            Command::Draw(draw) => {
                let Some((candidate, _)) = pick_primitive(draw, point, tolerance) else {
                    continue;
                };
                let pixels;
                let image = match &draw.image {
                    Some(Image::Bitmap(image)) => image.as_ref(),
                    Some(Image::Shader(image)) => {
                        pixels = image.pixels()?;
                        pixels.as_ref()
                    }
                    #[cfg(target_arch = "wasm32")]
                    Some(Image::WebVideo { .. }) => return Ok(Some(candidate)),
                    #[cfg(not(target_arch = "wasm32"))]
                    Some(Image::NativeVideo(_)) => return Ok(Some(candidate)),
                    None => return Ok(Some(candidate)),
                };
                let local = draw.geometry.transform.inverse().transform_point2(point);
                draw.geometry
                    .bitmap_pixel(local, [image.width(), image.height()], image.pixels())
                    .is_some_and(|pixel| pixel[3] != 0)
                    .then_some(candidate)
            }
        };
        if candidate.is_some() {
            return Ok(candidate);
        }
    }
    Ok(None)
}

fn hit_depth(commands: &[Command], point: Vec2, tolerance: f32) -> Option<&Hit> {
    let mut nearest = None;
    let mut depth = f32::INFINITY;
    for command in commands.iter().rev() {
        let candidate = match command {
            Command::Draw(draw) => pick_primitive(draw, point, tolerance),
            Command::Canvas { list, hit } => list.depth_at(point).map(|z| (hit.as_ref(), z)),
            _ => None,
        };
        let Some((candidate, z)) = candidate else {
            continue;
        };
        let z = z.clamp(0., 1.);
        if z < depth {
            depth = z;
            nearest = Some(candidate);
        }
    }
    nearest
}

fn pick_primitive(draw: &Primitive, point: Vec2, tolerance: f32) -> Option<(&Hit, f32)> {
    let hit = draw.hit.as_deref()?;
    let local = draw.geometry.visible_local(point)?;
    if let Some((stroke, width)) = &draw.stroke {
        let inverse = draw.geometry.transform.inverse();
        let margin = tolerance
            * inverse
                .matrix2
                .x_axis
                .length()
                .max(inverse.matrix2.y_axis.length());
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
            .map(|z| (hit, z));
    }
    let [x, y, offset] = draw.geometry.depth.unwrap_or_default();
    let hit = (hit, x * local.x + y * local.y + offset);
    let tolerance = if draw.stroke_hit { tolerance } else { 0. };
    draw.geometry
        .mesh_contains(point, local, tolerance)
        .then_some(hit)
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
        if point.iter().any(|value| !value.is_finite()) || !tolerance.is_finite() || tolerance < 0.
        {
            return Err("pick point and nonnegative tolerance must be finite".into());
        }
        if options.width == 0 || options.height == 0 {
            return Err("pick canvas dimensions must be positive".into());
        }
        if point[0] < 0.
            || point[1] < 0.
            || point[0] >= options.width as f32
            || point[1] >= options.height as f32
        {
            return Ok(None);
        }
        let recording = self.record(scene, time, options)?;
        Ok(hit(&recording.commands, Vec2::from_array(point), tolerance)?.cloned())
    }
}
