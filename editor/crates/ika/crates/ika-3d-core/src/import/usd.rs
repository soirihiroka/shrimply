//! Pure-Rust OpenUSD importer (`.usd`, `.usda`, `.usdc`, `.usdz`) powered by `openusd`
//! and `openusd-schemas`: loads `UsdGeom` meshes & transforms, `UsdShade` (`UsdPreviewSurface`),
//! `UsdSkel` skeletons/skins/animations/blendshapes, and stage metrics (`upAxis`, `metersPerUnit`),
//! normalized into Z-up right-handed meters.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use openusd::gf;
use openusd::sdf;
use openusd::usd::SchemaBase;
use openusd::usd::{Prim, PrimPredicate, Stage, TimeCode};
use openusd_schemas::geom::{
    Mesh as UsdMesh, MeshSchema, PointBasedSchema, PrimvarsAPI, UpAxis, XformCache,
    stage_meters_per_unit, stage_up_axis,
};
use openusd_schemas::shade::{Channel, MaterialBindingAPI, read_preview_surface};
use openusd_schemas::skel::{
    self, BlendShapeQuery, Cache as SkelCache, Root as SkelRoot, Skeleton as UsdSkeleton,
};
use panko::{Color, Mat4, Vec2, Vec3, Vec4};

use crate::Ika3dError;
use crate::asset::{
    AlphaMode, Material3d, Mesh3d, MorphTarget, Node3d, Primitive3d, SceneAsset, Texture3d,
    TextureRef,
};
use crate::import::{ImportOptions, ResourceResolver};
use crate::math::{
    Transform3d, compute_smooth_normals, compute_vertex_tangents, yup_to_zup_basis_mat4,
    yup_to_zup_vec3,
};
use crate::retarget::{auto_detect_humanoid, guess_humanoid_bone};
use crate::skeleton::{
    AnimationClip, Bone, BoneTrack, KeyframeTrack, MorphTrack, Skeleton, Skin, TrackInterpolation,
};

/// OpenUSD `Mat4d` is a flat row-major row-vector matrix (`p' = p * M`).
/// Transpose into panko's column-major column-vector convention (`p' = M_col * p`).
fn usd_mat4_to_panko(m: gf::Mat4d) -> Mat4 {
    let d = m.0;
    Mat4::from_cols(
        Vec4::new(d[0] as f32, d[4] as f32, d[8] as f32, d[12] as f32),
        Vec4::new(d[1] as f32, d[5] as f32, d[9] as f32, d[13] as f32),
        Vec4::new(d[2] as f32, d[6] as f32, d[10] as f32, d[14] as f32),
        Vec4::new(d[3] as f32, d[7] as f32, d[11] as f32, d[15] as f32),
    )
}

fn convert_point(v: Vec3, convert_yup: bool, scale: f32) -> Vec3 {
    let scaled = v * scale;
    if convert_yup {
        yup_to_zup_vec3(scaled)
    } else {
        scaled
    }
}

fn convert_dir(v: Vec3, convert_yup: bool) -> Vec3 {
    let d = if convert_yup { yup_to_zup_vec3(v) } else { v };
    d.try_normalize().unwrap_or(Vec3::Z)
}

fn convert_mat4(m: Mat4, convert_yup: bool, scale: f32) -> Mat4 {
    let mut out = if convert_yup {
        yup_to_zup_basis_mat4(m)
    } else {
        m
    };
    out.w_axis.x *= scale;
    out.w_axis.y *= scale;
    out.w_axis.z *= scale;
    out
}

