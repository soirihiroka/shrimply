//! Proper Wavefront OBJ + MTL importer preserving UVs (`vt`), normals (`vn`),
//! indexed vertex deduplication, material libraries (`mtllib`/`usemtl`), and groups (`o`/`g`),
//! normalized into Z-up right-handed meters.

use std::collections::HashMap;
use std::io::{BufRead, Cursor};
#[cfg(any(feature = "gltf", feature = "fbx"))]
use std::sync::Arc;

use panko::{Color, Vec2, Vec3};

use crate::Ika3dError;
use crate::asset::{
    AlphaMode, Material3d, Mesh3d, Node3d, Primitive3d, SceneAsset, Texture3d, TextureRef,
};
use crate::import::{ImportOptions, ResourceResolver, SourceUpAxis};
use crate::math::{
    Aabb3, Transform3d, compute_smooth_normals, compute_vertex_tangents, yup_to_zup_vec3,
};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct VertexKey {
    v: usize,
    vt: Option<usize>,
    vn: Option<usize>,
}

struct GroupBucket {
    name: String,
    material: Option<usize>,
    vertex_map: HashMap<VertexKey, u32>,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uv0: Vec<Vec2>,
    has_uv: bool,
    has_normal: bool,
    indices: Vec<u32>,
}

impl GroupBucket {
    fn new(name: String, material: Option<usize>) -> Self {
        Self {
            name,
            material,
            vertex_map: HashMap::new(),
            positions: Vec::new(),
            normals: Vec::new(),
            uv0: Vec::new(),
            has_uv: false,
            has_normal: false,
            indices: Vec::new(),
        }
    }
}

pub fn parse_obj_bytes(
    bytes: &[u8],
    name: &str,
    options: ImportOptions,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<SceneAsset, Ika3dError> {
    let reader = Cursor::new(bytes);
    let convert_yup = !matches!(options.up_axis, SourceUpAxis::ZUp);
    let scale = options.unit_scale;

    let mut raw_positions = Vec::<Vec3>::new();
    let mut raw_uvs = Vec::<Vec2>::new();
    let mut raw_normals = Vec::<Vec3>::new();

    let mut materials = Vec::<Material3d>::new();
    let mut material_index = HashMap::<String, usize>::new();
    let mut textures = Vec::<Texture3d>::new();
    let mut texture_index = HashMap::<String, usize>::new();

    let mut buckets = Vec::<GroupBucket>::new();
    let mut current_group = name.to_owned();
    let mut current_mat: Option<usize> = None;
    let mut active_bucket: Option<usize> = None;

    for (line_idx, line) in reader.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = line.map_err(|e| Ika3dError::new(format!("OBJ line {line_no}: {e}")))?;
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut fields = trimmed.split_whitespace();
        let Some(tag) = fields.next() else { continue };
        match tag {
            "v" => {
                let x = parse_f32(fields.next(), line_no, "v.x")?;
                let y = parse_f32(fields.next(), line_no, "v.y")?;
                let z = parse_f32(fields.next(), line_no, "v.z")?;
                let w = fields
                    .next()
                    .map(|s| parse_f32(Some(s), line_no, "v.w"))
                    .transpose()?
                    .unwrap_or(1.0);
                if w.abs() <= f32::EPSILON {
                    return Err(Ika3dError::new(format!("OBJ line {line_no}: zero w")));
                }
                let p = Vec3::new(x / w, y / w, z / w) * scale;
                raw_positions.push(if convert_yup { yup_to_zup_vec3(p) } else { p });
            }
            "vt" => {
                let u = parse_f32(fields.next(), line_no, "vt.u")?;
                let v = parse_f32(fields.next(), line_no, "vt.v").unwrap_or(0.0);
                // OBJ V=0 is bottom; flip to standard top-left UV origin.
                raw_uvs.push(Vec2::new(u, 1.0 - v));
            }
            "vn" => {
                let x = parse_f32(fields.next(), line_no, "vn.x")?;
                let y = parse_f32(fields.next(), line_no, "vn.y")?;
                let z = parse_f32(fields.next(), line_no, "vn.z")?;
                let n = Vec3::new(x, y, z).try_normalize().unwrap_or(Vec3::Z);
                raw_normals.push(if convert_yup { yup_to_zup_vec3(n) } else { n });
            }
            "o" | "g" => {
                let label = fields.collect::<Vec<_>>().join(" ");
                if !label.is_empty() {
                    current_group = label;
                    active_bucket = None;
                }
            }
            "mtllib" => {
                let mtl_path = trimmed["mtllib".len()..].trim();
                if let Some(resolver) = resolve_sidecar
                    && let Ok(mtl_bytes) = resolver(mtl_path)
                {
                    parse_mtl(
                        &mtl_bytes,
                        resolve_sidecar,
                        &mut materials,
                        &mut material_index,
                        &mut textures,
                        &mut texture_index,
                    );
                }
            }
            "usemtl" => {
                let mat_name = trimmed["usemtl".len()..].trim();
                current_mat = material_index.get(mat_name).copied().or_else(|| {
                    if mat_name.is_empty() {
                        None
                    } else {
                        let idx = materials.len();
                        materials.push(Material3d {
                            name: mat_name.into(),
                            ..Material3d::default()
                        });
                        material_index.insert(mat_name.to_owned(), idx);
                        Some(idx)
                    }
                });
                active_bucket = None;
            }
            "f" => {
                let mut corners = Vec::new();
                for token in fields {
                    corners.push(parse_face_vertex(
                        token,
                        line_no,
                        raw_positions.len(),
                        raw_uvs.len(),
                        raw_normals.len(),
                    )?);
                }
                if corners.len() < 3 {
                    return Err(Ika3dError::new(format!(
                        "OBJ line {line_no}: face needs at least 3 vertices"
                    )));
                }
                let b_idx = match active_bucket {
                    Some(i) => i,
                    None => {
                        let i = buckets.len();
                        buckets.push(GroupBucket::new(current_group.clone(), current_mat));
                        active_bucket = Some(i);
                        i
                    }
                };
                let bucket = &mut buckets[b_idx];
                let mut face_indices = Vec::with_capacity(corners.len());
                for key in corners {
                    let idx = *bucket.vertex_map.entry(key).or_insert_with(|| {
                        let next = bucket.positions.len() as u32;
                        bucket.positions.push(raw_positions[key.v]);
                        if let Some(vt) = key.vt {
                            bucket.has_uv = true;
                            bucket.uv0.push(raw_uvs[vt]);
                        } else {
                            bucket.uv0.push(Vec2::ZERO);
                        }
                        if let Some(vn) = key.vn {
                            bucket.has_normal = true;
                            bucket.normals.push(raw_normals[vn]);
                        } else {
                            bucket.normals.push(Vec3::ZERO);
                        }
                        next
                    });
                    face_indices.push(idx);
                }
                for i in 1..face_indices.len() - 1 {
                    let (a, b, c) = (face_indices[0], face_indices[i], face_indices[i + 1]);
                    if a != b && b != c && a != c {
                        bucket.indices.extend_from_slice(&[a, b, c]);
                    }
                }
            }
            _ => {}
        }
    }

    finish(name, options, buckets, materials, textures)
}

