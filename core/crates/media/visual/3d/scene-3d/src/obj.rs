//! Unified `ObjMesh` / atlas layout and adapter from `ika-3d-core::SceneAsset` (+ optional `Pose`).
//! Replaces the legacy duplicated OBJ and GLB loaders; all 3D formats (OBJ+MTL, glTF/GLB/VRM,
//! Mixamo FBX via `ufbx`, OpenUSD `.usd`/`.usda`/`.usdc`/`.usdz`) flow through `ika-3d-core`.

use ika_3d_core::asset::{AlphaMode, Material3d, SceneAsset, Texture3d, TextureRef, WrapMode};
use ika_3d_core::import::{ImportOptions, load_bytes, load_path};
use ika_3d_core::math::zup_to_yup_mat4;
use ika_3d_core::pose::{Pose, evaluate_scene_primitives};
use panko::{Color, Mat3, Mat4, Vec3};
use shrimply_asset::AssetSnapshot;

const TEXTURE_GUTTER: u32 = 1;

#[derive(Clone, Debug)]
pub struct ObjMesh {
    pub positions: Vec<[f32; 4]>,
    pub normals: Vec<[f32; 4]>,
    pub tangents: Vec<[f32; 4]>,
    pub tex_coords_0: Vec<[f32; 4]>,
    pub tex_coords_1: Vec<[f32; 4]>,
    pub colors: Vec<Color>,
    pub materials: Vec<MeshMaterial>,
    pub texture_atlas: TextureAtlas,
    pub face_normals: Vec<[f32; 4]>,
    pub triangles: Vec<[u32; 4]>,
    pub source_center: Vec3,
    pub source_radius: f32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct MeshMaterial {
    pub base_color_factor: Color,
    pub metallic_roughness_normal_alpha: [f32; 4],
    pub flags: [u32; 4],
    pub base_color_texture: TextureMapping,
    pub metallic_roughness_texture: TextureMapping,
    pub normal_texture: TextureMapping,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct TextureMapping {
    pub atlas: [f32; 4],
    pub transform: [f32; 4],
    pub settings: [u32; 4],
    pub rotation_filter: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct TextureAtlas {
    pub pixels: Vec<Color<u8>>,
    pub width: u32,
    pub height: u32,
}

impl Default for TextureAtlas {
    fn default() -> Self {
        Self {
            pixels: vec![Color::WHITE],
            width: 1,
            height: 1,
        }
    }
}

impl Default for MeshMaterial {
    fn default() -> Self {
        Self {
            base_color_factor: Color::WHITE,
            metallic_roughness_normal_alpha: [1.0, 1.0, 1.0, 0.0],
            flags: [0; 4],
            base_color_texture: TextureMapping::default(),
            metallic_roughness_texture: TextureMapping::default(),
            normal_texture: TextureMapping::default(),
        }
    }
}

/// Load any supported 3D model (`obj`, `glb`, `gltf`, `vrm`, `fbx`, `usd`, `usda`, `usdc`, `usdz`)
/// as a canonical Z-up meters `ika_3d_core::SceneAsset`.
pub fn load_scene_asset(asset: &AssetSnapshot) -> Result<SceneAsset, String> {
    let path = asset.path();
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let ext = path.extension().and_then(|s| s.to_str());
    let loaded = if asset.asset().has_bound_reader() {
        let bytes = asset.read()?;
        load_bytes(&bytes, name, ext, ImportOptions::default(), None)
    } else {
        load_path(path, ImportOptions::default())
    }
    .map_err(|e| format!("could not load {}: {e}", path.display()))?;
    asset.verify_current()?;
    Ok(loaded)
}

/// Convert any `ika_3d_core::SceneAsset` (optionally deformed by a KineFX/physics `Pose`)
/// into the flat GPU triangle/atlas `ObjMesh` consumed by `ika-3d`'s ray-tracer & rasterizer.
pub fn obj_mesh_from_scene_asset(
    asset: &SceneAsset,
    pose: Option<&Pose>,
    convert_to_yup: bool,
    normalize_unit_sphere: bool,
) -> Result<ObjMesh, String> {
    let (texture_atlas, atlas_regions) = pack_textures(&asset.textures)?;
    let basis = if convert_to_yup {
        zup_to_yup_mat4()
    } else {
        Mat4::IDENTITY
    };

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut tangents = Vec::new();
    let mut tex_coords_0 = Vec::new();
    let mut tex_coords_1 = Vec::new();
    let mut colors = Vec::new();
    let mut materials = Vec::new();
    let mut face_normals = Vec::new();
    let mut triangles = Vec::new();

    for eval in evaluate_scene_primitives(asset, pose, false) {
        let world = basis * eval.node_world;
        let nmat = world.normal_matrix();
        let linear = Mat3::from_mat4(world);
        let det_sign = if linear.determinant() < 0.0 {
            -1.0
        } else {
            1.0
        };
        let prim = eval.primitive;
        let pos_slice = eval.positions();
        let nrm_slice = eval.normals();
        let tan_slice = eval.tangents();
        {
            let mat = prim
                .material
                .and_then(|mi| asset.materials.get(mi))
                .map(|m| convert_material(m, &atlas_regions))
                .unwrap_or_default();

            for tri in prim.indices.chunks_exact(3) {
                let idxs = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                if idxs.iter().any(|&i| i >= pos_slice.len()) {
                    continue;
                }
                let wp = idxs.map(|i| world.transform_point3(pos_slice[i]));
                let Some(fnrm) = (wp[1] - wp[0]).cross(wp[2] - wp[0]).try_normalize() else {
                    continue;
                };
                let first = u32::try_from(positions.len())
                    .map_err(|_| "3D model vertex count exceeds GPU limits".to_owned())?;
                for c in 0..3 {
                    let i = idxs[c];
                    let wn = nrm_slice
                        .get(i)
                        .map(|&n| (nmat * n).try_normalize().unwrap_or(fnrm))
                        .unwrap_or(fnrm);
                    let wt = tan_slice
                        .get(i)
                        .map(|t| {
                            let d = (linear * Vec3::new(t.x, t.y, t.z)).normalize_or_zero();
                            [d.x, d.y, d.z, t.w * det_sign]
                        })
                        .unwrap_or([1.0, 0.0, 0.0, 1.0]);
                    positions.push(wp[c].extend(1.0).to_array());
                    normals.push(wn.extend(0.0).to_array());
                    tangents.push(wt);
                    tex_coords_0.push(
                        prim.uv0
                            .get(i)
                            .map(|uv| [uv.x, uv.y, 0.0, 0.0])
                            .unwrap_or([0.0; 4]),
                    );
                    tex_coords_1.push(
                        prim.uv1
                            .get(i)
                            .map(|uv| [uv.x, uv.y, 0.0, 0.0])
                            .unwrap_or([0.0; 4]),
                    );
                    colors.push(prim.colors.get(i).copied().unwrap_or(Color::WHITE));
                }
                face_normals.push(fnrm.extend(0.0).to_array());
                triangles.push([first, first + 1, first + 2, 0]);
                materials.push(mat);
            }
        }
    }

    if triangles.is_empty() {
        return Err("3D model contains no nondegenerate triangles".into());
    }

    let first = Vec3::new(positions[0][0], positions[0][1], positions[0][2]);
    let (min, max) = positions
        .iter()
        .skip(1)
        .fold((first, first), |(lo, hi), p| {
            let v = Vec3::new(p[0], p[1], p[2]);
            (lo.min(v), hi.max(v))
        });
    let center = (min + max) * 0.5;
    let radius = positions
        .iter()
        .map(|p| Vec3::new(p[0], p[1], p[2]).distance(center))
        .fold(0.0f32, f32::max);
    if !radius.is_finite() || radius <= 0.0 {
        return Err("3D model has a zero-radius bounding sphere".into());
    }
    if normalize_unit_sphere {
        for p in &mut positions {
            let v = (Vec3::new(p[0], p[1], p[2]) - center) / radius;
            *p = v.extend(1.0).to_array();
        }
    }

    Ok(ObjMesh {
        positions,
        normals,
        tangents,
        tex_coords_0,
        tex_coords_1,
        colors,
        materials,
        texture_atlas,
        face_normals,
        triangles,
        source_center: center,
        source_radius: radius,
    })
}

fn convert_material(mat: &Material3d, atlas_regions: &[[f32; 4]]) -> MeshMaterial {
    let map_ref = |r: Option<TextureRef>| {
        r.and_then(|tr| {
            let atlas = *atlas_regions.get(tr.texture)?;
            let wrap = |w: WrapMode| match w {
                WrapMode::ClampToEdge => 0u32,
                WrapMode::MirroredRepeat => 1,
                WrapMode::Repeat => 2,
            };
            Some(TextureMapping {
                atlas,
                transform: [tr.offset.x, tr.offset.y, tr.scale.x, tr.scale.y],
                settings: [
                    1,
                    u32::from(tr.uv_set.min(1)),
                    wrap(tr.wrap_u),
                    wrap(tr.wrap_v),
                ],
                rotation_filter: [tr.rotation, u32::from(tr.nearest) as f32, 0.0, 0.0],
            })
        })
        .unwrap_or_default()
    };
    let alpha_cutoff = if mat.alpha_mode == AlphaMode::Mask {
        mat.alpha_cutoff
    } else {
        0.0
    };
    MeshMaterial {
        base_color_factor: mat.base_color,
        metallic_roughness_normal_alpha: [
            mat.metallic,
            mat.roughness,
            mat.normal_scale,
            alpha_cutoff,
        ],
        flags: [
            1,
            match mat.alpha_mode {
                AlphaMode::Opaque => 0,
                AlphaMode::Mask => 1,
                AlphaMode::Blend => 2,
            },
            u32::from(mat.double_sided),
            0,
        ],
        base_color_texture: map_ref(mat.base_color_texture),
        metallic_roughness_texture: map_ref(mat.metallic_roughness_texture),
        normal_texture: map_ref(mat.normal_texture),
    }
}

fn pack_textures(textures: &[Texture3d]) -> Result<(TextureAtlas, Vec<[f32; 4]>), String> {
    if textures.is_empty() {
        return Ok((TextureAtlas::default(), Vec::new()));
    }
    let area = textures
        .iter()
        .try_fold(0u64, |acc, t| {
            acc.checked_add(
                u64::from(t.width + 2 * TEXTURE_GUTTER) * u64::from(t.height + 2 * TEXTURE_GUTTER),
            )
        })
        .ok_or("texture atlas dimensions overflow")?;
    let widest = textures
        .iter()
        .map(|t| t.width + 2 * TEXTURE_GUTTER)
        .max()
        .unwrap_or(1);
    let target_w = widest.max((area as f64).sqrt().ceil() as u32);
    let mut placements = Vec::with_capacity(textures.len());
    let (mut x, mut y, mut row_h, mut used_w) = (0u32, 0u32, 0u32, 0u32);
    for t in textures {
        let pw = t.width + 2 * TEXTURE_GUTTER;
        let ph = t.height + 2 * TEXTURE_GUTTER;
        if x > 0 && x + pw > target_w {
            y += row_h;
            x = 0;
            row_h = 0;
        }
        placements.push((x + TEXTURE_GUTTER, y + TEXTURE_GUTTER));
        x += pw;
        used_w = used_w.max(x);
        row_h = row_h.max(ph);
    }
    let width = used_w.max(1);
    let height = (y + row_h).max(1);
    let total = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| "texture atlas is too large")?;
    let mut pixels = vec![Color::TRANSPARENT; total];
    let mut regions = Vec::with_capacity(textures.len());
    for (tex, (left, top)) in textures.iter().zip(placements) {
        if tex.width == 0 || tex.height == 0 {
            regions.push([0.0; 4]);
            continue;
        }
        for ty in top - TEXTURE_GUTTER..=top + tex.height {
            for tx in left - TEXTURE_GUTTER..=left + tex.width {
                let sx = tx.saturating_sub(left).min(tex.width - 1);
                let sy = ty.saturating_sub(top).min(tex.height - 1);
                let base = ((sy * tex.width + sx) * 4) as usize;
                let px = if base + 3 < tex.rgba8.len() {
                    Color::new(
                        tex.rgba8[base],
                        tex.rgba8[base + 1],
                        tex.rgba8[base + 2],
                        tex.rgba8[base + 3],
                    )
                } else {
                    Color::WHITE
                };
                pixels[(ty * width + tx) as usize] = px;
            }
        }
        regions.push([
            left as f32 / width as f32,
            top as f32 / height as f32,
            tex.width as f32 / width as f32,
            tex.height as f32 / height as f32,
        ]);
    }
    Ok((
        TextureAtlas {
            pixels,
            width,
            height,
        },
        regions,
    ))
}
