macro_rules! map_enum {
    ($value:expr, $src:path => $dst:path { $($variant:ident),+ $(,)? }) => {
        match $value {
            $(<$src>::$variant => <$dst>::$variant,)+
        }
    };
}

mod environment;
pub mod hw_rt;
mod math;
mod raster;
pub use environment::{DecodedEnvironment, load_environment};

use std::{fmt, sync::Arc};

use panko::{Color, Mat4, Vec3};
use shrimply_asset::{Asset, AssetSnapshot};

pub use math::software_bvh;
pub use shrimply_transform_3d::Projection as SceneProjection;

include!(concat!(env!("OUT_DIR"), "/slang_bindings.rs"));

pub const MAX_SCENE_LIGHTS: usize = 32;
pub const MAX_SCENE_GROUNDS: usize = 32;

#[derive(Debug)]
pub struct Render3dError(String);

impl Render3dError {
    pub(crate) fn message(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Render3dError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Render3dError {}

#[derive(Clone, Debug)]
pub struct PointLightParams {
    pub position: Vec3,
    pub color_linear: Color,
    pub intensity: f32,
    pub range: f32,
    pub radius: f32,
}

#[derive(Clone, Debug)]
pub struct SunLightParams {
    pub rotation_degrees: Vec3,
    pub color_linear: Color,
    pub intensity: f32,
    pub angular_radius_degrees: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroundShape {
    Infinite,
    Square,
}

#[derive(Clone, Debug)]
pub struct GroundParams {
    pub shape: GroundShape,
    pub size: f32,
    pub composite_enabled: bool,
    pub intensity: f32,
    pub position: Vec3,
    pub rotation_degrees: Vec3,
    pub opacity: f32,
    pub shadow_strength: f32,
    pub reflection: f32,
    pub roughness: f32,
}

#[derive(Clone, Debug)]
pub struct SurfaceMaterialParams {
    pub base_color_linear: Color,
    pub metallic: f32,
    pub roughness: f32,
    normal_mode: obj::NormalMode,
    pbr: obj::PbrSettings,
    identity: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct SceneRenderParams {
    pub scene: shrimply_scene_3d::ResolvedObjScene,
    pub render_quality: obj::RenderQuality,
    pub denoising: shrimply_scene_3d::DenoisingMethod,
    pub shading_model: obj::ShadingModel,
    pub toon_outline_mode: obj::OutlineMode,
    pub toon_outline_method: obj::OutlineMethod,
    pub point_lights: Vec<PointLightParams>,
    pub sun_lights: Vec<SunLightParams>,
    pub grounds: Vec<GroundParams>,
}

pub(crate) fn map_normal_mode(mode: shrimply_scene_3d::NormalMode) -> obj::NormalMode {
    map_enum!(mode, shrimply_scene_3d::NormalMode => obj::NormalMode {
        Smooth, Spherical, PnTriangle, Flat
    })
}

impl From<&shrimply_scene_3d::ResolvedObjScene> for SceneRenderParams {
    fn from(scene: &shrimply_scene_3d::ResolvedObjScene) -> Self {
        use shrimply_scene_3d::{ShadingModel, ToonOutlineMethod, ToonOutlineMode};
        let (mat, sr) = (&scene.material, &scene.shadow_receiver);
        Self {
            scene: scene.clone(),
            render_quality: obj::RenderQuality::Final,
            denoising: mat.denoising,
            shading_model: map_enum!(mat.shading_model, ShadingModel => obj::ShadingModel {
                Pbr, Toon, Depth
            }),
            toon_outline_mode: map_enum!(mat.toon.outline.mode, ToonOutlineMode => obj::OutlineMode {
                Off, Silhouette, SilhouetteAndCreases
            }),
            toon_outline_method: map_enum!(mat.toon.outline.method, ToonOutlineMethod => obj::OutlineMethod {
                RayTraced, Fresnel, Hybrid, Sobel, RobertsCross, DifferenceOfGaussians, RegionBoundary
            }),
            point_lights: Vec::new(),
            sun_lights: Vec::new(),
            grounds: sr
                .enabled
                .then_some(GroundParams {
                    shape: GroundShape::Infinite,
                    size: 0.0,
                    composite_enabled: sr.composite_enabled,
                    intensity: sr.intensity,
                    position: sr.position,
                    rotation_degrees: sr.rotation_degrees,
                    opacity: sr.opacity,
                    shadow_strength: sr.shadow_strength,
                    reflection: sr.reflection,
                    roughness: sr.roughness,
                })
                .into_iter()
                .collect(),
        }
    }
}

impl From<&shrimply_scene_3d::ResolvedObjScene> for SurfaceMaterialParams {
    fn from(scene: &shrimply_scene_3d::ResolvedObjScene) -> Self {
        let m = &scene.material;
        let base_color_linear = m.base_color.to_linear();
        let normal_mode = map_normal_mode(m.normal_mode);
        let mut pbr = math::pbr_settings(m, obj::RenderQuality::Final);
        pbr.path_tracing = obj::PathTracingMode::Off;
        pbr.denoising = 0;
        pbr.transmission = m.transmission.clamp(0.0, 1.0);
        let c = base_color_linear.to_array();
        let mut identity: Vec<u32> = [
            c[0],
            c[1],
            c[2],
            c[3],
            m.metallic,
            m.roughness,
            pbr.subsurface,
            pbr.clearcoat,
            pbr.sheen,
            pbr.transmission,
            pbr.ior,
        ]
        .into_iter()
        .map(f32::to_bits)
        .collect();
        identity.extend([normal_mode as u32, pbr.light_sampling_quality as u32]);
        Self {
            base_color_linear,
            metallic: m.metallic,
            roughness: m.roughness,
            normal_mode,
            pbr,
            identity,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct SceneIdentity {
    sources: Vec<AssetSnapshot>,
    geometry: Vec<u32>,
    transforms: Vec<[u32; 16]>,
    materials: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct MeshGeometry {
    pub vertex_offsets: [u32; 2],
    pub primitive_counts: [u32; 2],
    pub opaque: [bool; 2],
    pub geometry_count: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct AccelerationInstance {
    pub geometry_index: u32,
    pub transform: [f32; 16],
}

pub struct ObjRenderSession {
    source_identity: Option<AssetSnapshot>,
    identity: SceneIdentity,
    mesh: Arc<shrimply_scene_3d::ObjMesh>,
    raster_atlas: Arc<std::sync::OnceLock<Result<ika::gpu::canvas::Bitmap, String>>>,
    materials: Arc<[obj::ComputeMaterial]>,
    pub center: Vec3,
    pub radius: f32,
    geometries: Vec<MeshGeometry>,
    acceleration_instances: Vec<AccelerationInstance>,
    mesh_instances: Vec<obj::MeshInstance>,
}

pub struct SceneObject<'a> {
    pub session: &'a ObjRenderSession,
    pub transform: shrimply_scene_3d::ResolvedTransform3d,
    pub material: SurfaceMaterialParams,
}

pub struct PreparedFrame {
    pub session: Arc<ObjRenderSession>,
    pub params: SceneRenderParams,
    pub uniforms: obj::SceneUniforms,
    projection: ika::scene_3d::Projection,
    pub environment: Option<AssetSnapshot>,
    pub width: u32,
    pub height: u32,
}

impl PreparedFrame {
    pub fn is_rasterized(&self) -> bool {
        self.params.scene.renderer == shrimply_scene_3d::SceneRenderer::Rasterization
    }

    pub fn new(
        session: Arc<ObjRenderSession>,
        params: SceneRenderParams,
        [width, height]: [u32; 2],
    ) -> Result<Self, String> {
        let (uniforms, projection) =
            math::resolve_scene_uniforms(width, height, &params).map_err(|e| e.to_string())?;
        let environment = if params.scene.renderer == shrimply_scene_3d::SceneRenderer::RayTracing {
            params
                .scene
                .environment
                .file
                .as_ref()
                .map(Asset::snapshot)
                .transpose()
                .map_err(|e| e.to_string())?
        } else {
            None
        };
        Ok(Self {
            session,
            params,
            uniforms,
            projection,
            environment,
            width,
            height,
        })
    }
}

fn is_opaque(material: &shrimply_scene_3d::MeshMaterial, force_any_hit: bool) -> bool {
    !force_any_hit && material.flags[1] == 0
}

impl ObjRenderSession {
    fn single_mesh(
        source_identity: Option<AssetSnapshot>,
        identity: SceneIdentity,
        mesh: shrimply_scene_3d::ObjMesh,
    ) -> Self {
        let materials = mesh
            .materials
            .iter()
            .map(|material| reflected_material(material, [0; 4], Default::default()))
            .collect();
        let vertex_count = mesh.positions.len() as u32;
        Self {
            source_identity,
            identity,
            raster_atlas: Default::default(),
            center: mesh.source_center,
            radius: mesh.source_radius,
            mesh: Arc::new(mesh),
            materials,
            geometries: vec![MeshGeometry {
                vertex_offsets: [0, 0],
                primitive_counts: [vertex_count / 3, 0],
                opaque: [false, false],
                geometry_count: 1,
            }],
            acceleration_instances: vec![AccelerationInstance {
                geometry_index: 0,
                transform: Mat4::IDENTITY.to_cols_array(),
            }],
            mesh_instances: vec![obj::MeshInstance {
                model: Mat4::IDENTITY.to_cols_array(),
                normal: Mat4::IDENTITY.to_cols_array(),
                geometry_offsets: [0; 4],
            }],
        }
    }

    pub fn load(asset: &Asset) -> Result<Self, Render3dError> {
        let identity = asset.snapshot().map_err(Render3dError::message)?;
        let mut sources = vec![identity.clone()];
        let mesh = shrimply_scene_3d::load_model_tracked(&identity, &mut sources)
            .map_err(Render3dError::message)?;
        let scene_identity = SceneIdentity {
            sources,
            ..Default::default()
        };
        Ok(Self::single_mesh(Some(identity), scene_identity, mesh))
    }

    /// Build a render session (supporting both Rasterization and compute RayTracing)
    /// directly from a canonical `ika-3d-core::SceneAsset` and optional KineFX/physics `Pose`.
    pub fn from_scene_asset(
        geometry: Vec<u32>,
        asset: &shrimply_scene_3d::ika_3d_core::SceneAsset,
        pose: Option<&shrimply_scene_3d::ika_3d_core::Pose>,
        convert_to_yup: bool,
        normalize_unit_sphere: bool,
    ) -> Result<Self, Render3dError> {
        let mesh = shrimply_scene_3d::obj_mesh_from_scene_asset(
            asset,
            pose,
            convert_to_yup,
            normalize_unit_sphere,
        )
        .map_err(Render3dError::message)?;
        Ok(Self::generated(geometry, mesh))
    }

    pub fn generated(geometry: Vec<u32>, mesh: shrimply_scene_3d::ObjMesh) -> Self {
        Self::single_mesh(
            None,
            SceneIdentity {
                geometry,
                ..Default::default()
            },
            mesh,
        )
    }

    pub fn compose(objects: &[SceneObject<'_>]) -> Result<Self, Render3dError> {
        Self::compose_with(objects, SceneIdentity::for_objects(objects), None)
    }

    pub fn compose_with(
        objects: &[SceneObject<'_>],
        identity: SceneIdentity,
        previous: Option<&Self>,
    ) -> Result<Self, Render3dError> {
        let previous = previous.filter(|p| p.identity.same_geometry(&identity));

        let mut unique_geometry: Vec<(&ObjRenderSession, bool)> = Vec::new();
        let mut object_geometry_indices = Vec::with_capacity(objects.len());
        for object in objects {
            let force_any_hit = object.material.pbr.transmission > 0.0;
            let index = unique_geometry
                .iter()
                .position(|(existing, existing_any_hit)| {
                    *existing_any_hit == force_any_hit
                        && existing.identity == object.session.identity
                })
                .unwrap_or_else(|| {
                    unique_geometry.push((object.session, force_any_hit));
                    unique_geometry.len() - 1
                });
            object_geometry_indices.push(index);
        }
        let layout = panko::math::atlas::Atlas::pack(
            unique_geometry.iter().map(|(session, _)| {
                let atlas = &session.mesh.texture_atlas;
                [atlas.width, atlas.height]
            }),
            0,
            u32::MAX,
        )
        .map_err(Render3dError::message)?;
        let (mesh, geometries, raster_atlas) = if let Some(previous) = previous {
            (
                previous.mesh.clone(),
                previous.geometries.clone(),
                previous.raster_atlas.clone(),
            )
        } else {
            let total_vertices: usize = unique_geometry
                .iter()
                .map(|(session, _)| session.mesh.positions.len())
                .sum::<usize>()
                .max(3);
            let mut positions = Vec::with_capacity(total_vertices);
            let mut normals = Vec::with_capacity(total_vertices);
            let mut tangents = Vec::with_capacity(total_vertices);
            let mut tex_coords_0 = Vec::with_capacity(total_vertices);
            let mut tex_coords_1 = Vec::with_capacity(total_vertices);
            let mut colors = Vec::with_capacity(total_vertices);
            macro_rules! push_range {
                ($mesh:expr, $range:expr) => {{
                    let r = $range;
                    positions.extend_from_slice(&$mesh.positions[r.clone()]);
                    normals.extend_from_slice(&$mesh.normals[r.clone()]);
                    tangents.extend_from_slice(&$mesh.tangents[r.clone()]);
                    tex_coords_0.extend_from_slice(&$mesh.tex_coords_0[r.clone()]);
                    tex_coords_1.extend_from_slice(&$mesh.tex_coords_1[r.clone()]);
                    colors.extend_from_slice(&$mesh.colors[r]);
                }};
            }
            let mut geometries = Vec::with_capacity(unique_geometry.len().max(1));

            let [atlas_width, atlas_height] = layout.size;
            let mut atlas_pixels =
                vec![Color::<u8>::WHITE; layout.pixels().map_err(Render3dError::message)?];
            for (&(session, force_any_hit), &[atlas_x, atlas_y, ..]) in
                unique_geometry.iter().zip(&layout.tiles)
            {
                let mesh = &session.mesh;
                let count = mesh.positions.len();
                if count != mesh.materials.len() * 3
                    || [
                        mesh.normals.len(),
                        mesh.tangents.len(),
                        mesh.tex_coords_0.len(),
                        mesh.tex_coords_1.len(),
                        mesh.colors.len(),
                    ]
                    .into_iter()
                    .any(|len| len != count)
                {
                    return Err(Render3dError::message(
                        "3D mesh attribute and material counts do not match",
                    ));
                }
                let mut geometry = MeshGeometry {
                    vertex_offsets: [0; 2],
                    primitive_counts: [0; 2],
                    opaque: [false; 2],
                    geometry_count: 0,
                };
                let uniform_opaque = mesh
                    .materials
                    .first()
                    .map(|m| is_opaque(m, force_any_hit))
                    .filter(|&first| {
                        mesh.materials
                            .iter()
                            .all(|m| is_opaque(m, force_any_hit) == first)
                    });
                for opaque in [true, false] {
                    if uniform_opaque.is_some_and(|u| u != opaque) {
                        continue;
                    }
                    let vertex_offset = u32::try_from(positions.len())
                        .map_err(|_| Render3dError::message("3D vertex offset overflow"))?;
                    let primitive_count = if uniform_opaque.is_some() {
                        push_range!(mesh, 0..count);
                        u32::try_from(mesh.materials.len())
                            .map_err(|_| Render3dError::message("3D primitive count overflow"))?
                    } else {
                        let mut prims = 0_u32;
                        for (tri, material) in mesh.materials.iter().enumerate() {
                            if is_opaque(material, force_any_hit) == opaque {
                                push_range!(mesh, tri * 3..tri * 3 + 3);
                                prims = prims.checked_add(1).ok_or_else(|| {
                                    Render3dError::message("3D primitive count overflow")
                                })?;
                            }
                        }
                        prims
                    };
                    if primitive_count > 0 {
                        let slot = geometry.geometry_count as usize;
                        geometry.vertex_offsets[slot] = vertex_offset;
                        geometry.primitive_counts[slot] = primitive_count;
                        geometry.opaque[slot] = opaque;
                        geometry.geometry_count += 1;
                    }
                }
                if geometry.geometry_count == 0 {
                    return Err(Render3dError::message("3D object has no triangles"));
                }
                geometries.push(geometry);

                let src = &mesh.texture_atlas;
                let rw = src.width as usize;
                if rw > 0 {
                    for (y, row) in src
                        .pixels
                        .chunks_exact(rw)
                        .take(src.height as usize)
                        .enumerate()
                    {
                        let dst = (atlas_y as usize + y) * atlas_width as usize + atlas_x as usize;
                        atlas_pixels[dst..dst + rw].copy_from_slice(row);
                    }
                }
            }

            if positions.is_empty() {
                positions.extend([
                    [-1.0, -1.0, -1_000_000.0, 1.0],
                    [1.0, -1.0, -1_000_000.0, 1.0],
                    [0.0, 1.0, -1_000_000.0, 1.0],
                ]);
                normals.extend([[0.0, 0.0, 1.0, 0.0]; 3]);
                tangents.extend([[1.0, 0.0, 0.0, 1.0]; 3]);
                tex_coords_0.extend([[0.0; 4]; 3]);
                tex_coords_1.extend([[0.0; 4]; 3]);
                colors.extend([Color::WHITE; 3]);
                geometries.push(MeshGeometry {
                    vertex_offsets: [0, 0],
                    primitive_counts: [1, 0],
                    opaque: [false, false],
                    geometry_count: 1,
                });
            }

            let mesh = shrimply_scene_3d::ObjMesh {
                positions,
                normals,
                tangents,
                tex_coords_0,
                tex_coords_1,
                colors,
                materials: Vec::new(),
                texture_atlas: shrimply_scene_3d::TextureAtlas {
                    pixels: atlas_pixels,
                    width: atlas_width,
                    height: atlas_height,
                },
                face_normals: Vec::new(),
                triangles: Vec::new(),
                source_center: Vec3::ZERO,
                source_radius: 1.0,
            };
            (Arc::new(mesh), geometries, Default::default())
        };
        let mut transforms = Vec::with_capacity(objects.len());
        for object in objects {
            let transform = object.transform.matrix();
            if !transform.is_finite() || !transform.inverse().is_finite() {
                return Err(Render3dError::message("3D object transform is not finite"));
            }
            transforms.push(transform);
        }
        let (center, radius) =
            match previous.filter(|p| p.identity.transforms == identity.transforms) {
                Some(p) => (p.center, p.radius),
                None => streaming_bounds(objects, &transforms, &mesh.positions)?,
            };
        let normalization =
            Mat4::from_scale(Vec3::splat(radius.recip())) * Mat4::from_translation(-center);
        let total_materials: usize = objects
            .iter()
            .map(|o| o.session.mesh.materials.len())
            .sum::<usize>()
            .max(1);
        let cached_materials = previous.filter(|p| p.identity.materials == identity.materials);
        let mut reflected_materials = Vec::with_capacity(if cached_materials.is_some() {
            0
        } else {
            total_materials
        });
        let mut next_material = 0u32;
        let mut acceleration_instances = Vec::with_capacity(objects.len().max(1));
        let mut mesh_instances = Vec::with_capacity(objects.len().max(1));

        for ((object, &transform), geometry_index) in
            objects.iter().zip(&transforms).zip(object_geometry_indices)
        {
            let geometry = geometries[geometry_index];
            let force_any_hit = object.material.pbr.transmission > 0.0;
            let material_offset = next_material;
            next_material = next_material
                .checked_add(geometry.primitive_counts.iter().sum())
                .ok_or_else(|| Render3dError::message("3D material offset overflow"))?;
            if cached_materials.is_none() {
                for &opaque in &geometry.opaque[..geometry.geometry_count as usize] {
                    for source in &object.session.mesh.materials {
                        if is_opaque(source, force_any_hit) != opaque {
                            continue;
                        }
                        let mut material = *source;
                        for mapping in [
                            &mut material.base_color_texture,
                            &mut material.metallic_roughness_texture,
                            &mut material.normal_texture,
                        ] {
                            mapping.atlas = layout.region(geometry_index, mapping.atlas);
                        }
                        material.base_color_factor *= object.material.base_color_linear;
                        material.metallic_roughness_normal_alpha[0] *= object.material.metallic;
                        material.metallic_roughness_normal_alpha[1] *= object.material.roughness;
                        material.flags[0] = 1;
                        material.flags[3] = 1;
                        reflected_materials.push(reflected_material(
                            &material,
                            [object.material.normal_mode as u32, 0, 0, 0],
                            object.material.pbr,
                        ));
                    }
                }
            }
            let local_to_scene = normalization * transform;
            let normal = local_to_scene.inverse().transpose();
            if !local_to_scene.is_finite() || !normal.is_finite() {
                return Err(Render3dError::message("3D object transform is not finite"));
            }
            acceleration_instances.push(AccelerationInstance {
                geometry_index: geometry_index as u32,
                transform: local_to_scene.to_cols_array(),
            });
            mesh_instances.push(obj::MeshInstance {
                model: local_to_scene.to_cols_array(),
                normal: normal.to_cols_array(),
                geometry_offsets: [
                    geometry.vertex_offsets[0],
                    material_offset,
                    geometry.vertex_offsets[1],
                    material_offset + geometry.primitive_counts[0],
                ],
            });
        }
        if objects.is_empty() {
            let mut material = shrimply_scene_3d::MeshMaterial::default();
            material.base_color_factor.a = 0.0;
            material.flags = [1, 2, 0, 0];
            reflected_materials.push(reflected_material(&material, [0; 4], Default::default()));
            acceleration_instances.push(AccelerationInstance {
                geometry_index: 0,
                transform: normalization.to_cols_array(),
            });
            mesh_instances.push(obj::MeshInstance {
                model: normalization.to_cols_array(),
                normal: normalization.inverse().transpose().to_cols_array(),
                geometry_offsets: [0; 4],
            });
        }

        Ok(Self {
            source_identity: None,
            identity,
            raster_atlas,
            center,
            radius,
            mesh,
            materials: cached_materials
                .map_or_else(|| reflected_materials.into(), |p| p.materials.clone()),
            geometries,
            acceleration_instances,
            mesh_instances,
        })
    }

    pub fn matches_asset(&self, asset: &Asset) -> Result<bool, Render3dError> {
        Ok(self.source_identity.as_ref()
            == Some(&asset.snapshot().map_err(Render3dError::message)?)
            && self
                .identity
                .sources
                .iter()
                .skip(1)
                .all(AssetSnapshot::is_current))
    }

    pub fn identity(&self) -> &SceneIdentity {
        &self.identity
    }

    pub fn mesh_instances(&self) -> &[obj::MeshInstance] {
        &self.mesh_instances
    }

    pub fn geometries(&self) -> &[MeshGeometry] {
        &self.geometries
    }

    pub fn acceleration_instances(&self) -> &[AccelerationInstance] {
        &self.acceleration_instances
    }

    pub fn mesh(&self) -> &shrimply_scene_3d::ObjMesh {
        &self.mesh
    }

    pub fn materials(&self) -> &[obj::ComputeMaterial] {
        &self.materials
    }

    pub fn compute_vertices(&self) -> Vec<obj::ComputeVertex> {
        (0..self.mesh.positions.len())
            .map(|i| {
                let (uv0, uv1) = (self.mesh.tex_coords_0[i], self.mesh.tex_coords_1[i]);
                obj::ComputeVertex {
                    position: self.mesh.positions[i],
                    normal: self.mesh.normals[i],
                    tangent: self.mesh.tangents[i],
                    tex_coords: [uv0[0], uv0[1], uv1[0], uv1[1]],
                    color: self.mesh.colors[i].to_array(),
                }
            })
            .collect()
    }

    pub fn texture_atlas(&self) -> &shrimply_scene_3d::TextureAtlas {
        &self.mesh.texture_atlas
    }
}

impl SceneIdentity {
    pub fn same_geometry(&self, other: &Self) -> bool {
        self.sources == other.sources && self.geometry == other.geometry
    }
    pub fn same_materials(&self, other: &Self) -> bool {
        self.same_geometry(other) && self.materials == other.materials
    }
    pub fn same_instances(&self, other: &Self) -> bool {
        self.same_geometry(other) && self.transforms == other.transforms
    }

    pub fn for_objects(objects: &[SceneObject<'_>]) -> Self {
        let sources = objects
            .iter()
            .flat_map(|object| object.session.identity.sources.iter().cloned())
            .collect();
        let mut geometry = Vec::new();
        let mut transforms = Vec::with_capacity(objects.len());
        let mut materials = Vec::new();
        for object in objects {
            let source = &object.session.identity;
            geometry.extend([
                source.sources.len() as u32,
                source.geometry.len() as u32,
                u32::from(object.material.pbr.transmission > 0.),
            ]);
            geometry.extend_from_slice(&source.geometry);
            transforms.push(object.transform.matrix().to_cols_array().map(f32::to_bits));
            materials.extend_from_slice(&object.material.identity);
        }
        Self {
            sources,
            geometry,
            transforms,
            materials,
        }
    }
}

fn streaming_bounds(
    objects: &[SceneObject<'_>],
    transforms: &[Mat4],
    fallback_positions: &[[f32; 4]],
) -> Result<(Vec3, f32), Render3dError> {
    let has_object_points = objects.iter().any(|o| !o.session.mesh.positions.is_empty());
    let for_each_point = |visit: &mut dyn FnMut(Vec3)| {
        if has_object_points {
            for (object, &transform) in objects.iter().zip(transforms) {
                for &p in &object.session.mesh.positions {
                    visit(transform.transform_point3(math::point3(p)));
                }
            }
        } else {
            for &p in fallback_positions {
                visit(math::point3(p));
            }
        }
    };
    let (mut minimum, mut maximum) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for_each_point(&mut |point| {
        minimum = minimum.min(point);
        maximum = maximum.max(point);
    });
    let center = (minimum + maximum) * 0.5;
    let mut radius_sq = 0.0_f32;
    for_each_point(&mut |point| radius_sq = radius_sq.max(point.distance_squared(center)));
    let radius = radius_sq.sqrt().max(f32::EPSILON);
    if !center.is_finite() || !radius.is_finite() {
        return Err(Render3dError::message(
            "combined 3D scene bounds are not finite",
        ));
    }
    Ok((center, radius))
}

fn reflected_material(
    material: &shrimply_scene_3d::MeshMaterial,
    surface: [u32; 4],
    pbr: obj::PbrSettings,
) -> obj::ComputeMaterial {
    let map_tex = |m: shrimply_scene_3d::TextureMapping| obj::TextureMapping {
        atlas: m.atlas,
        transform: m.transform,
        settings: m.settings,
        rotation_filter: m.rotation_filter,
    };
    obj::ComputeMaterial {
        base_color: material.base_color_factor.to_array(),
        metallic_roughness_normal_alpha: material.metallic_roughness_normal_alpha,
        flags: material.flags,
        base_color_texture: map_tex(material.base_color_texture),
        metallic_roughness_texture: map_tex(material.metallic_roughness_texture),
        normal_texture: map_tex(material.normal_texture),
        surface,
        pbr: obj::ComputePbr::new(
            [
                pbr.path_tracing as u32,
                pbr.light_sampling_quality as u32,
                pbr.render_quality as u32,
                pbr.denoising,
            ],
            [pbr.subsurface, pbr.clearcoat, pbr.sheen, pbr.transmission],
            pbr.ior,
            pbr._padding,
        ),
    }
}

pub fn validate_scene(width: u32, height: u32, p: &SceneRenderParams) -> Result<(), Render3dError> {
    if width == 0 || height == 0 {
        return Err(Render3dError::message(
            "scene canvas dimensions must be nonzero",
        ));
    }
    if p.point_lights.len() > MAX_SCENE_LIGHTS || p.sun_lights.len() > MAX_SCENE_LIGHTS {
        return Err(Render3dError::message(format!(
            "a scene supports at most {MAX_SCENE_LIGHTS} point lights and {MAX_SCENE_LIGHTS} suns"
        )));
    }
    if p.grounds.len() > MAX_SCENE_GROUNDS {
        return Err(Render3dError::message(format!(
            "a scene supports at most {MAX_SCENE_GROUNDS} grounds"
        )));
    }
    let (m, c, mat, env) = (
        &p.scene.model,
        &p.scene.camera,
        &p.scene.material,
        &p.scene.environment,
    );
    let (t, o) = (&mat.toon, &mat.toon.outline);
    let vecs_ok = [
        m.position,
        m.rotation_degrees,
        m.scale,
        c.position,
        c.rotation_degrees,
        env.rotation_degrees,
    ]
    .iter()
    .all(|v| v.is_finite());
    let scalars_ok = [
        c.vertical_fov_degrees,
        c.orthographic_height,
        c.focus_distance,
        c.background_distance,
        c.background_intensity,
        c.f_stop,
        c.exposure_ev,
        mat.metallic,
        mat.roughness,
        mat.subsurface,
        mat.clearcoat,
        mat.sheen,
        mat.transmission,
        mat.ior,
        t.bands,
        t.color_levels,
        t.kuwahara_radius,
        t.kuwahara_strength,
        t.shadow_strength,
        t.shadow_darkest_tone,
        t.shadow_dot_size,
        t.shadow_dot_density,
        t.shadow_dot_distribution_randomness,
        t.shadow_dot_size_randomness,
        t.shadow_line_direction_degrees,
        t.shadow_line_width,
        t.shadow_line_density,
        t.shadow_line_distribution_randomness,
        t.shadow_line_width_randomness,
        t.shadow_pattern_softness,
        t.shadow_crosshatch_angle_degrees,
        t.shadow_crosshatch_max_directions,
        t.rim_strength,
        t.rim_power,
        t.specular_size,
        t.specular_strength,
        o.width,
        o.opacity,
        o.depth_threshold,
        o.normal_angle_degrees,
        o.dog_inner_radius,
        o.dog_radius_ratio,
        o.dog_threshold,
        o.dog_sharpness,
        o.offset_variation,
        o.width_variation,
        o.offset_frequency,
        o.width_frequency,
        o.aggressiveness,
        o.noise_evolution,
        env.intensity,
    ]
    .iter()
    .all(|v| v.is_finite());
    let lists_ok = p.point_lights.iter().all(|l| {
        l.position.is_finite()
            && l.color_linear.is_finite()
            && [l.intensity, l.range, l.radius]
                .iter()
                .all(|v| v.is_finite())
    }) && p.sun_lights.iter().all(|l| {
        l.rotation_degrees.is_finite()
            && l.color_linear.is_finite()
            && [l.intensity, l.angular_radius_degrees]
                .iter()
                .all(|v| v.is_finite())
    }) && p.grounds.iter().all(|g| {
        g.position.is_finite()
            && g.rotation_degrees.is_finite()
            && [
                g.size,
                g.intensity,
                g.opacity,
                g.shadow_strength,
                g.reflection,
                g.roughness,
            ]
            .iter()
            .all(|v| v.is_finite())
    });
    if !(vecs_ok && scalars_ok && lists_ok) {
        return Err(Render3dError::message(
            "scene contains a non-finite evaluated value",
        ));
    }
    if m.scale.abs().min_element() <= f32::EPSILON {
        return Err(Render3dError::message("model scale must be nonzero"));
    }
    Ok(())
}