pub(super) fn indexed(
    name: &str,
    options: ImportOptions,
    positions: Vec<Vec3>,
    indices: Vec<u32>,
) -> Result<SceneAsset, Ika3dError> {
    let mut bucket = GroupBucket::new(name.to_owned(), None);
    bucket.positions = positions;
    bucket.indices = indices;
    finish(name, options, vec![bucket], Vec::new(), Vec::new())
}

fn finish(
    name: &str,
    options: ImportOptions,
    buckets: Vec<GroupBucket>,
    mut materials: Vec<Material3d>,
    textures: Vec<Texture3d>,
) -> Result<SceneAsset, Ika3dError> {
    let mut grouped = Vec::<(String, Primitive3d)>::new();
    for mut bucket in buckets {
        if bucket.indices.is_empty() {
            continue;
        }
        if !bucket.has_normal {
            bucket.normals = compute_smooth_normals(&bucket.positions, &bucket.indices);
        } else {
            let smooth = compute_smooth_normals(&bucket.positions, &bucket.indices);
            for (n, s) in bucket.normals.iter_mut().zip(smooth) {
                if n.length_squared() <= 1e-8 {
                    *n = s;
                }
            }
        }
        let uv0 = if bucket.has_uv {
            bucket.uv0
        } else {
            Vec::new()
        };
        let tangents =
            compute_vertex_tangents(&bucket.positions, &bucket.normals, &uv0, &bucket.indices);
        grouped.push((
            bucket.name,
            Primitive3d {
                positions: bucket.positions.into_boxed_slice(),
                normals: bucket.normals.into_boxed_slice(),
                tangents: tangents.into_boxed_slice(),
                uv0: uv0.into_boxed_slice(),
                uv1: Box::new([]),
                colors: Box::new([]),
                joints: Box::new([]),
                weights: Box::new([]),
                indices: bucket.indices.into_boxed_slice(),
                morph_targets: Box::new([]),
                material: bucket.material,
            },
        ));
    }

    if grouped.is_empty() {
        return Err(Ika3dError::new("model contains no triangles"));
    }

    if options.normalize_unit_sphere {
        normalize_grouped(&mut grouped);
    }

    if materials.is_empty() {
        materials.push(Material3d::default());
    }

    // Group primitives by `o`/`g` name into distinct meshes/nodes.
    let mut group_order = Vec::<String>::new();
    let mut group_prims = HashMap::<String, Vec<Primitive3d>>::new();
    for (gname, prim) in grouped {
        if !group_prims.contains_key(&gname) {
            group_order.push(gname.clone());
        }
        group_prims.entry(gname).or_default().push(prim);
    }
    let mut meshes = Vec::with_capacity(group_order.len());
    let mut nodes = Vec::with_capacity(group_order.len());
    for (idx, gname) in group_order.into_iter().enumerate() {
        let prims = group_prims.remove(&gname).unwrap_or_default();
        meshes.push(Mesh3d {
            name: gname.as_str().into(),
            primitives: prims.into_boxed_slice(),
            default_morph_weights: Box::new([]),
        });
        nodes.push(Node3d {
            name: gname.into(),
            parent: None,
            children: Box::new([]),
            rest: Transform3d::IDENTITY,
            mesh: Some(idx),
            skin: None,
        });
    }
    let root_nodes: Vec<usize> = (0..nodes.len()).collect();

    Ok(SceneAsset {
        name: name.into(),
        nodes: nodes.into_boxed_slice(),
        root_nodes: root_nodes.into_boxed_slice(),
        meshes: meshes.into_boxed_slice(),
        materials: materials.into_boxed_slice(),
        textures: textures.into_boxed_slice(),
        skeletons: Box::new([]),
        skins: Box::new([]),
        clips: Box::new([]),
        humanoid: None,
        spring_chains: Box::new([]),
    })
}

