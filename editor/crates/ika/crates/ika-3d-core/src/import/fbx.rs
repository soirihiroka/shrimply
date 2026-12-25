//! Direct FBX importer powered by `ufbx` (Adobe Mixamo, Maya, Blender, MotionBuilder).
//! Natively normalizes cm->m, Y-up->Z-up, PreRotation, geometric transforms, cluster skinning,
//! blendshape morph targets, and skinless Mixamo animation clips into Z-up meters.

use std::collections::HashMap;
use std::sync::Arc;

use panko::{Color, Mat4, Quat, Vec2, Vec3, Vec4};

use crate::Ika3dError;
use crate::asset::{
    AlphaMode, Material3d, Mesh3d, MorphTarget, Node3d, Primitive3d, SceneAsset, Texture3d,
    TextureRef,
};
use crate::import::{ImportOptions, ResourceResolver};
use crate::math::{Transform3d, compute_smooth_normals, compute_vertex_tangents};
use crate::retarget::{auto_detect_humanoid, guess_humanoid_bone};
use crate::skeleton::{
    AnimationClip, Bone, BoneTrack, KeyframeTrack, MorphTrack, Skeleton, Skin, TrackInterpolation,
};

fn ufbx_vec3(v: ufbx::Vec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

fn ufbx_quat(q: ufbx::Quat) -> Quat {
    Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32).normalize_or_identity()
}

fn ufbx_transform(t: ufbx::Transform) -> Transform3d {
    Transform3d {
        translation: ufbx_vec3(t.translation),
        rotation: ufbx_quat(t.rotation),
        scale: ufbx_vec3(t.scale),
    }
}

fn ufbx_mat4(m: ufbx::Matrix) -> Mat4 {
    Mat4::from_cols(
        Vec4::new(m.m00 as f32, m.m10 as f32, m.m20 as f32, 0.0),
        Vec4::new(m.m01 as f32, m.m11 as f32, m.m21 as f32, 0.0),
        Vec4::new(m.m02 as f32, m.m12 as f32, m.m22 as f32, 0.0),
        Vec4::new(m.m03 as f32, m.m13 as f32, m.m23 as f32, 1.0),
    )
}

