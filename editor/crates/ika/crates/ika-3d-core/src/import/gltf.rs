//! Full glTF 2.0 / GLB + VRM 0.x/1.0 importer preserving scene hierarchy,
//! indexed PBR meshes, skins (JOINTS_0/WEIGHTS_0/IBM), morph targets, animations,
//! VRM humanoid mapping & spring bones, converted cleanly to Z-up right-handed meters.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use base64::Engine as _;

use gltf::animation::Interpolation as GltfInterp;
use gltf::animation::util::ReadOutputs;
use gltf::material::AlphaMode as GltfAlpha;
use gltf::mesh::Mode as GltfMode;
use gltf::texture::{MagFilter, WrappingMode};
use panko::{Color, Mat4, Quat, Vec2, Vec3, Vec4};

use crate::Ika3dError;
use crate::asset::{
    AlphaMode, Material3d, Mesh3d, MorphTarget, Node3d, Primitive3d, SceneAsset, Texture3d,
    TextureRef, WrapMode,
};
use crate::import::{ImportOptions, ResourceResolver};
use crate::math::{
    Transform3d, compute_smooth_normals, compute_vertex_tangents, yup_to_zup_basis_mat4,
    yup_to_zup_local_quat, yup_to_zup_quat_raw, yup_to_zup_scale, yup_to_zup_vec3,
};
use crate::retarget::{auto_detect_humanoid, guess_humanoid_bone, map_vrm_bone_name};
use crate::skeleton::{
    AnimationClip, Bone, BoneTrack, HumanoidBone, HumanoidProfile, KeyframeTrack, MorphTrack,
    Skeleton, Skin, SpringBoneChain, TrackInterpolation,
};