fn normalize_grouped(grouped: &mut [(String, Primitive3d)]) {
    let mut bounds = Aabb3::EMPTY;
    for (_, p) in grouped.iter() {
        if let Some(a) = p.aabb() {
            bounds.merge(a);
        }
    }
    if !bounds.is_valid() {
        return;
    }
    let center = bounds.center();
    let mut radius = 0.0f32;
    for (_, p) in grouped.iter() {
        for &v in &p.positions {
            radius = radius.max(v.distance(center));
        }
    }
    if radius.is_finite() && radius > 1e-6 {
        for (_, p) in grouped.iter_mut() {
            for v in p.positions.iter_mut() {
                *v = (*v - center) / radius;
            }
        }
    }
}

fn parse_mtl(
    bytes: &[u8],
    resolve_sidecar: Option<ResourceResolver<'_>>,
    materials: &mut Vec<Material3d>,
    material_index: &mut HashMap<String, usize>,
    textures: &mut Vec<Texture3d>,
    texture_index: &mut HashMap<String, usize>,
) {
    let reader = Cursor::new(bytes);
    let mut current: Option<usize> = None;
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut fields = trimmed.split_whitespace();
        let Some(tag) = fields.next() else { continue };
        match tag {
            "newmtl" => {
                let name = trimmed["newmtl".len()..].trim();
                if !name.is_empty() {
                    let idx = *material_index.entry(name.to_owned()).or_insert_with(|| {
                        let i = materials.len();
                        materials.push(Material3d {
                            name: name.into(),
                            ..Material3d::default()
                        });
                        i
                    });
                    current = Some(idx);
                }
            }
            "Kd" => {
                if let (Some(idx), Some(r), Some(g), Some(b)) = (
                    current,
                    fields.next().and_then(|s| s.parse::<f32>().ok()),
                    fields.next().and_then(|s| s.parse::<f32>().ok()),
                    fields.next().and_then(|s| s.parse::<f32>().ok()),
                ) {
                    let a = materials[idx].base_color.a;
                    materials[idx].base_color = Color::new(r, g, b, a);
                }
            }
            "Ke" => {
                if let (Some(idx), Some(r), Some(g), Some(b)) = (
                    current,
                    fields.next().and_then(|s| s.parse::<f32>().ok()),
                    fields.next().and_then(|s| s.parse::<f32>().ok()),
                    fields.next().and_then(|s| s.parse::<f32>().ok()),
                ) {
                    materials[idx].emissive = Vec3::new(r, g, b);
                }
            }
            "d" => {
                if let (Some(idx), Some(d)) =
                    (current, fields.next().and_then(|s| s.parse::<f32>().ok()))
                {
                    let a = d.clamp(0.0, 1.0);
                    materials[idx].base_color.a = a;
                    if a < 0.999 {
                        materials[idx].alpha_mode = AlphaMode::Blend;
                    }
                }
            }
            "Tr" => {
                if let (Some(idx), Some(tr)) =
                    (current, fields.next().and_then(|s| s.parse::<f32>().ok()))
                {
                    let a = (1.0 - tr).clamp(0.0, 1.0);
                    materials[idx].base_color.a = a;
                    if a < 0.999 {
                        materials[idx].alpha_mode = AlphaMode::Blend;
                    }
                }
            }
            "Pr" => {
                if let (Some(idx), Some(r)) =
                    (current, fields.next().and_then(|s| s.parse::<f32>().ok()))
                {
                    materials[idx].roughness = r.clamp(0.0, 1.0);
                }
            }
            "Pm" => {
                if let (Some(idx), Some(m)) =
                    (current, fields.next().and_then(|s| s.parse::<f32>().ok()))
                {
                    materials[idx].metallic = m.clamp(0.0, 1.0);
                }
            }
            "Ns" => {
                if let (Some(idx), Some(ns)) =
                    (current, fields.next().and_then(|s| s.parse::<f32>().ok()))
                {
                    // Convert Phong shininess to approximate GGX roughness.
                    materials[idx].roughness = (2.0 / (ns.max(0.0) + 2.0)).sqrt().clamp(0.04, 1.0);
                }
            }
            "map_Kd" | "map_Bump" | "bump" | "norm" => {
                let Some(idx) = current else { continue };
                let Some(path) = fields.last() else { continue };
                let srgb = tag == "map_Kd";
                if let Some(tex_idx) =
                    load_sidecar_texture(path, srgb, resolve_sidecar, textures, texture_index)
                {
                    if tag == "map_Kd" {
                        materials[idx].base_color_texture = Some(TextureRef::simple(tex_idx));
                    } else {
                        materials[idx].normal_texture = Some(TextureRef::simple(tex_idx));
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(any(feature = "gltf", feature = "fbx"))]
fn load_sidecar_texture(
    path: &str,
    srgb: bool,
    resolve_sidecar: Option<ResourceResolver<'_>>,
    textures: &mut Vec<Texture3d>,
    texture_index: &mut HashMap<String, usize>,
) -> Option<usize> {
    if let Some(&existing) = texture_index.get(path) {
        return Some(existing);
    }
    let resolver = resolve_sidecar?;
    let bytes = resolver(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    let idx = textures.len();
    textures.push(Texture3d {
        name: path.into(),
        width,
        height,
        srgb,
        rgba8: Arc::from(img.into_raw()),
    });
    texture_index.insert(path.to_owned(), idx);
    Some(idx)
}

#[cfg(not(any(feature = "gltf", feature = "fbx")))]
fn load_sidecar_texture(
    _path: &str,
    _srgb: bool,
    _resolve_sidecar: Option<ResourceResolver<'_>>,
    _textures: &mut Vec<Texture3d>,
    _texture_index: &mut HashMap<String, usize>,
) -> Option<usize> {
    None
}

fn parse_f32(token: Option<&str>, line: usize, label: &str) -> Result<f32, Ika3dError> {
    let raw = token.ok_or_else(|| Ika3dError::new(format!("OBJ line {line}: missing {label}")))?;
    let v = raw
        .parse::<f32>()
        .map_err(|_| Ika3dError::new(format!("OBJ line {line}: invalid {label} `{raw}`")))?;
    if !v.is_finite() {
        return Err(Ika3dError::new(format!(
            "OBJ line {line}: {label} must be finite"
        )));
    }
    Ok(v)
}

fn parse_face_vertex(
    token: &str,
    line: usize,
    v_len: usize,
    vt_len: usize,
    vn_len: usize,
) -> Result<VertexKey, Ika3dError> {
    let mut parts = token.split('/');
    let v = resolve_index(parts.next().unwrap_or(""), v_len, line, "vertex")?;
    let vt = parts
        .next()
        .filter(|s| !s.is_empty())
        .map(|s| resolve_index(s, vt_len, line, "uv"))
        .transpose()?;
    let vn = parts
        .next()
        .filter(|s| !s.is_empty())
        .map(|s| resolve_index(s, vn_len, line, "normal"))
        .transpose()?;
    Ok(VertexKey { v, vt, vn })
}

fn resolve_index(raw: &str, len: usize, line: usize, label: &str) -> Result<usize, Ika3dError> {
    let idx = raw
        .parse::<i64>()
        .map_err(|_| Ika3dError::new(format!("OBJ line {line}: invalid {label} `{raw}`")))?;
    if idx == 0 {
        return Err(Ika3dError::new(format!(
            "OBJ line {line}: zero {label} index"
        )));
    }
    let resolved = if idx > 0 {
        usize::try_from(idx - 1).ok()
    } else {
        usize::try_from(idx.unsigned_abs())
            .ok()
            .and_then(|m| len.checked_sub(m))
    };
    resolved
        .filter(|&i| i < len)
        .ok_or_else(|| Ika3dError::new(format!("OBJ line {line}: {label} `{raw}` out of range")))
}