pub fn load_usd_bytes(
    bytes: &[u8],
    name: &str,
    extension: Option<&str>,
    options: ImportOptions,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<SceneAsset, Ika3dError> {
    let ext = extension.unwrap_or("usda");
    let tag = if name.ends_with(&format!(".{ext}")) {
        name.to_owned()
    } else {
        format!("{name}.{ext}")
    };
    let layer = sdf::Layer::from_bytes(&tag, bytes.to_vec())
        .map_err(|e| Ika3dError::new(format!("USD layer parse `{tag}`: {e}")))?;
    let stage = Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .open_layer(layer)
        .map_err(|e| Ika3dError::new(format!("USD stage compose `{tag}`: {e}")))?;
    extract_stage(&stage, name, options, resolve_sidecar)
}

pub fn load_usd_path(path: &Path, options: ImportOptions) -> Result<SceneAsset, Ika3dError> {
    let path_str = path
        .to_str()
        .ok_or_else(|| Ika3dError::new("USD path is not valid UTF-8"))?;
    let stage = Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .open(path_str)
        .map_err(|e| Ika3dError::new(format!("USD stage open `{path_str}`: {e}")))?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let resolver = |relative: &str| {
        let joined = base_dir.join(relative);
        std::fs::read(&joined).map_err(|e| format!("failed to read {}: {e}", joined.display()))
    };
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("scene");
    extract_stage(&stage, name, options, Some(&resolver))
}

fn collect_prims(stage: &Stage) -> Result<Vec<Prim>, Ika3dError> {
    let mut paths = Vec::new();
    stage
        .traverse(PrimPredicate::default(), |path| {
            if !path.is_abs_root() {
                paths.push(path.clone());
            }
        })
        .map_err(|e| Ika3dError::new(format!("USD traverse: {e}")))?;
    let mut prims = Vec::with_capacity(paths.len());
    for p in paths {
        if let Ok(prim) = stage.prim(&p) {
            prims.push(prim);
        }
    }
    Ok(prims)
}

fn extract_stage(
    stage: &Stage,
    name: &str,
    options: ImportOptions,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<SceneAsset, Ika3dError> {
    let up_axis = stage_up_axis(stage).unwrap_or(UpAxis::Y);
    let meters_per_unit = stage_meters_per_unit(stage).unwrap_or(0.01) as f32;
    let convert_yup = up_axis == UpAxis::Y;
    let scale = meters_per_unit * options.unit_scale;
    let time_codes_per_sec = stage.time_codes_per_second().max(1e-3);
    let prims = collect_prims(stage)?;

    let mut skel_cache = SkelCache::new();
    for prim in &prims {
        if let Ok(Some(root)) = SkelRoot::from_prim(prim.clone()) {
            let _ = skel_cache.populate(&root, PrimPredicate::default());
        }
    }

    let mut skeletons = Vec::<Skeleton>::new();
    let mut skel_path_to_idx = HashMap::<String, usize>::new();
    let mut clips = Vec::<AnimationClip>::new();
    let mut humanoid = None;

    for prim in &prims {
        let Ok(Some(usd_skel)) = UsdSkeleton::from_prim(prim.clone()) else {
            continue;
        };
        let Ok(Some(query)) = skel_cache.skel_query(&usd_skel) else {
            continue;
        };
        let joint_order = query.joint_order();
        let topo = query.topology();
        let rest_locals = query.rest_local_transforms();
        let mut raw_bones = Vec::with_capacity(joint_order.len());
        for (i, jpath) in joint_order.iter().enumerate() {
            let parent = topo.parent(i);
            let local_m = rest_locals
                .and_then(|r| r.get(i).copied())
                .map(|m| convert_mat4(usd_mat4_to_panko(m), convert_yup, scale))
                .unwrap_or(Mat4::IDENTITY);
            let short_name = jpath.rsplit('/').next().unwrap_or(jpath.as_str());
            raw_bones.push(Bone {
                name: short_name.into(),
                parent,
                rest_local: Transform3d::from_mat4(local_m),
                rest_model: Mat4::IDENTITY,
                length: 0.0,
                humanoid: None,
            });
        }
        let skel_idx = skeletons.len();
        let profile = options
            .auto_humanoid
            .then(|| auto_detect_humanoid(skel_idx, &raw_bones))
            .flatten();
        if humanoid.is_none() {
            humanoid = profile.clone();
        }
        let skeleton = Skeleton::build(
            prim.path().name().unwrap_or("prim"),
            raw_bones,
            profile.as_ref(),
        );

        let direct_anim_q = if query.anim_query().is_none() {
            prim.relationship("skel:animationSource")
                .targets()
                .ok()
                .and_then(|targets| targets.into_iter().next())
                .and_then(|target| stage.prim(&target).ok())
                .and_then(|anim_prim| skel::Animation::from_prim(anim_prim).ok().flatten())
                .and_then(|anim| skel::AnimQuery::new(anim).ok())
        } else {
            None
        };
        if let Some(anim_q) = query.anim_query().or(direct_anim_q.as_ref())
            && let Some(clip) = extract_skel_anim(
                &skeleton,
                &query,
                anim_q,
                convert_yup,
                scale,
                time_codes_per_sec,
            )
        {
            clips.push(clip);
        }

        skel_path_to_idx.insert(prim.path().to_string(), skel_idx);
        skeletons.push(skeleton);
    }

    let mut xform_cache = XformCache::new(None);
    let mut materials = Vec::<Material3d>::new();
    let mut mat_path_to_idx = HashMap::<String, usize>::new();
    let mut textures = Vec::<Texture3d>::new();
    let mut tex_path_to_idx = HashMap::<String, usize>::new();
    let mut meshes = Vec::<Mesh3d>::new();
    let mut skins = Vec::<Skin>::new();
    let mut nodes = Vec::<Node3d>::new();

    for prim in &prims {
        let Ok(Some(usd_mesh)) = UsdMesh::from_prim(prim.clone()) else {
            continue;
        };
        let Ok(Some(raw_points)) = usd_mesh.points_attr().get::<Vec<gf::Vec3f>>() else {
            continue;
        };
        let Ok(Some(face_counts)) = usd_mesh.face_vertex_counts_attr().get::<Vec<i32>>() else {
            continue;
        };
        let Ok(Some(face_indices)) = usd_mesh.face_vertex_indices_attr().get::<Vec<i32>>() else {
            continue;
        };

        let positions: Vec<Vec3> = raw_points
            .iter()
            .map(|p| convert_point(Vec3::new(p.x, p.y, p.z), convert_yup, scale))
            .collect();

        let mut indices = Vec::new();
        let mut cursor = 0usize;
        for &fc in &face_counts {
            let count = fc.max(0) as usize;
            if cursor + count > face_indices.len() {
                break;
            }
            if count >= 3 {
                let v0 = face_indices[cursor] as u32;
                for k in 1..count - 1 {
                    let v1 = face_indices[cursor + k] as u32;
                    let v2 = face_indices[cursor + k + 1] as u32;
                    if (v0 as usize) < positions.len()
                        && (v1 as usize) < positions.len()
                        && (v2 as usize) < positions.len()
                    {
                        indices.extend_from_slice(&[v0, v1, v2]);
                    }
                }
            }
            cursor += count;
        }
        if indices.is_empty() {
            continue;
        }

        let normals: Vec<Vec3> = usd_mesh
            .normals_attr()
            .get::<Vec<gf::Vec3f>>()
            .ok()
            .flatten()
            .filter(|n| n.len() == positions.len())
            .map(|ns| {
                ns.iter()
                    .map(|n| convert_dir(Vec3::new(n.x, n.y, n.z), convert_yup))
                    .collect()
            })
            .unwrap_or_else(|| compute_smooth_normals(&positions, &indices));

        let uv0 = read_st_uvs(prim, positions.len());
        let tangents = compute_vertex_tangents(&positions, &normals, &uv0, &indices);

        let material = resolve_mesh_material(
            stage,
            prim,
            resolve_sidecar,
            &mut materials,
            &mut mat_path_to_idx,
            &mut textures,
            &mut tex_path_to_idx,
        );

        let mut joints = Vec::new();
        let mut weights = Vec::new();
        let mut skin_idx = None;
        let mut morph_targets = Vec::new();

        if let Some(sq) = skel_cache.skinning_query(prim) {
            if let Ok(Some((raw_j, raw_w))) = sq.joint_influences(None) {
                let per_vert = sq.influences_per_component().max(1);
                if raw_j.len() >= positions.len() * per_vert
                    && raw_w.len() >= positions.len() * per_vert
                {
                    joints.reserve(positions.len());
                    weights.reserve(positions.len());
                    for v in 0..positions.len() {
                        let base = v * per_vert;
                        let mut pairs: Vec<(u16, f32)> = (0..per_vert)
                            .map(|k| (raw_j[base + k].max(0) as u16, raw_w[base + k].max(0.0)))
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
                    if let Some(&skel_i) = skel_path_to_idx.values().next() {
                        let skel = &skeletons[skel_i];
                        let joint_indices: Box<[usize]> = (0..skel.bones.len()).collect();
                        let ibms: Box<[Mat4]> =
                            skel.bones.iter().map(|b| b.rest_model.inverse()).collect();
                        let idx = skins.len();
                        skins.push(Skin {
                            name: format!("{}_skin", prim.path().name().unwrap_or("prim")).into(),
                            skeleton: skel_i,
                            joints: joint_indices,
                            inverse_bind_matrices: ibms,
                        });
                        skin_idx = Some(idx);
                    }
                }
            }
            if let Ok(Some(binding_api)) = skel::BindingAPI::from_prim(prim.clone())
                && let Ok(bsq) = BlendShapeQuery::new(&binding_api)
                && let (Ok(pt_indices), Ok(pt_offsets)) = (
                    bsq.blend_shape_point_indices(),
                    bsq.sub_shape_point_offsets(),
                )
            {
                for s_idx in 0..bsq.num_blend_shapes() {
                    let bs_name = bsq
                        .blend_shape(s_idx)
                        .and_then(|b| b.prim().path().name().map(str::to_owned))
                        .unwrap_or_else(|| format!("blend_{s_idx}"));
                    let mut deltas = vec![Vec3::ZERO; positions.len()];
                    if let Some(offs) = pt_offsets.get(s_idx) {
                        let idxs = pt_indices.get(s_idx);
                        for (k, o) in offs.iter().enumerate() {
                            let vi = idxs
                                .and_then(|arr| arr.get(k).copied())
                                .map(|i| i as usize)
                                .unwrap_or(k);
                            if vi < deltas.len() {
                                deltas[vi] =
                                    convert_point(Vec3::new(o.x, o.y, o.z), convert_yup, scale);
                            }
                        }
                    }
                    morph_targets.push(MorphTarget {
                        name: bs_name.into(),
                        position_deltas: deltas.into_boxed_slice(),
                        normal_deltas: Box::new([]),
                        tangent_deltas: Box::new([]),
                    });
                }
            }
        }

        let world_m = xform_cache
            .local_to_world_transform(prim)
            .map(|m| convert_mat4(usd_mat4_to_panko(m), convert_yup, scale))
            .unwrap_or(Mat4::IDENTITY);

        let mesh_idx = meshes.len();
        meshes.push(Mesh3d {
            name: prim.path().name().unwrap_or("prim").into(),
            primitives: vec![Primitive3d {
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
            }]
            .into_boxed_slice(),
            default_morph_weights: Box::new([]),
        });
        nodes.push(Node3d {
            name: prim.path().name().unwrap_or("prim").into(),
            parent: None,
            children: Box::new([]),
            rest: Transform3d::from_mat4(world_m),
            mesh: Some(mesh_idx),
            skin: skin_idx,
        });
    }

    if meshes.is_empty() && skeletons.is_empty() {
        return Err(Ika3dError::new(format!(
            "USD `{name}` contains no UsdGeom meshes or UsdSkel skeletons"
        )));
    }
    if materials.is_empty() {
        materials.push(Material3d::default());
    }
    let root_nodes: Vec<usize> = (0..nodes.len()).collect();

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
        spring_chains: Box::new([]),
    })
}

fn extract_skel_anim(
    skeleton: &Skeleton,
    query: &skel::SkeletonQuery,
    anim_q: &skel::AnimQuery,
    convert_yup: bool,
    scale: f32,
    time_codes_per_sec: f64,
) -> Option<AnimationClip> {
    let mut sample_codes = anim_q.joint_transform_time_samples().unwrap_or_default();
    if sample_codes.is_empty() {
        sample_codes.push(0.0);
    }
    let start = sample_codes[0];
    let times: Box<[f32]> = sample_codes
        .iter()
        .map(|&tc| ((tc - start) / time_codes_per_sec) as f32)
        .collect();
    let duration = times.last().copied().unwrap_or(0.0);

    let bone_count = skeleton.bones.len();
    let mut per_bone_t = vec![Vec::with_capacity(times.len()); bone_count];
    let mut per_bone_r = vec![Vec::with_capacity(times.len()); bone_count];
    let mut per_bone_s = vec![Vec::with_capacity(times.len()); bone_count];

    for &tc in &sample_codes {
        let locals = query
            .joint_local_transforms(TimeCode::new(tc))
            .ok()
            .flatten();
        for i in 0..bone_count {
            let tr = locals
                .as_ref()
                .and_then(|arr| arr.get(i).copied())
                .map(|m| {
                    Transform3d::from_mat4(convert_mat4(usd_mat4_to_panko(m), convert_yup, scale))
                })
                .unwrap_or(skeleton.bones[i].rest_local);
            per_bone_t[i].push(tr.translation);
            per_bone_r[i].push(tr.rotation);
            per_bone_s[i].push(tr.scale);
        }
    }

    let bone_tracks: Box<[BoneTrack]> = (0..bone_count)
        .map(|i| {
            let b = &skeleton.bones[i];
            BoneTrack {
                bone_name: b.name.clone(),
                bone_index: Some(i),
                humanoid: b.humanoid.or_else(|| guess_humanoid_bone(&b.name)),
                translation: Some(KeyframeTrack {
                    times: times.clone(),
                    values: per_bone_t[i].clone().into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                }),
                rotation: Some(KeyframeTrack {
                    times: times.clone(),
                    values: per_bone_r[i].clone().into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                }),
                scale: Some(KeyframeTrack {
                    times: times.clone(),
                    values: per_bone_s[i].clone().into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                }),
            }
        })
        .collect();

    let mut morph_tracks = Vec::new();
    let bs_order = anim_q.blend_shape_order();
    if !bs_order.is_empty() {
        let bs_codes = anim_q
            .blend_shape_weight_time_samples()
            .unwrap_or_else(|_| sample_codes.clone());
        let bs_times: Box<[f32]> = bs_codes
            .iter()
            .map(|&tc| ((tc - start) / time_codes_per_sec) as f32)
            .collect();
        let mut channels = vec![Vec::with_capacity(bs_codes.len()); bs_order.len()];
        for &tc in &bs_codes {
            let ws = anim_q
                .blend_shape_weights(TimeCode::new(tc))
                .ok()
                .flatten()
                .unwrap_or_default();
            for (k, ch) in channels.iter_mut().enumerate() {
                ch.push(ws.get(k).copied().unwrap_or(0.0));
            }
        }
        for (name, vals) in bs_order.iter().zip(channels) {
            morph_tracks.push(MorphTrack {
                target_name: name.as_str().into(),
                weights: KeyframeTrack {
                    times: bs_times.clone(),
                    values: vals.into_boxed_slice(),
                    interpolation: TrackInterpolation::Linear,
                },
            });
        }
    }

    Some(AnimationClip {
        name: anim_q
            .animation()
            .prim()
            .path()
            .name()
            .unwrap_or("clip")
            .into(),
        duration,
        bone_tracks,
        morph_tracks: morph_tracks.into_boxed_slice(),
    })
}

fn read_st_uvs(prim: &Prim, vert_count: usize) -> Vec<Vec2> {
    let api = PrimvarsAPI::from_prim_unchecked(prim.clone());
    let Some(pv) = api.primvar("st").ok() else {
        return Vec::new();
    };
    let Ok(Some(vals)) = pv.attribute().get::<Vec<gf::Vec2f>>() else {
        return Vec::new();
    };
    if vals.len() == vert_count {
        vals.iter().map(|uv| Vec2::new(uv.x, 1.0 - uv.y)).collect()
    } else {
        Vec::new()
    }
}

fn resolve_mesh_material(
    stage: &Stage,
    prim: &Prim,
    resolve_sidecar: Option<ResourceResolver<'_>>,
    materials: &mut Vec<Material3d>,
    mat_path_to_idx: &mut HashMap<String, usize>,
    textures: &mut Vec<Texture3d>,
    tex_path_to_idx: &mut HashMap<String, usize>,
) -> Option<usize> {
    let binding = MaterialBindingAPI::from_prim_unchecked(prim.clone());
    let mat = binding.bound_material("", false).ok().flatten()?;
    let mat_path = mat.prim().path().to_string();
    if let Some(&idx) = mat_path_to_idx.get(&mat_path) {
        return Some(idx);
    }
    let mut out = Material3d {
        name: mat.prim().path().name().unwrap_or("material").into(),
        ..Material3d::default()
    };
    if let Ok(Some(ps)) = read_preview_surface(stage, mat.prim().path()) {
        if let Channel::Value(rgb) = &ps.diffuse_color {
            out.base_color = Color::from_rgb(rgb.x, rgb.y, rgb.z);
        } else if let Channel::Texture(ap) = &ps.diffuse_color
            && let Some(ti) = load_usd_texture(ap, true, resolve_sidecar, textures, tex_path_to_idx)
        {
            out.base_color_texture = Some(TextureRef::simple(ti));
        }
        if let Channel::Value(rgb) = &ps.emissive_color {
            out.emissive = Vec3::new(rgb.x, rgb.y, rgb.z);
        }
        if let Channel::Value(m) = ps.metallic {
            out.metallic = m.clamp(0.0, 1.0);
        }
        if let Channel::Value(r) = ps.roughness {
            out.roughness = r.clamp(0.04, 1.0);
        }
        if let Channel::Value(op) = ps.opacity {
            out.base_color.a = op.clamp(0.0, 1.0);
            if op < 0.999 {
                out.alpha_mode = AlphaMode::Blend;
            }
        }
        if let Channel::Value(cut) = ps.opacity_threshold
            && cut > 0.0
        {
            out.alpha_mode = AlphaMode::Mask;
            out.alpha_cutoff = cut;
        }
        if let Channel::Texture(ap) = &ps.normal
            && let Some(ti) =
                load_usd_texture(ap, false, resolve_sidecar, textures, tex_path_to_idx)
        {
            out.normal_texture = Some(TextureRef::simple(ti));
        }
    }
    let idx = materials.len();
    materials.push(out);
    mat_path_to_idx.insert(mat_path, idx);
    Some(idx)
}

fn load_usd_texture(
    asset: &sdf::AssetPath,
    srgb: bool,
    resolve_sidecar: Option<ResourceResolver<'_>>,
    textures: &mut Vec<Texture3d>,
    tex_path_to_idx: &mut HashMap<String, usize>,
) -> Option<usize> {
    let key = asset
        .resolved_path()
        .filter(|s| !s.is_empty())
        .unwrap_or(asset.authored_path.as_str());
    if key.is_empty() {
        return None;
    }
    if let Some(&existing) = tex_path_to_idx.get(key) {
        return Some(existing);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let fs_bytes = std::fs::read(key).ok();
    #[cfg(target_arch = "wasm32")]
    let fs_bytes: Option<Vec<u8>> = None;
    let bytes = fs_bytes.or_else(|| resolve_sidecar.and_then(|r| r(key).ok()))?;
    let rgba = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (width, height) = rgba.dimensions();
    let idx = textures.len();
    textures.push(Texture3d {
        name: key.into(),
        width,
        height,
        srgb,
        rgba8: Arc::from(rgba.into_raw()),
    });
    tex_path_to_idx.insert(key.to_owned(), idx);
    Some(idx)
}