pub fn load_gltf_bytes(
    bytes: &[u8],
    name: &str,
    options: ImportOptions,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<SceneAsset, Ika3dError> {
    let gltf_doc =
        gltf::Gltf::from_slice(bytes).map_err(|e| Ika3dError::new(format!("glTF parse: {e}")))?;
    let buffers = load_buffers(&gltf_doc, resolve_sidecar)?;
    let scale = options.unit_scale;
    let materials: Vec<Material3d> = gltf_doc
        .materials()
        .map(|mat| convert_material(&mat))
        .collect();
    let mut linear_tex = HashSet::<usize>::new();
    for mat in &materials {
        if let Some(t) = mat.normal_texture {
            linear_tex.insert(t.texture);
        }
        if let Some(t) = mat.metallic_roughness_texture {
            linear_tex.insert(t.texture);
        }
    }
    let textures = load_textures(&gltf_doc, &buffers, &linear_tex, resolve_sidecar)?;

    // Build node list in Z-up meters.
    let node_count = gltf_doc.nodes().len();
    let mut parents: Vec<Option<usize>> = vec![None; node_count];
    let mut children_lists: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    for node in gltf_doc.nodes() {
        let p = node.index();
        for child in node.children() {
            parents[child.index()] = Some(p);
            children_lists[p].push(child.index());
        }
    }

    let nodes: Vec<Node3d> = gltf_doc
        .nodes()
        .map(|node| {
            let (t, r, s) = node.transform().decomposed();
            let rest = Transform3d::new(
                Vec3::from_array(t),
                Quat::from_array(r),
                Vec3::from_array(s),
            )
            .from_yup_scaled(scale);
            Node3d {
                name: node
                    .name()
                    .map(Box::<str>::from)
                    .unwrap_or_else(|| format!("node_{}", node.index()).into()),
                parent: parents[node.index()],
                children: children_lists[node.index()].clone().into_boxed_slice(),
                rest,
                mesh: node.mesh().map(|m| m.index()),
                skin: node.skin().map(|s| s.index()),
            }
        })
        .collect();

    let root_nodes: Vec<usize> = gltf_doc
        .default_scene()
        .or_else(|| gltf_doc.scenes().next())
        .map(|scene| scene.nodes().map(|n| n.index()).collect())
        .unwrap_or_else(|| {
            (0..nodes.len())
                .filter(|&i| nodes[i].parent.is_none())
                .collect()
        });

    // Convert meshes with full skinning + morph targets.
    let mut meshes = Vec::with_capacity(gltf_doc.meshes().len());
    for mesh in gltf_doc.meshes() {
        let target_names = parse_mesh_target_names(&mesh);
        let mut primitives = Vec::new();
        for prim in mesh.primitives() {
            primitives.push(convert_primitive(&prim, &buffers, &target_names, scale)?);
        }
        let default_weights = mesh
            .weights()
            .map(|w| w.to_vec().into_boxed_slice())
            .unwrap_or_default();
        meshes.push(Mesh3d {
            name: mesh
                .name()
                .map(Box::<str>::from)
                .unwrap_or_else(|| format!("mesh_{}", mesh.index()).into()),
            primitives: primitives.into_boxed_slice(),
            default_morph_weights: default_weights,
        });
    }

    // Build unified skeleton from all scene nodes when skins or animations exist.
    let has_rig = gltf_doc.skins().len() > 0 || gltf_doc.animations().len() > 0;
    let mut skeletons = Vec::new();
    let mut skins = Vec::new();
    let mut node_to_bone: HashMap<usize, usize> = HashMap::new();
    let mut humanoid: Option<HumanoidProfile> = None;
    let mut spring_chains = Vec::new();

    if has_rig && !nodes.is_empty() {
        // Topological order (parents before children).
        let order = topological_node_order(&nodes, &root_nodes);
        for (bone_idx, &node_idx) in order.iter().enumerate() {
            node_to_bone.insert(node_idx, bone_idx);
        }

        let vrm_exts = gltf_doc
            .as_json()
            .extensions
            .as_ref()
            .and_then(|e| serde_json::to_value(e).ok());
        let vrm_humanoid = vrm_exts
            .as_ref()
            .and_then(|exts| parse_vrm_humanoid(exts, &node_to_bone));

        let raw_bones: Vec<Bone> = order
            .iter()
            .map(|&node_idx| {
                let n = &nodes[node_idx];
                let parent = n.parent.and_then(|p| node_to_bone.get(&p).copied());
                Bone {
                    name: n.name.clone(),
                    parent,
                    rest_local: n.rest,
                    rest_model: Mat4::IDENTITY,
                    length: 0.0,
                    humanoid: None,
                }
            })
            .collect();

        let profile = vrm_humanoid.or_else(|| {
            options
                .auto_humanoid
                .then(|| auto_detect_humanoid(0, &raw_bones))
                .flatten()
        });
        let skeleton = Skeleton::build(name, raw_bones, profile.as_ref());
        spring_chains = vrm_exts
            .as_ref()
            .map(|exts| parse_vrm_spring_bones(exts, &node_to_bone))
            .unwrap_or_default();
        humanoid = profile;

        for skin in gltf_doc.skins() {
            let reader = skin.reader(|buf| buffers.get(buf.index()).map(Vec::as_slice));
            let joints: Vec<usize> = skin
                .joints()
                .map(|j| node_to_bone.get(&j.index()).copied().unwrap_or(0))
                .collect();
            let raw_ibms: Vec<Mat4> = reader
                .read_inverse_bind_matrices()
                .map(|iter| iter.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
            let inverse_bind_matrices: Vec<Mat4> = raw_ibms
                .into_iter()
                .map(|m| {
                    let mut zup = yup_to_zup_basis_mat4(m);
                    zup.w_axis.x *= scale;
                    zup.w_axis.y *= scale;
                    zup.w_axis.z *= scale;
                    zup
                })
                .collect();
            skins.push(Skin {
                name: skin
                    .name()
                    .map(Box::<str>::from)
                    .unwrap_or_else(|| format!("skin_{}", skin.index()).into()),
                skeleton: 0,
                joints: joints.into_boxed_slice(),
                inverse_bind_matrices: inverse_bind_matrices.into_boxed_slice(),
            });
        }
        skeletons.push(skeleton);
    }

    // Parse animation clips (TRS + morph weights, converted to Z-up meters).
    let mut clips = Vec::new();
    for anim in gltf_doc.animations() {
        let mut bone_tracks: BTreeMap<usize, BoneTrack> = BTreeMap::new();
        let mut morph_tracks: Vec<MorphTrack> = Vec::new();
        let mut duration = 0.0f32;

        for channel in anim.channels() {
            let target = channel.target();
            let node = target.node();
            let node_idx = node.index();
            let reader = channel.reader(|buf| buffers.get(buf.index()).map(Vec::as_slice));
            let Some(times_iter) = reader.read_inputs() else {
                continue;
            };
            let times: Box<[f32]> = times_iter.collect();
            if let Some(&last) = times.last() {
                duration = duration.max(last);
            }
            let interp = match channel.sampler().interpolation() {
                GltfInterp::Step => TrackInterpolation::Step,
                GltfInterp::Linear => TrackInterpolation::Linear,
                GltfInterp::CubicSpline => TrackInterpolation::CubicSpline,
            };
            let Some(outputs) = reader.read_outputs() else {
                continue;
            };

            let bone_idx = node_to_bone.get(&node_idx).copied();
            let bone_name = nodes[node_idx].name.clone();
            let humanoid_slot = bone_idx
                .and_then(|bi| skeletons.first().and_then(|s| s.bones.get(bi)))
                .and_then(|b| b.humanoid)
                .or_else(|| guess_humanoid_bone(&bone_name));

            let make_track = || BoneTrack {
                bone_name: bone_name.clone(),
                bone_index: bone_idx,
                humanoid: humanoid_slot,
                translation: None,
                rotation: None,
                scale: None,
            };
            match outputs {
                ReadOutputs::Translations(vals) => {
                    let values: Box<[Vec3]> = vals
                        .map(|v| yup_to_zup_vec3(Vec3::from_array(v)) * scale)
                        .collect();
                    bone_tracks
                        .entry(node_idx)
                        .or_insert_with(make_track)
                        .translation = Some(KeyframeTrack {
                        times,
                        values,
                        interpolation: interp,
                    });
                }
                ReadOutputs::Rotations(rotations) => {
                    let values: Box<[Quat]> = rotations
                        .into_f32()
                        .enumerate()
                        .map(|(i, q)| {
                            let raw = Quat::from_array(q);
                            if interp == TrackInterpolation::CubicSpline && i % 3 != 1 {
                                yup_to_zup_quat_raw(raw)
                            } else {
                                yup_to_zup_local_quat(raw)
                            }
                        })
                        .collect();
                    bone_tracks
                        .entry(node_idx)
                        .or_insert_with(make_track)
                        .rotation = Some(KeyframeTrack {
                        times,
                        values,
                        interpolation: interp,
                    });
                }
                ReadOutputs::Scales(vals) => {
                    let values: Box<[Vec3]> = vals
                        .map(|v| yup_to_zup_scale(Vec3::from_array(v)))
                        .collect();
                    bone_tracks.entry(node_idx).or_insert_with(make_track).scale =
                        Some(KeyframeTrack {
                            times,
                            values,
                            interpolation: interp,
                        });
                }
                ReadOutputs::MorphTargetWeights(weights) => {
                    let flat: Vec<f32> = weights.into_f32().collect();
                    let mesh_idx = nodes[node_idx].mesh;
                    let target_names: Vec<Box<str>> = mesh_idx
                        .and_then(|mi| meshes.get(mi))
                        .and_then(|m| m.primitives.first())
                        .map(|p| p.morph_targets.iter().map(|t| t.name.clone()).collect())
                        .unwrap_or_default();
                    let stride = target_names.len().max(1);
                    let stride_mult = if interp == TrackInterpolation::CubicSpline {
                        3
                    } else {
                        1
                    };
                    let expected = times.len() * stride * stride_mult;
                    if flat.len() == expected {
                        for t_idx in 0..stride {
                            let mut channel_vals = Vec::with_capacity(times.len() * stride_mult);
                            for k in 0..times.len() * stride_mult {
                                channel_vals.push(flat[k * stride + t_idx]);
                            }
                            let t_name = target_names
                                .get(t_idx)
                                .cloned()
                                .unwrap_or_else(|| format!("morph_{t_idx}").into());
                            morph_tracks.push(MorphTrack {
                                target_name: t_name,
                                weights: KeyframeTrack {
                                    times: times.clone(),
                                    values: channel_vals.into_boxed_slice(),
                                    interpolation: interp,
                                },
                            });
                        }
                    }
                }
            }
        }

        clips.push(AnimationClip {
            name: anim
                .name()
                .map(Box::<str>::from)
                .unwrap_or_else(|| format!("clip_{}", anim.index()).into()),
            duration,
            bone_tracks: bone_tracks
                .into_values()
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            morph_tracks: morph_tracks.into_boxed_slice(),
        });
    }

    Ok(SceneAsset {
        name: name.into(),
        nodes: nodes.into_boxed_slice(),
        root_nodes: root_nodes.into_boxed_slice(),
        meshes: meshes.into_boxed_slice(),
        materials: materials.into_boxed_slice(),
        textures: textures.into_boxed_slice(),
        skeletons: skeletons.into_boxed_slice(),
        skins: skins.into_boxed_slice(),
        clips: clips.into_boxed_slice(),
        humanoid,
        spring_chains: spring_chains.into_boxed_slice(),
    })
}

fn topological_node_order(nodes: &[Node3d], roots: &[usize]) -> Vec<usize> {
    let mut visited = vec![false; nodes.len()];
    let mut order = Vec::with_capacity(nodes.len());
    fn dfs(idx: usize, nodes: &[Node3d], visited: &mut [bool], order: &mut Vec<usize>) {
        if idx >= nodes.len() || visited[idx] {
            return;
        }
        visited[idx] = true;
        order.push(idx);
        for &c in &nodes[idx].children {
            dfs(c, nodes, visited, order);
        }
    }
    for &r in roots {
        dfs(r, nodes, &mut visited, &mut order);
    }
    for i in 0..nodes.len() {
        if !visited[i] {
            dfs(i, nodes, &mut visited, &mut order);
        }
    }
    order
}

fn load_buffers(
    doc: &gltf::Gltf,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<Vec<Vec<u8>>, Ika3dError> {
    let mut buffers = Vec::with_capacity(doc.buffers().len());
    for buffer in doc.buffers() {
        let data = match buffer.source() {
            gltf::buffer::Source::Bin => doc
                .blob
                .clone()
                .ok_or_else(|| Ika3dError::new("GLB is missing binary buffer chunk"))?,
            gltf::buffer::Source::Uri(uri) => {
                if let Some(decoded) = decode_data_uri(uri)? {
                    decoded
                } else {
                    let resolver = resolve_sidecar.ok_or_else(|| {
                        Ika3dError::new(format!(
                            "glTF external buffer `{uri}` requires a sidecar resolver"
                        ))
                    })?;
                    resolver(uri).map_err(Ika3dError::new)?
                }
            }
        };
        buffers.push(data);
    }
    Ok(buffers)
}

fn load_textures(
    doc: &gltf::Gltf,
    buffers: &[Vec<u8>],
    linear_tex: &HashSet<usize>,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<Vec<Texture3d>, Ika3dError> {
    let mut textures = Vec::with_capacity(doc.images().len());
    for img in doc.images() {
        let encoded = match img.source() {
            gltf::image::Source::View { view, .. } => {
                let buf = buffers
                    .get(view.buffer().index())
                    .ok_or_else(|| Ika3dError::new("glTF image buffer view out of bounds"))?;
                let start = view.offset();
                let end = start + view.length();
                buf.get(start..end)
                    .ok_or_else(|| Ika3dError::new("glTF image view slice out of bounds"))?
                    .to_vec()
            }
            gltf::image::Source::Uri { uri, .. } => {
                if let Some(decoded) = decode_data_uri(uri)? {
                    decoded
                } else if let Some(resolver) = resolve_sidecar {
                    resolver(uri).map_err(Ika3dError::new)?
                } else {
                    return Err(Ika3dError::new(format!(
                        "glTF external image `{uri}` requires a sidecar resolver"
                    )));
                }
            }
        };
        let decoded = image::load_from_memory(&encoded)
            .map_err(|e| Ika3dError::new(format!("glTF image decode: {e}")))?
            .to_rgba8();
        let (width, height) = decoded.dimensions();
        textures.push(Texture3d {
            name: img
                .name()
                .map(Box::<str>::from)
                .unwrap_or_else(|| format!("image_{}", img.index()).into()),
            width,
            height,
            srgb: !linear_tex.contains(&img.index()),
            rgba8: Arc::from(decoded.into_raw()),
        });
    }
    Ok(textures)
}

fn decode_data_uri(uri: &str) -> Result<Option<Vec<u8>>, Ika3dError> {
    let Some(rest) = uri.strip_prefix("data:") else {
        return Ok(None);
    };
    let Some((meta, payload)) = rest.split_once(',') else {
        return Err(Ika3dError::new("malformed glTF data URI"));
    };
    if !meta.ends_with(";base64") {
        return Err(Ika3dError::new("non-base64 glTF data URI is unsupported"));
    }
    let clean: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(clean)
        .map_err(|e| Ika3dError::new(format!("glTF base64: {e}")))?;
    Ok(Some(decoded))
}

fn convert_material(mat: &gltf::Material<'_>) -> Material3d {
    let pbr = mat.pbr_metallic_roughness();
    let map_info = |info: gltf::texture::Info<'_>| {
        let tex = info.texture();
        let sampler = tex.sampler();
        let tr = info.texture_transform();
        TextureRef {
            texture: tex.source().index(),
            uv_set: tr
                .as_ref()
                .and_then(|t| t.tex_coord())
                .unwrap_or_else(|| info.tex_coord()) as u8,
            offset: tr
                .as_ref()
                .map(|t| Vec2::from_array(t.offset()))
                .unwrap_or(Vec2::ZERO),
            scale: tr
                .as_ref()
                .map(|t| Vec2::from_array(t.scale()))
                .unwrap_or(Vec2::ONE),
            rotation: tr.as_ref().map(|t| t.rotation()).unwrap_or(0.0),
            wrap_u: map_wrap(sampler.wrap_s()),
            wrap_v: map_wrap(sampler.wrap_t()),
            nearest: matches!(sampler.mag_filter(), Some(MagFilter::Nearest)),
        }
    };
    let normal_texture = mat.normal_texture().map(|n| {
        let tex = n.texture();
        let sampler = tex.sampler();
        TextureRef {
            texture: tex.source().index(),
            uv_set: n.tex_coord() as u8,
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            rotation: 0.0,
            wrap_u: map_wrap(sampler.wrap_s()),
            wrap_v: map_wrap(sampler.wrap_t()),
            nearest: matches!(sampler.mag_filter(), Some(MagFilter::Nearest)),
        }
    });
    Material3d {
        name: mat
            .name()
            .map(Box::<str>::from)
            .unwrap_or_else(|| format!("material_{}", mat.index().unwrap_or(0)).into()),
        base_color: Color::from(pbr.base_color_factor()),
        metallic: pbr.metallic_factor(),
        roughness: pbr.roughness_factor(),
        emissive: Vec3::from_array(mat.emissive_factor()),
        normal_scale: mat.normal_texture().map_or(1.0, |n| n.scale()),
        alpha_mode: match mat.alpha_mode() {
            GltfAlpha::Opaque => AlphaMode::Opaque,
            GltfAlpha::Mask => AlphaMode::Mask,
            GltfAlpha::Blend => AlphaMode::Blend,
        },
        alpha_cutoff: mat.alpha_cutoff().unwrap_or(0.5),
        double_sided: mat.double_sided(),
        unlit: false,
        base_color_texture: pbr.base_color_texture().map(map_info),
        metallic_roughness_texture: pbr.metallic_roughness_texture().map(map_info),
        normal_texture,
        emissive_texture: mat.emissive_texture().map(map_info),
        toon: Default::default(),
    }
}

fn map_wrap(w: WrappingMode) -> WrapMode {
    match w {
        WrappingMode::ClampToEdge => WrapMode::ClampToEdge,
        WrappingMode::MirroredRepeat => WrapMode::MirroredRepeat,
        WrappingMode::Repeat => WrapMode::Repeat,
    }
}

fn convert_primitive(
    prim: &gltf::Primitive<'_>,
    buffers: &[Vec<u8>],
    target_names: &[Box<str>],
    scale: f32,
) -> Result<Primitive3d, Ika3dError> {
    let reader = prim.reader(|buf| buffers.get(buf.index()).map(Vec::as_slice));
    let positions: Vec<Vec3> = reader
        .read_positions()
        .ok_or_else(|| Ika3dError::new("glTF primitive missing POSITION"))?
        .map(|p| yup_to_zup_vec3(Vec3::from_array(p)) * scale)
        .collect();
    let raw_indices: Vec<u32> = reader
        .read_indices()
        .map(|i| i.into_u32().collect())
        .unwrap_or_else(|| (0..positions.len() as u32).collect());
    let indices = triangulate_mode(prim.mode(), &raw_indices)?;

    let normals: Vec<Vec3> = reader
        .read_normals()
        .map(|iter| {
            iter.map(|n| yup_to_zup_vec3(Vec3::from_array(n)).normalize_or_zero())
                .collect()
        })
        .unwrap_or_else(|| compute_smooth_normals(&positions, &indices));
    let uv0: Vec<Vec2> = reader
        .read_tex_coords(0)
        .map(|c| c.into_f32().map(Vec2::from_array).collect())
        .unwrap_or_default();
    let uv1: Vec<Vec2> = reader
        .read_tex_coords(1)
        .map(|c| c.into_f32().map(Vec2::from_array).collect())
        .unwrap_or_default();
    let tangents: Vec<Vec4> = reader
        .read_tangents()
        .map(|iter| {
            iter.map(|t| {
                let d = yup_to_zup_vec3(Vec3::new(t[0], t[1], t[2])).normalize_or_zero();
                Vec4::new(d.x, d.y, d.z, t[3])
            })
            .collect()
        })
        .unwrap_or_else(|| compute_vertex_tangents(&positions, &normals, &uv0, &indices));
    let colors: Vec<Color<f32>> = reader
        .read_colors(0)
        .map(|c| c.into_rgba_f32().map(Color::from).collect())
        .unwrap_or_default();

    let joints: Vec<[u16; 4]> = reader
        .read_joints(0)
        .map(|j| j.into_u16().collect())
        .unwrap_or_default();
    let weights: Vec<[f32; 4]> = reader
        .read_weights(0)
        .map(|w| {
            w.into_f32()
                .map(|arr| {
                    let sum = arr[0] + arr[1] + arr[2] + arr[3];
                    if sum > 1e-6 {
                        arr.map(|v| v / sum)
                    } else {
                        [1.0, 0.0, 0.0, 0.0]
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let mut morph_targets = Vec::new();
    for (idx, (dp, dn, dt)) in reader.read_morph_targets().enumerate() {
        let name = target_names
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("morph_{idx}").into());
        let position_deltas: Box<[Vec3]> = dp
            .map(|iter| {
                iter.map(|v| yup_to_zup_vec3(Vec3::from_array(v)) * scale)
                    .collect()
            })
            .unwrap_or_default();
        let normal_deltas: Box<[Vec3]> = dn
            .map(|iter| iter.map(|v| yup_to_zup_vec3(Vec3::from_array(v))).collect())
            .unwrap_or_default();
        let tangent_deltas: Box<[Vec3]> = dt
            .map(|iter| iter.map(|v| yup_to_zup_vec3(Vec3::from_array(v))).collect())
            .unwrap_or_default();
        morph_targets.push(MorphTarget {
            name,
            position_deltas,
            normal_deltas,
            tangent_deltas,
        });
    }

    Ok(Primitive3d {
        positions: positions.into_boxed_slice(),
        normals: normals.into_boxed_slice(),
        tangents: tangents.into_boxed_slice(),
        uv0: uv0.into_boxed_slice(),
        uv1: uv1.into_boxed_slice(),
        colors: colors.into_boxed_slice(),
        joints: joints.into_boxed_slice(),
        weights: weights.into_boxed_slice(),
        indices: indices.into_boxed_slice(),
        morph_targets: morph_targets.into_boxed_slice(),
        material: prim.material().index(),
    })
}

fn triangulate_mode(mode: GltfMode, indices: &[u32]) -> Result<Vec<u32>, Ika3dError> {
    match mode {
        GltfMode::Triangles => Ok(indices.to_vec()),
        GltfMode::TriangleStrip => {
            let mut out = Vec::new();
            for i in 2..indices.len() {
                if i % 2 == 0 {
                    out.extend_from_slice(&[indices[i - 2], indices[i - 1], indices[i]]);
                } else {
                    out.extend_from_slice(&[indices[i - 1], indices[i - 2], indices[i]]);
                }
            }
            Ok(out)
        }
        GltfMode::TriangleFan => {
            let mut out = Vec::new();
            for i in 2..indices.len() {
                out.extend_from_slice(&[indices[0], indices[i - 1], indices[i]]);
            }
            Ok(out)
        }
        other => Err(Ika3dError::new(format!(
            "unsupported glTF primitive mode {other:?}"
        ))),
    }
}

fn parse_mesh_target_names(mesh: &gltf::Mesh<'_>) -> Vec<Box<str>> {
    let Some(raw) = mesh.extras().as_ref() else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw.get()) else {
        return Vec::new();
    };
    val.get("targetNames")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, v)| {
                    v.as_str()
                        .map(Box::<str>::from)
                        .unwrap_or_else(|| format!("morph_{i}").into())
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Extract VRM 0.x (`VRM`) or VRM 1.0 (`VRMC_vrm`) humanoid mapping from glTF root extensions.
fn parse_vrm_humanoid(
    exts: &serde_json::Value,
    node_to_bone: &HashMap<usize, usize>,
) -> Option<HumanoidProfile> {
    let mut bones = BTreeMap::<HumanoidBone, usize>::new();

    if let Some(human_bones) = exts
        .get("VRMC_vrm")
        .and_then(|v| v.get("humanoid"))
        .and_then(|h| h.get("humanBones"))
        .and_then(|b| b.as_object())
    {
        for (k, entry) in human_bones {
            if let (Some(slot), Some(node_idx)) = (
                map_vrm_bone_name(k),
                entry
                    .get("node")
                    .and_then(|n| n.as_u64())
                    .map(|n| n as usize),
            ) && let Some(&bone_idx) = node_to_bone.get(&node_idx)
            {
                bones.insert(slot, bone_idx);
            }
        }
        if !bones.is_empty() {
            return Some(HumanoidProfile {
                skeleton_index: 0,
                bones,
                source_convention: "vrm1".into(),
            });
        }
    }

    if let Some(arr) = exts
        .get("VRM")
        .and_then(|v| v.get("humanoid"))
        .and_then(|h| h.get("humanBones"))
        .and_then(|b| b.as_array())
    {
        for entry in arr {
            let name = entry.get("bone").and_then(|b| b.as_str());
            let node_idx = entry
                .get("node")
                .and_then(|n| n.as_u64())
                .map(|n| n as usize);
            if let (Some(slot), Some(ni)) = (name.and_then(map_vrm_bone_name), node_idx)
                && let Some(&bone_idx) = node_to_bone.get(&ni)
            {
                bones.insert(slot, bone_idx);
            }
        }
        if !bones.is_empty() {
            return Some(HumanoidProfile {
                skeleton_index: 0,
                bones,
                source_convention: "vrm0".into(),
            });
        }
    }

    None
}

fn parse_vrm_spring_bones(
    exts: &serde_json::Value,
    node_to_bone: &HashMap<usize, usize>,
) -> Vec<SpringBoneChain> {
    let mut chains = Vec::new();
    // VRM 1.0: VRMC_springBone.springs
    if let Some(springs) = exts
        .get("VRMC_springBone")
        .and_then(|s| s.get("springs"))
        .and_then(|s| s.as_array())
    {
        for (i, spring) in springs.iter().enumerate() {
            let joints = spring
                .get("joints")
                .and_then(|j| j.as_array())
                .cloned()
                .unwrap_or_default();
            let bones: Vec<usize> = joints
                .iter()
                .filter_map(|j| j.get("node").and_then(|v| v.as_u64()))
                .filter_map(|ni| node_to_bone.get(&(ni as usize)).copied())
                .collect();
            if bones.is_empty() {
                continue;
            }
            let first = joints.first();
            let gdir = first
                .and_then(|j| j.get("gravityDir"))
                .and_then(|a| a.as_array())
                .filter(|a| a.len() == 3)
                .map(|a| {
                    yup_to_zup_vec3(Vec3::new(
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(-1.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    ))
                    .normalize_or_zero()
                })
                .unwrap_or(Vec3::new(0.0, 0.0, -1.0));
            chains.push(SpringBoneChain {
                name: spring
                    .get("name")
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty())
                    .map(Box::<str>::from)
                    .unwrap_or_else(|| format!("spring_{i}").into()),
                bones: bones.into_boxed_slice(),
                stiffness: first
                    .and_then(|j| j.get("stiffness").and_then(|v| v.as_f64()))
                    .unwrap_or(1.0) as f32,
                drag: first
                    .and_then(|j| j.get("dragForce").and_then(|v| v.as_f64()))
                    .unwrap_or(0.4) as f32,
                gravity_power: first
                    .and_then(|j| j.get("gravityPower").and_then(|v| v.as_f64()))
                    .unwrap_or(0.0) as f32,
                gravity_dir: gdir,
                hit_radius: first
                    .and_then(|j| j.get("hitRadius").and_then(|v| v.as_f64()))
                    .unwrap_or(0.02) as f32,
            });
        }
    }
    // VRM 0.x: VRM.secondaryAnimation.boneGroups
    if let Some(groups) = exts
        .get("VRM")
        .and_then(|v| v.get("secondaryAnimation"))
        .and_then(|s| s.get("boneGroups"))
        .and_then(|g| g.as_array())
    {
        for (i, group) in groups.iter().enumerate() {
            let bones: Vec<usize> = group
                .get("bones")
                .and_then(|b| b.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64())
                        .filter_map(|ni| node_to_bone.get(&(ni as usize)).copied())
                        .collect()
                })
                .unwrap_or_default();
            if bones.is_empty() {
                continue;
            }
            let gdir = group
                .get("gravityDir")
                .map(|g| {
                    let x = g.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let y = g.get("y").and_then(|v| v.as_f64()).unwrap_or(-1.0) as f32;
                    let z = g.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    yup_to_zup_vec3(Vec3::new(x, y, z)).normalize_or_zero()
                })
                .unwrap_or(Vec3::new(0.0, 0.0, -1.0));
            chains.push(SpringBoneChain {
                name: group
                    .get("comment")
                    .and_then(|c| c.as_str())
                    .filter(|s| !s.is_empty())
                    .map(Box::<str>::from)
                    .unwrap_or_else(|| format!("spring_{i}").into()),
                bones: bones.into_boxed_slice(),
                stiffness: group
                    .get("stiffiness")
                    .or_else(|| group.get("stiffness"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32,
                drag: group
                    .get("dragForce")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.4) as f32,
                gravity_power: group
                    .get("gravityPower")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32,
                gravity_dir: gdir,
                hit_radius: group
                    .get("hitRadius")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.02) as f32,
            });
        }
    }
    chains
}