pub fn load_fbx_bytes(
    bytes: &[u8],
    name: &str,
    options: ImportOptions,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<SceneAsset, Ika3dError> {
    let opts = ufbx::LoadOpts {
        target_axes: ufbx::CoordinateAxes::right_handed_z_up(),
        target_unit_meters: (1.0 / options.unit_scale.max(1e-6)) as f64,
        space_conversion: ufbx::SpaceConversion::ModifyGeometry,
        ..Default::default()
    };
    let scene = ufbx::load_memory(bytes, opts)
        .map_err(|e| Ika3dError::new(format!("FBX load `{name}`: {}", e.description)))?;

    // Map ufbx node element_id -> our contiguous node index.
    let mut id_to_node = HashMap::<u32, usize>::new();
    let mut raw_nodes = Vec::with_capacity(scene.nodes.len());
    for node in &scene.nodes {
        if node.is_root {
            continue;
        }
        let idx = raw_nodes.len();
        id_to_node.insert(node.element.element_id, idx);
        raw_nodes.push(node);
    }

    // Load textures & materials.
    let mut textures = Vec::<Texture3d>::new();
    let mut tex_by_id = HashMap::<u32, usize>::new();
    for tex in &scene.textures {
        let bytes_opt = if !tex.content.is_empty() {
            Some(tex.content.to_vec())
        } else if let Some(resolver) = resolve_sidecar {
            let rel = if !tex.relative_filename.is_empty() {
                tex.relative_filename.as_ref()
            } else {
                tex.filename.as_ref()
            };
            resolver(rel).ok()
        } else {
            None
        };
        if let Some(raw) = bytes_opt
            && let Ok(img) = image::load_from_memory(&raw)
        {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            let idx = textures.len();
            textures.push(Texture3d {
                name: tex.element.name.as_ref().into(),
                width,
                height,
                srgb: true,
                rgba8: Arc::from(rgba.into_raw()),
            });
            tex_by_id.insert(tex.element.element_id, idx);
        }
    }

    let mut materials = Vec::<Material3d>::new();
    let mut mat_by_id = HashMap::<u32, usize>::new();
    for mat in &scene.materials {
        let idx = materials.len();
        let base_rgb = mat.pbr.base_color.value_vec4;
        let opacity = if mat.pbr.opacity.has_value {
            mat.pbr.opacity.value_vec4.x as f32
        } else if mat.fbx.transparency_factor.has_value {
            1.0 - mat.fbx.transparency_factor.value_vec4.x as f32
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let base_tex = mat
            .pbr
            .base_color
            .texture
            .as_ref()
            .and_then(|t| tex_by_id.get(&t.element.element_id).copied())
            .or_else(|| {
                mat.fbx
                    .diffuse_color
                    .texture
                    .as_ref()
                    .and_then(|t| tex_by_id.get(&t.element.element_id).copied())
            })
            .map(TextureRef::simple);
        let normal_tex = mat
            .pbr
            .normal_map
            .texture
            .as_ref()
            .and_then(|t| tex_by_id.get(&t.element.element_id).copied())
            .map(|ti| {
                if let Some(t) = textures.get_mut(ti) {
                    t.srgb = false;
                }
                TextureRef::simple(ti)
            });
        let metallic = if mat.pbr.metalness.has_value {
            mat.pbr.metalness.value_vec4.x as f32
        } else {
            0.0
        };
        let roughness = if mat.pbr.roughness.has_value {
            mat.pbr.roughness.value_vec4.x as f32
        } else {
            0.5
        };
        materials.push(Material3d {
            name: mat.element.name.as_ref().into(),
            base_color: Color::new(
                base_rgb.x as f32,
                base_rgb.y as f32,
                base_rgb.z as f32,
                opacity,
            ),
            metallic: metallic.clamp(0.0, 1.0),
            roughness: roughness.clamp(0.04, 1.0),
            alpha_mode: if opacity < 0.999 {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            base_color_texture: base_tex,
            normal_texture: normal_tex,
            ..Material3d::default()
        });
        mat_by_id.insert(mat.element.element_id, idx);
    }

    // Build nodes + skeleton in topological order.
    let mut children_map: Vec<Vec<usize>> = vec![Vec::new(); raw_nodes.len()];
    let mut parents: Vec<Option<usize>> = vec![None; raw_nodes.len()];
    for (idx, node) in raw_nodes.iter().enumerate() {
        if let Some(p) = node.parent.as_ref()
            && let Some(&pi) = id_to_node.get(&p.element.element_id)
        {
            parents[idx] = Some(pi);
            children_map[pi].push(idx);
        }
    }

    // Convert meshes, skins, and morph targets attached to nodes.
    let mut meshes = Vec::<Mesh3d>::new();
    let mut skins = Vec::<Skin>::new();
    let mut node_mesh: Vec<Option<usize>> = vec![None; raw_nodes.len()];
    let mut node_skin: Vec<Option<usize>> = vec![None; raw_nodes.len()];

    // Build skeleton from all non-root nodes so both skinned meshes and skinless Mixamo
    // animation clips share a complete Z-up bone hierarchy.
    let raw_bones: Vec<Bone> = raw_nodes
        .iter()
        .enumerate()
        .map(|(i, n)| Bone {
            name: n.element.name.as_ref().into(),
            parent: parents[i],
            rest_local: ufbx_transform(n.local_transform),
            rest_model: Mat4::IDENTITY,
            length: 0.0,
            humanoid: None,
        })
        .collect();
    let humanoid = options
        .auto_humanoid
        .then(|| auto_detect_humanoid(0, &raw_bones))
        .flatten();
    let skeleton = Skeleton::build(name, raw_bones, humanoid.as_ref());

    for (node_idx, node) in raw_nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.as_ref() else {
            continue;
        };
        let skin_deformer = mesh.skin_deformers.first();
        let skin_idx = skin_deformer.map(|deformer| {
            let mut joints = Vec::with_capacity(deformer.clusters.len());
            let mut ibms = Vec::with_capacity(deformer.clusters.len());
            for cluster in &deformer.clusters {
                let bone = cluster
                    .bone_node
                    .as_ref()
                    .and_then(|b| id_to_node.get(&b.element.element_id).copied())
                    .unwrap_or(0);
                joints.push(bone);
                ibms.push(ufbx_mat4(cluster.geometry_to_bone));
            }
            let idx = skins.len();
            skins.push(Skin {
                name: deformer.element.name.as_ref().into(),
                skeleton: 0,
                joints: joints.into_boxed_slice(),
                inverse_bind_matrices: ibms.into_boxed_slice(),
            });
            idx
        });

        let prim = convert_fbx_mesh(mesh, skin_deformer.map(|s| s.as_ref()), &mat_by_id)?;
        let m_idx = meshes.len();
        meshes.push(Mesh3d {
            name: mesh.element.name.as_ref().into(),
            primitives: vec![prim].into_boxed_slice(),
            default_morph_weights: Box::new([]),
        });
        node_mesh[node_idx] = Some(m_idx);
        node_skin[node_idx] = skin_idx;
    }

    let nodes: Vec<Node3d> = raw_nodes
        .iter()
        .enumerate()
        .map(|(i, n)| Node3d {
            name: n.element.name.as_ref().into(),
            parent: parents[i],
            children: children_map[i].clone().into_boxed_slice(),
            rest: ufbx_transform(n.local_transform),
            mesh: node_mesh[i],
            skin: node_skin[i],
        })
        .collect();
    let root_nodes: Vec<usize> = (0..nodes.len())
        .filter(|&i| nodes[i].parent.is_none())
        .collect();

    // Sample each FBX AnimStack cleanly via `ufbx` (handles PreRotation, Euler orders,
    // animation layers, and Mixamo 30/60fps mocap seamlessly!).
    let mut clips = Vec::new();
    for stack in &scene.anim_stacks {
        let t_begin = stack.time_begin;
        let t_end = stack.time_end;
        let duration = (t_end - t_begin).max(0.0) as f32;
        let fps = if scene.settings.frames_per_second > 1.0 {
            scene.settings.frames_per_second
        } else {
            30.0
        };
        let frame_count = ((duration as f64 * fps).ceil() as usize).max(1) + 1;
        let times: Box<[f32]> = (0..frame_count)
            .map(|f| {
                if frame_count <= 1 {
                    0.0
                } else {
                    (f as f32 / (frame_count - 1) as f32) * duration
                }
            })
            .collect();

        let mut bone_tracks = Vec::new();
        for (node_idx, node) in raw_nodes.iter().enumerate() {
            let mut ts = Vec::with_capacity(frame_count);
            let mut rs = Vec::with_capacity(frame_count);
            let mut ss = Vec::with_capacity(frame_count);
            for &rel_t in &times {
                let sample_t = t_begin + rel_t as f64;
                let tr = ufbx_transform(node.evaluate_transform(&stack.anim, sample_t));
                ts.push(tr.translation);
                rs.push(tr.rotation);
                ss.push(tr.scale);
            }
            let bone_name: Box<str> = node.element.name.as_ref().into();
            let slot = skeleton
                .bones
                .get(node_idx)
                .and_then(|b| b.humanoid)
                .or_else(|| guess_humanoid_bone(&bone_name));
            bone_tracks.push(BoneTrack {
                bone_name,
                bone_index: Some(node_idx),
                humanoid: slot,
                translation: Some(KeyframeTrack {
                    times: times.clone(),
                    values: ts.into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                }),
                rotation: Some(KeyframeTrack {
                    times: times.clone(),
                    values: rs.into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                }),
                scale: Some(KeyframeTrack {
                    times: times.clone(),
                    values: ss.into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                }),
            });
        }

        // Sample blendshape channels if present.
        let mut morph_tracks = Vec::new();
        for channel in &scene.blend_channels {
            let mut vals = Vec::with_capacity(frame_count);
            for &rel_t in &times {
                let w = channel.evaluate_blend_weight(&stack.anim, t_begin + rel_t as f64) as f32;
                vals.push(w);
            }
            morph_tracks.push(MorphTrack {
                target_name: channel.element.name.as_ref().into(),
                weights: KeyframeTrack {
                    times: times.clone(),
                    values: vals.into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                },
            });
        }

        clips.push(AnimationClip {
            name: stack.element.name.as_ref().into(),
            duration,
            bone_tracks: bone_tracks.into_boxed_slice(),
            morph_tracks: morph_tracks.into_boxed_slice(),
        });
    }

    let skeletons = if skeleton.bones.is_empty() {
        Box::new([])
    } else {
        vec![skeleton].into_boxed_slice()
    };

    Ok(SceneAsset {
        name: name.into(),
        nodes: nodes.into_boxed_slice(),
        root_nodes: root_nodes.into_boxed_slice(),
        meshes: meshes.into_boxed_slice(),
        materials: materials.into_boxed_slice(),
        textures: textures.into_boxed_slice(),
        skeletons,
        skins: skins.into_boxed_slice(),
        clips: clips.into_boxed_slice(),
        humanoid,
        spring_chains: Box::new([]),
    })
}

fn convert_fbx_mesh(
    mesh: &ufbx::Mesh,
    skin: Option<&ufbx::SkinDeformer>,
    mat_by_id: &HashMap<u32, usize>,
) -> Result<Primitive3d, Ika3dError> {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uv0 = Vec::new();
    let mut joints = Vec::new();
    let mut weights = Vec::new();
    let mut indices = Vec::new();
    let mut orig_vertex_ids = Vec::<usize>::new();

    let has_normals = mesh.vertex_normal.exists;
    let has_uv = mesh.vertex_uv.exists;
    let mut tri_buf = vec![0u32; mesh.max_face_triangles * 3];

    for face in &mesh.faces {
        let num_tris = mesh.triangulate_face(&mut tri_buf, *face);
        for &corner_idx in &tri_buf[..(num_tris as usize) * 3] {
            let ci = corner_idx as usize;
            let vert_id = mesh.vertex_indices[ci] as usize;
            let out_idx = positions.len() as u32;
            positions.push(ufbx_vec3(mesh.vertex_position[ci]));
            orig_vertex_ids.push(vert_id);
            if has_normals {
                normals.push(ufbx_vec3(mesh.vertex_normal[ci]).normalize_or_zero());
            }
            if has_uv {
                let uv = mesh.vertex_uv[ci];
                uv0.push(Vec2::new(uv.x as f32, 1.0 - uv.y as f32));
            }
            if let Some(sk) = skin {
                let sv = sk.vertices[vert_id];
                let start = sv.weight_begin as usize;
                let count = sv.num_weights as usize;
                let mut pairs: Vec<(u16, f32)> = (start..start + count)
                    .map(|wi| {
                        let w = sk.weights[wi];
                        (w.cluster_index as u16, w.weight as f32)
                    })
                    .collect();
                pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
                pairs.truncate(4);
                let mut j = [0u16; 4];
                let mut w = [0.0f32; 4];
                let sum: f32 = pairs.iter().map(|p| p.1).sum();
                let inv = if sum > 1e-6 { sum.recip() } else { 1.0 };
                for (lane, (ji, wi)) in pairs.into_iter().enumerate() {
                    j[lane] = ji;
                    w[lane] = wi * inv;
                }
                joints.push(j);
                weights.push(w);
            }
            indices.push(out_idx);
        }
    }

    if !has_normals {
        normals = compute_smooth_normals(&positions, &indices);
    }
    let tangents = compute_vertex_tangents(&positions, &normals, &uv0, &indices);

    // Extract blendshape morph targets mapped onto our triangulated vertices.
    let mut morph_targets = Vec::new();
    for deformer in &mesh.blend_deformers {
        for channel in &deformer.channels {
            let Some(shape) = channel.target_shape.as_ref() else {
                continue;
            };
            let mut per_ctrl = vec![Vec3::ZERO; mesh.num_vertices];
            for (&vi, &offset) in shape.offset_vertices.iter().zip(&shape.position_offsets) {
                if (vi as usize) < per_ctrl.len() {
                    per_ctrl[vi as usize] = ufbx_vec3(offset);
                }
            }
            let position_deltas: Box<[Vec3]> = orig_vertex_ids
                .iter()
                .map(|&vid| per_ctrl.get(vid).copied().unwrap_or(Vec3::ZERO))
                .collect();
            morph_targets.push(MorphTarget {
                name: channel.element.name.as_ref().into(),
                position_deltas,
                normal_deltas: Box::new([]),
                tangent_deltas: Box::new([]),
            });
        }
    }

    let material = mesh
        .materials
        .first()
        .and_then(|m| mat_by_id.get(&m.element.element_id).copied());

    Ok(Primitive3d {
        positions: positions.into_boxed_slice(),
        normals: normals.into_boxed_slice(),
        tangents: tangents.into_boxed_slice(),
        uv0: uv0.into_boxed_slice(),
        uv1: Box::new([]),
        colors: Box::new([]),
        joints: joints.into_boxed_slice(),
        weights: weights.into_boxed_slice(),
        indices: indices.into_boxed_slice(),
        morph_targets: morph_targets.into_boxed_slice(),
        material,
    })
}
