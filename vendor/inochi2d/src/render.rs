//! Record textured geometry in Ika at destination resolution.
use super::{Puppet, math};
use ika::{
    draw::Mesh,
    gpu::{
        canvas::Canvas,
        scene::{Composite, LayerEffect},
    },
};
use panko::{Affine2, LayerBlendMode, Vec2};
use std::sync::Arc;

pub(super) struct Part {
    z: f32,
    opacity: f32,
    pub mesh: Option<(usize, Arc<Mesh>)>,
}

impl Puppet {
    pub(super) fn parts(&self, pose: &[Vec2]) -> Vec<Part> {
        let states = self.states(pose, true);
        self.nodes
            .iter()
            .zip(&states)
            .map(|(node, state)| {
                let mesh = node
                    .mesh
                    .as_ref()
                    .filter(|_| node.kind.as_ref() == "Part")
                    .map(|mesh| {
                        let vertices = mesh
                            .verts
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .enumerate()
                            .map(|(i, &v)| {
                                let mut point = state.world.transform_point2(
                                    Vec2::from_array(v) - mesh.origin
                                        + state.deform.get(i).copied().unwrap_or_default(),
                                );
                                let mut parent = node.parent;
                                while let Some(j) = parent {
                                    let n = &self.nodes[j];
                                    if n.kind.as_ref() == "MeshGroup" {
                                        point =
                                            math::warp(point, n.mesh.as_ref().unwrap(), &states[j]);
                                    }
                                    parent = n.parent;
                                }
                                point.to_array()
                            })
                            .collect();
                        (
                            node.textures[0],
                            Arc::new(Mesh {
                                vertices,
                                indices: mesh.indices.clone(),
                            }),
                        )
                    });
                Part {
                    mesh,
                    z: state.z,
                    opacity: state.opacity.clamp(0., 1.),
                }
            })
            .collect()
    }

    pub fn draw(
        &self,
        canvas: &Canvas,
        pose: &[Vec2],
        center: Vec2,
        size: Vec2,
        opacity: f32,
    ) -> Result<(), String> {
        let parts = self.parts(pose);
        let scale = (size / self.size).min_element();
        if opacity < 1. {
            canvas.save_layer(opacity)
        } else {
            canvas.save()
        }
        canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::splat(scale),
            0.,
            center - self.center * scale,
        ));
        let result = self.group(canvas, &parts, None);
        canvas.restore();
        result
    }

    fn group(&self, canvas: &Canvas, parts: &[Part], parent: Option<usize>) -> Result<(), String> {
        let mut order: Vec<_> = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                (n.composite == parent
                    && parts[i].opacity > 0.
                    && (parts[i].mesh.is_some() || n.kind.as_ref() == "Composite"))
                    .then_some(i)
            })
            .collect();
        order.sort_by(|&a, &b| parts[b].z.total_cmp(&parts[a].z));
        let draw = |i: usize| {
            if let Some((texture, mesh)) = &parts[i].mesh {
                let uv = self.nodes[i].mesh.as_ref().unwrap().uv.clone();
                canvas.image_mesh(mesh.clone(), uv, &self.textures[*texture], 1.)
            } else {
                Err("Expected an Inochi2D part as mask source".into())
            }
        };
        for i in order {
            let n = &self.nodes[i];
            let effect = blend_effect(&n.blend_mode)?;
            let layer = parts[i].opacity < 1.
                || !matches!(effect, LayerEffect::Normal)
                || !n.masks.is_empty()
                || n.kind.as_ref() == "Composite";
            if layer {
                canvas.save_layer_with(parts[i].opacity, effect)
            }
            let tint = n.tint.unwrap_or([1.; 3]);
            let screen = n.screen.unwrap_or([0.; 3]);
            let color = tint != [1.; 3] || screen != [0.; 3];
            if color {
                let mut rows = [[0.; 5]; 4];
                for c in 0..3 {
                    rows[c][c] = tint[c] * (1. - screen[c]);
                    rows[c][4] = screen[c];
                }
                rows[3][3] = 1.;
                canvas.save_layer_with(
                    1.,
                    LayerEffect::ColorMatrix {
                        rows,
                        linear: false,
                    },
                );
            }
            let mut result = if parts[i].mesh.is_some() {
                draw(i)
            } else {
                self.group(canvas, parts, Some(i))
            };
            if color {
                canvas.restore()
            }
            for invert in [false, true] {
                if result.is_err() {
                    break;
                }
                let mut masks = n
                    .masks
                    .iter()
                    .filter(|m| (m.mode.as_ref() == "DodgeMask") == invert)
                    .peekable();
                if masks.peek().is_none() {
                    continue;
                }
                canvas.mask_layer(false, invert, || {
                    let lower = n.mask_threshold.unwrap_or(0.5);
                    canvas.save_layer_with(
                        1.,
                        LayerEffect::AlphaThreshold {
                            lower,
                            upper: lower + f32::EPSILON,
                        },
                    );
                    result = masks.try_for_each(|mask| draw(mask.source));
                    canvas.restore();
                });
            }
            if layer {
                canvas.restore()
            }
            result?;
        }
        Ok(())
    }
}

pub(super) fn blend_effect(mode: &str) -> Result<LayerEffect, String> {
    Ok(match mode {
        "Normal" | "" => LayerEffect::Normal,
        "ClipToLower" => LayerEffect::Composite {
            operation: Composite::Atop,
            linear: false,
        },
        "LinearDodge" | "Add" => LayerEffect::Add,
        "Multiply" => LayerEffect::Blend(LayerBlendMode::Multiply),
        "Screen" => LayerEffect::Blend(LayerBlendMode::Screen),
        "Overlay" => LayerEffect::Blend(LayerBlendMode::Overlay),
        "ColorDodge" => LayerEffect::Blend(LayerBlendMode::ColorDodge),
        "LinearBurn" => LayerEffect::Blend(LayerBlendMode::LinearBurn),
        "HardLight" => LayerEffect::Blend(LayerBlendMode::HardLight),
        "SoftLight" => LayerEffect::Blend(LayerBlendMode::SoftLight),
        "Difference" => LayerEffect::Blend(LayerBlendMode::Difference),
        "Exclusion" => LayerEffect::Blend(LayerBlendMode::Exclusion),
        other => return Err(format!("Unsupported Inochi2D blend mode {other}")),
    })
}
