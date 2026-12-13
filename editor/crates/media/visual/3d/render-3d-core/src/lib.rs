mod environment;
mod math;
pub use environment::{
    DecodedEnvironment, load_environment, load_environment as decode_environment,
};

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use panko::{Color, Mat4, Vec3};
use shrimply_asset::{Asset, AssetSnapshot};

pub use math::{SoftwareBvhNode, resolve_scene_uniforms, software_bvh};
pub use shrimply_transform_3d::Projection as SceneProjection;

include!(concat!(env!("OUT_DIR"), "/slang_bindings.rs"));

#[repr(C)]
pub struct ComputePbr {
    pub modes: [u32; 4],
    pub surface: [f32; 4],
    pub ior: f32,
    pub padding: [f32; 3],
}

#[repr(C, align(16))]
pub struct ComputeMaterial {
    pub base_color: [f32; 4],
    pub metallic_roughness_normal_alpha: [f32; 4],
    pub flags: [u32; 4],
    pub base_color_texture: obj::TextureMapping,
    pub metallic_roughness_texture: obj::TextureMapping,
    pub normal_texture: obj::TextureMapping,
    pub surface: [u32; 4],
    pub pbr: ComputePbr,
}

impl From<&obj::MeshMaterial> for ComputeMaterial {
    fn from(material: &obj::MeshMaterial) -> Self {
        Self {
            base_color: material.base_color_factor,
            metallic_roughness_normal_alpha: material.metallic_roughness_normal_alpha,
            flags: material.flags,
            base_color_texture: material.base_color_texture,
            metallic_roughness_texture: material.metallic_roughness_texture,
            normal_texture: material.normal_texture,
            surface: material.surface,
            pbr: ComputePbr {
                modes: [
                    material.pbr.path_tracing as u32,
                    material.pbr.light_sampling_quality as u32,
                    material.pbr.render_quality as u32,
                    material.pbr.denoising,
                ],
                surface: [
                    material.pbr.subsurface,
                    material.pbr.clearcoat,
                    material.pbr.sheen,
                    material.pbr.transmission,
                ],
                ior: material.pbr.ior,
                padding: material.pbr._padding,
            },
        }
    }
}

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
    pub model_position: Vec3,
    pub model_anchor: Vec3,
    pub model_rotation_degrees: Vec3,
    pub model_rotation_order: shrimply_scene_3d::RotationOrder,
    pub model_scale: Vec3,
    pub camera_projection: SceneProjection,
    pub anti_aliasing: obj::AntiAliasing,
    pub camera_position: Vec3,
    pub camera_rotation_degrees: Vec3,
    pub vertical_fov_degrees: f32,
    pub orthographic_height: f32,
    pub focus_distance: f32,
    pub background_distance: f32,
    pub background_plane_enabled: bool,
    pub background_intensity: f32,
    pub background_address_mode: shrimply_scene_3d::BackgroundAddressMode,
    pub f_stop: f32,
    pub exposure_ev: f32,
    pub base_color_linear: Color,
    pub metallic: f32,
    pub roughness: f32,
    pub subsurface: f32,
    pub clearcoat: f32,
    pub sheen: f32,
    pub transmission: f32,
    pub ior: f32,
    pub path_tracing: obj::PathTracingMode,
    pub light_sampling_quality: obj::LightSamplingQuality,
    pub denoising: shrimply_scene_3d::DenoisingMethod,
    pub render_quality: obj::RenderQuality,
    pub normal_mode: obj::NormalMode,
    pub shading_model: obj::ShadingModel,
    pub toon_bands: f32,
    pub toon_texture_filter: obj::ToonTextureFilter,
    pub toon_color_levels: f32,
    pub toon_kuwahara_radius: f32,
    pub toon_kuwahara_strength: f32,
    pub toon_shadow_kind: obj::ToonShadowKind,
    pub toon_shadow_color_linear: Color,
    pub toon_shadow_strength: f32,
    pub toon_shadow_darkest_tone: f32,
    pub toon_shadow_dot_size: f32,
    pub toon_shadow_dot_density: f32,
    pub toon_shadow_dot_distribution_randomness: f32,
    pub toon_shadow_dot_size_randomness: f32,
    pub toon_shadow_line_direction_degrees: f32,
    pub toon_shadow_line_width: f32,
    pub toon_shadow_line_density: f32,
    pub toon_shadow_line_distribution_randomness: f32,
    pub toon_shadow_line_width_randomness: f32,
    pub toon_shadow_pattern_softness: f32,
    pub toon_shadow_crosshatch_angle_degrees: f32,
    pub toon_shadow_crosshatch_max_directions: f32,
    pub toon_rim_color_linear: Color,
    pub toon_rim_strength: f32,
    pub toon_rim_power: f32,
    pub toon_specular_size: f32,
    pub toon_specular_strength: f32,
    pub toon_outline_mode: obj::OutlineMode,
    pub toon_outline_method: obj::OutlineMethod,
    pub toon_outline_quality: obj::OutlineQuality,
    pub toon_outline_color_linear: Color,
    pub toon_outline_width: f32,
    pub toon_outline_opacity: f32,
    pub toon_outline_depth_threshold: f32,
    pub toon_outline_normal_angle_degrees: f32,
    pub toon_outline_dog_inner_radius: f32,
    pub toon_outline_dog_radius_ratio: f32,
    pub toon_outline_dog_threshold: f32,
    pub toon_outline_dog_sharpness: f32,
    pub toon_outline_offset_variation: f32,
    pub toon_outline_width_variation: f32,
    pub toon_outline_offset_frequency: f32,
    pub toon_outline_width_frequency: f32,
    pub toon_outline_aggressiveness: f32,
    pub toon_outline_noise_seed: u32,
    pub toon_outline_noise_evolution: f32,
    pub point_lights: Vec<PointLightParams>,
    pub sun_lights: Vec<SunLightParams>,
    pub grounds: Vec<GroundParams>,
    pub ground_shading_model: obj::ShadingModel,
    pub ground_toon_shadow_kind: obj::ToonShadowKind,
    pub ground_toon_shadow_color_linear: Color,
    pub ground_toon_shadow_strength: f32,
    pub shadow_receiver_enabled: bool,
    pub ground_composite_enabled: bool,
    pub ground_intensity: f32,
    pub shadow_receiver_position: Vec3,
    pub shadow_receiver_rotation_degrees: Vec3,
    pub shadow_receiver_opacity: f32,
    pub ground_shadow_strength: f32,
    pub ground_reflection: f32,
    pub ground_roughness: f32,
    pub environment_source: shrimply_scene_3d::EnvironmentSource,
    pub environment_file: Option<Asset>,
    pub environment_solid_color_linear: Color,
    pub environment_rotation_degrees: Vec3,
    pub environment_intensity: f32,
}

impl SceneRenderParams {
    pub fn uniforms(&self, width: u32, height: u32) -> Result<obj::SceneUniforms, Render3dError> {
        resolve_scene_uniforms(width, height, self)
    }
}

macro_rules! map_enum {
    ($value:expr, $src:path => $dst:path { $($variant:ident),+ $(,)? }) => {
        match $value {
            $(<$src>::$variant => <$dst>::$variant,)+
        }
    };
}

impl From<&shrimply_scene_3d::ResolvedObjScene> for SceneRenderParams {
    fn from(scene: &shrimply_scene_3d::ResolvedObjScene) -> Self {
        use shrimply_scene_3d::{
            AntiAliasing, LightSamplingQuality, NormalMode, PathTracingMode, ShadingModel,
            ToonOutlineMethod, ToonOutlineMode, ToonOutlineQuality, ToonShadowKind,
            ToonTextureFilter,
        };
        let (m, c, mat, sr, env) = (
            &scene.model,
            &scene.camera,
            &scene.material,
            &scene.shadow_receiver,
            &scene.environment,
        );
        let (t, o) = (&mat.toon, &mat.toon.outline);
        let shading_model = map_enum!(mat.shading_model, ShadingModel => obj::ShadingModel {
            Pbr, Toon, Depth
        });
        let toon_shadow_kind = map_enum!(t.shadow_kind, ToonShadowKind => obj::ToonShadowKind {
            Solid, Dots, Lines, Crosshatch
        });
        let toon_shadow_color_linear = t.shadow_color.to_linear();
        Self {
            model_position: m.position,
            model_anchor: m.anchor,
            model_rotation_degrees: m.rotation_degrees,
            model_rotation_order: m.rotation_order,
            model_scale: m.scale,
            camera_projection: c.projection,
            anti_aliasing: map_enum!(c.anti_aliasing, AntiAliasing => obj::AntiAliasing {
                None, RotatedGrid2x, Grid4x, Stochastic8x
            }),
            camera_position: c.position,
            camera_rotation_degrees: c.rotation_degrees,
            vertical_fov_degrees: c.vertical_fov_degrees,
            orthographic_height: c.orthographic_height,
            focus_distance: c.focus_distance,
            background_distance: c.background_distance,
            background_plane_enabled: c.background_plane_enabled,
            background_intensity: c.background_intensity,
            background_address_mode: c.background_address_mode,
            f_stop: c.f_stop,
            exposure_ev: c.exposure_ev,
            base_color_linear: mat.base_color.to_linear(),
            metallic: mat.metallic,
            roughness: mat.roughness,
            subsurface: mat.subsurface,
            clearcoat: mat.clearcoat,
            sheen: mat.sheen,
            transmission: mat.transmission,
            ior: mat.ior,
            path_tracing: map_enum!(mat.path_tracing, PathTracingMode => obj::PathTracingMode {
                Off, Samples1, Samples2, Preview, Samples8, Quality, Samples32, Samples64, Samples128
            }),
            light_sampling_quality: map_enum!(mat.light_sampling_quality, LightSamplingQuality => obj::LightSamplingQuality {
                Rays1, Rays2, Standard, High, Ultra, Rays32, Rays64
            }),
            denoising: mat.denoising,
            render_quality: obj::RenderQuality::Final,
            normal_mode: map_enum!(mat.normal_mode, NormalMode => obj::NormalMode {
                Smooth, Spherical, PnTriangle, Flat
            }),
            shading_model,
            toon_bands: t.bands,
            toon_texture_filter: map_enum!(t.texture_filter, ToonTextureFilter => obj::ToonTextureFilter {
                Direct, Kuwahara
            }),
            toon_color_levels: t.color_levels,
            toon_kuwahara_radius: t.kuwahara_radius,
            toon_kuwahara_strength: t.kuwahara_strength,
            toon_shadow_kind,
            toon_shadow_color_linear,
            toon_shadow_strength: t.shadow_strength,
            toon_shadow_darkest_tone: t.shadow_darkest_tone,
            toon_shadow_dot_size: t.shadow_dot_size,
            toon_shadow_dot_density: t.shadow_dot_density,
            toon_shadow_dot_distribution_randomness: t.shadow_dot_distribution_randomness,
            toon_shadow_dot_size_randomness: t.shadow_dot_size_randomness,
            toon_shadow_line_direction_degrees: t.shadow_line_direction_degrees,
            toon_shadow_line_width: t.shadow_line_width,
            toon_shadow_line_density: t.shadow_line_density,
            toon_shadow_line_distribution_randomness: t.shadow_line_distribution_randomness,
            toon_shadow_line_width_randomness: t.shadow_line_width_randomness,
            toon_shadow_pattern_softness: t.shadow_pattern_softness,
            toon_shadow_crosshatch_angle_degrees: t.shadow_crosshatch_angle_degrees,
            toon_shadow_crosshatch_max_directions: t.shadow_crosshatch_max_directions,
            toon_rim_color_linear: t.rim_color.to_linear(),
            toon_rim_strength: t.rim_strength,
            toon_rim_power: t.rim_power,
            toon_specular_size: t.specular_size,
            toon_specular_strength: t.specular_strength,
            toon_outline_mode: map_enum!(o.mode, ToonOutlineMode => obj::OutlineMode {
                Off, Silhouette, SilhouetteAndCreases
            }),
            toon_outline_method: map_enum!(o.method, ToonOutlineMethod => obj::OutlineMethod {
                RayTraced, Fresnel, Hybrid, Sobel, RobertsCross, DifferenceOfGaussians, RegionBoundary
            }),
            toon_outline_quality: map_enum!(o.quality, ToonOutlineQuality => obj::OutlineQuality {
                Standard, High, Ultra
            }),
            toon_outline_color_linear: o.color.to_linear(),
            toon_outline_width: o.width,
            toon_outline_opacity: o.opacity,
            toon_outline_depth_threshold: o.depth_threshold,
            toon_outline_normal_angle_degrees: o.normal_angle_degrees,
            toon_outline_dog_inner_radius: o.dog_inner_radius,
            toon_outline_dog_radius_ratio: o.dog_radius_ratio,
            toon_outline_dog_threshold: o.dog_threshold,
            toon_outline_dog_sharpness: o.dog_sharpness,
            toon_outline_offset_variation: o.offset_variation,
            toon_outline_width_variation: o.width_variation,
            toon_outline_offset_frequency: o.offset_frequency,
            toon_outline_width_frequency: o.width_frequency,
            toon_outline_aggressiveness: o.aggressiveness,
            toon_outline_noise_seed: o.noise_seed.round().clamp(0.0, u32::MAX as f32) as u32,
            toon_outline_noise_evolution: o.noise_evolution,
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
            ground_shading_model: shading_model,
            ground_toon_shadow_kind: toon_shadow_kind,
            ground_toon_shadow_color_linear: toon_shadow_color_linear,
            ground_toon_shadow_strength: t.shadow_strength,
            shadow_receiver_enabled: sr.enabled,
            ground_composite_enabled: sr.composite_enabled,
            ground_intensity: sr.intensity,
            shadow_receiver_position: sr.position,
            shadow_receiver_rotation_degrees: sr.rotation_degrees,
            shadow_receiver_opacity: sr.opacity,
            ground_shadow_strength: sr.shadow_strength,
            ground_reflection: sr.reflection,
            ground_roughness: sr.roughness,
            environment_source: env.source,
            environment_file: env.file.clone(),
            environment_solid_color_linear: env.solid_color.to_linear(),
            environment_rotation_degrees: env.rotation_degrees,
            environment_intensity: env.intensity,
        }
    }
}

impl From<&shrimply_scene_3d::ResolvedObjScene> for SurfaceMaterialParams {
    fn from(scene: &shrimply_scene_3d::ResolvedObjScene) -> Self {
        Self::from(&SceneRenderParams::from(scene))
    }
}

impl From<&SceneRenderParams> for SurfaceMaterialParams {
    fn from(params: &SceneRenderParams) -> Self {
        let mut pbr = math::pbr_settings(params);
        pbr.path_tracing = obj::PathTracingMode::Off;
        pbr.denoising = 0;
        pbr.transmission = params.transmission.clamp(0.0, 1.0);
        let c = params.base_color_linear.to_array();
        let identity = vec![
            c[0].to_bits(),
            c[1].to_bits(),
            c[2].to_bits(),
            c[3].to_bits(),
            params.metallic.to_bits(),
            params.roughness.to_bits(),
            pbr.subsurface.to_bits(),
            pbr.clearcoat.to_bits(),
            pbr.sheen.to_bits(),
            pbr.transmission.to_bits(),
            pbr.ior.to_bits(),
            params.normal_mode as u32,
        ];
        Self {
            base_color_linear: params.base_color_linear,
            metallic: params.metallic,
            roughness: params.roughness,
            normal_mode: params.normal_mode,
            pbr,
            identity,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SceneIdentity {
    sources: Vec<AssetSnapshot>,
    geometry: Vec<u32>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct GeometryIdentity(Vec<(SceneIdentity, bool)>);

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
    path: PathBuf,
    source_identity: Option<AssetSnapshot>,
    identity: SceneIdentity,
    geometry_identity: GeometryIdentity,
    mesh: shrimply_scene_3d::ObjMesh,
    materials: Vec<obj::MeshMaterial>,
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
    pub environment: Option<AssetSnapshot>,
    pub width: u32,
    pub height: u32,
}

impl ObjRenderSession {
    fn single_mesh(
        path: PathBuf,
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
            path,
            source_identity,
            geometry_identity: GeometryIdentity(vec![(identity.clone(), true)]),
            identity,
            mesh,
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
        let mesh = shrimply_scene_3d::load_model(&identity).map_err(Render3dError::message)?;
        let path = identity.path().to_path_buf();
        let scene_identity = SceneIdentity {
            sources: vec![identity.clone()],
            geometry: Vec::new(),
        };
        Ok(Self::single_mesh(path, Some(identity), scene_identity, mesh))
    }

    pub fn generated(
        label: impl Into<PathBuf>,
        geometry: Vec<u32>,
        mesh: shrimply_scene_3d::ObjMesh,
    ) -> Self {
        let scene_identity = SceneIdentity {
            sources: Vec::new(),
            geometry,
        };
        Self::single_mesh(label.into(), None, scene_identity, mesh)
    }

    pub fn compose(objects: &[SceneObject<'_>]) -> Result<Self, Render3dError> {
        let identity = SceneIdentity::for_objects(objects);
        let mut unique_geometry: Vec<(&ObjRenderSession, bool, (SceneIdentity, bool))> = Vec::new();
        let mut object_geometry_indices = Vec::with_capacity(objects.len());
        for object in objects {
            let force_any_hit = object.material.pbr.transmission > 0.0;
            let index = unique_geometry
                .iter()
                .position(|(_, existing_any_hit, (existing_id, _))| {
                    *existing_any_hit == force_any_hit && existing_id == &object.session.identity
                })
                .unwrap_or_else(|| {
                    let key = (object.session.identity.clone(), force_any_hit);
                    unique_geometry.push((object.session, force_any_hit, key));
                    unique_geometry.len() - 1
                });
            object_geometry_indices.push(index);
        }
        let mut geometry_identity = GeometryIdentity(
            unique_geometry
                .iter()
                .map(|(_, _, key)| key.clone())
                .collect(),
        );
        let total_vertices: usize = unique_geometry
            .iter()
            .map(|(session, _, _)| session.mesh.positions.len())
            .sum::<usize>()
            .max(3);
        let mut positions = Vec::with_capacity(total_vertices);
        let mut normals = Vec::with_capacity(total_vertices);
        let mut tangents = Vec::with_capacity(total_vertices);
        let mut tex_coords_0 = Vec::with_capacity(total_vertices);
        let mut tex_coords_1 = Vec::with_capacity(total_vertices);
        let mut colors = Vec::with_capacity(total_vertices);
        let mut geometries = Vec::with_capacity(unique_geometry.len().max(1));

        let atlas_width = unique_geometry
            .iter()
            .try_fold(0_u32, |width, (session, _, _)| {
                width.checked_add(session.mesh.texture_atlas.width)
            })
            .ok_or_else(|| Render3dError::message("combined material atlas width overflow"))?
            .max(1);
        let atlas_height = unique_geometry
            .iter()
            .map(|(session, _, _)| session.mesh.texture_atlas.height)
            .max()
            .unwrap_or(1)
            .max(1);
        let atlas_len = usize::try_from(u64::from(atlas_width) * u64::from(atlas_height))
            .map_err(|_| Render3dError::message("combined material atlas is too large"))?;
        let mut atlas_pixels = vec![Color::<u8>::WHITE; atlas_len];
        let mut atlas_x = 0_u32;
        let mut geometry_atlas_x = Vec::with_capacity(unique_geometry.len());

        for (session, force_any_hit, _) in &unique_geometry {
            let mesh = &session.mesh;
            let count = mesh.positions.len();
            if count != mesh.materials.len() * 3
                || mesh.normals.len() != count
                || mesh.tangents.len() != count
                || mesh.tex_coords_0.len() != count
                || mesh.tex_coords_1.len() != count
                || mesh.colors.len() != count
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
            let all_opaque = !*force_any_hit && mesh.materials.iter().all(|m| m.flags[1] == 0);
            let all_transparent =
                *force_any_hit || mesh.materials.iter().all(|m| m.flags[1] != 0);
            for opaque in [true, false] {
                if (opaque && all_transparent) || (!opaque && all_opaque) {
                    continue;
                }
                let vertex_offset = u32::try_from(positions.len())
                    .map_err(|_| Render3dError::message("3D vertex offset overflow"))?;
                let primitive_count = if all_opaque || all_transparent {
                    positions.extend_from_slice(&mesh.positions);
                    normals.extend_from_slice(&mesh.normals);
                    tangents.extend_from_slice(&mesh.tangents);
                    tex_coords_0.extend_from_slice(&mesh.tex_coords_0);
                    tex_coords_1.extend_from_slice(&mesh.tex_coords_1);
                    colors.extend_from_slice(&mesh.colors);
                    u32::try_from(mesh.materials.len())
                        .map_err(|_| Render3dError::message("3D primitive count overflow"))?
                } else {
                    let mut count = 0_u32;
                    for (triangle, material) in mesh.materials.iter().enumerate() {
                        if (!*force_any_hit && material.flags[1] == 0) != opaque {
                            continue;
                        }
                        let vertices = triangle * 3..triangle * 3 + 3;
                        positions.extend_from_slice(&mesh.positions[vertices.clone()]);
                        normals.extend_from_slice(&mesh.normals[vertices.clone()]);
                        tangents.extend_from_slice(&mesh.tangents[vertices.clone()]);
                        tex_coords_0.extend_from_slice(&mesh.tex_coords_0[vertices.clone()]);
                        tex_coords_1.extend_from_slice(&mesh.tex_coords_1[vertices.clone()]);
                        colors.extend_from_slice(&mesh.colors[vertices]);
                        count = count
                            .checked_add(1)
                            .ok_or_else(|| Render3dError::message("3D primitive count overflow"))?;
                    }
                    count
                };
                if primitive_count == 0 {
                    continue;
                }
                let slot = geometry.geometry_count as usize;
                geometry.vertex_offsets[slot] = vertex_offset;
                geometry.primitive_counts[slot] = primitive_count;
                geometry.opaque[slot] = opaque;
                geometry.geometry_count += 1;
            }
            if geometry.geometry_count == 0 {
                return Err(Render3dError::message("3D object has no triangles"));
            }
            geometries.push(geometry);
            geometry_atlas_x.push(atlas_x);

            let source_atlas = &mesh.texture_atlas;
            let row_width = source_atlas.width as usize;
            for y in 0..source_atlas.height {
                let source_start = usize::try_from(u64::from(y) * u64::from(source_atlas.width))
                    .map_err(|_| Render3dError::message("material atlas row overflow"))?;
                let target_start =
                    usize::try_from(u64::from(y) * u64::from(atlas_width) + u64::from(atlas_x))
                        .map_err(|_| {
                            Render3dError::message("combined material atlas row overflow")
                        })?;
                atlas_pixels[target_start..target_start + row_width]
                    .copy_from_slice(&source_atlas.pixels[source_start..source_start + row_width]);
            }
            atlas_x += source_atlas.width;
        }

        let mut transforms = Vec::with_capacity(objects.len());
        for object in objects {
            let transform = object_matrix(object.transform);
            if !transform.is_finite() || !transform.inverse().is_finite() {
                return Err(Render3dError::message("3D object transform is not finite"));
            }
            transforms.push(transform);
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
            geometry_identity = GeometryIdentity(vec![(identity.clone(), true)]);
        }

        let (center, radius) = streaming_bounds(objects, &transforms, &positions)?;
        let normalization =
            Mat4::from_scale(Vec3::splat(radius.recip())) * Mat4::from_translation(-center);
        let total_materials: usize = objects
            .iter()
            .map(|o| o.session.mesh.materials.len())
            .sum::<usize>()
            .max(1);
        let mut reflected_materials = Vec::with_capacity(total_materials);
        let mut acceleration_instances = Vec::with_capacity(objects.len().max(1));
        let mut mesh_instances = Vec::with_capacity(objects.len().max(1));

        for ((object, &transform), geometry_index) in objects
            .iter()
            .zip(&transforms)
            .zip(object_geometry_indices)
        {
            let geometry = geometries[geometry_index];
            let source_atlas = &object.session.mesh.texture_atlas;
            let force_any_hit = object.material.pbr.transmission > 0.0;
            let material_offset = u32::try_from(reflected_materials.len())
                .map_err(|_| Render3dError::message("3D material offset overflow"))?;
            let atlas_x = geometry_atlas_x[geometry_index];
            for &opaque in &geometry.opaque[..geometry.geometry_count as usize] {
                for source in &object.session.mesh.materials {
                    if (!force_any_hit && source.flags[1] == 0) != opaque {
                        continue;
                    }
                    let mut material = *source;
                    for mapping in [
                        &mut material.base_color_texture,
                        &mut material.metallic_roughness_texture,
                        &mut material.normal_texture,
                    ] {
                        remap_texture(
                            mapping,
                            atlas_x,
                            source_atlas.width,
                            source_atlas.height,
                            atlas_width,
                            atlas_height,
                        );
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
            source_center: center,
            source_radius: radius,
        };
        Ok(Self {
            path: identity.sources.first().map_or_else(
                || PathBuf::from("<empty 3D scene>"),
                |value| value.path().to_path_buf(),
            ),
            source_identity: None,
            identity,
            geometry_identity,
            mesh,
            materials: reflected_materials,
            geometries,
            acceleration_instances,
            mesh_instances,
        })
    }

    pub fn matches_asset(&self, asset: &Asset) -> Result<bool, Render3dError> {
        Ok(self.source_identity.as_ref()
            == Some(&asset.snapshot().map_err(Render3dError::message)?))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn identity(&self) -> &SceneIdentity {
        &self.identity
    }

    pub fn geometry_identity(&self) -> &GeometryIdentity {
        &self.geometry_identity
    }

    pub fn geometries(&self) -> &[MeshGeometry] {
        &self.geometries
    }

    pub fn acceleration_instances(&self) -> &[AccelerationInstance] {
        &self.acceleration_instances
    }

    pub fn mesh_instances(&self) -> &[obj::MeshInstance] {
        &self.mesh_instances
    }

    pub fn mesh(&self) -> &shrimply_scene_3d::ObjMesh {
        &self.mesh
    }

    pub fn positions(&self) -> &[[f32; 4]] {
        &self.mesh.positions
    }

    pub fn normals(&self) -> &[[f32; 4]] {
        &self.mesh.normals
    }

    pub fn tangents(&self) -> &[[f32; 4]] {
        &self.mesh.tangents
    }

    pub fn tex_coords_0(&self) -> &[[f32; 4]] {
        &self.mesh.tex_coords_0
    }

    pub fn tex_coords_1(&self) -> &[[f32; 4]] {
        &self.mesh.tex_coords_1
    }

    pub fn colors(&self) -> &[Color] {
        &self.mesh.colors
    }

    pub fn materials(&self) -> &[obj::MeshMaterial] {
        &self.materials
    }

    pub fn texture_atlas(&self) -> &shrimply_scene_3d::TextureAtlas {
        &self.mesh.texture_atlas
    }

    pub fn vertex_count(&self) -> u32 {
        self.mesh.positions.len() as u32
    }
}

impl SceneIdentity {
    pub fn for_objects(objects: &[SceneObject<'_>]) -> Self {
        let sources = objects
            .iter()
            .flat_map(|object| object.session.identity.sources.iter().cloned())
            .collect();
        let geometry_len: usize = objects
            .iter()
            .map(|o| o.session.identity.geometry.len() + 16 + o.material.identity.len())
            .sum();
        let mut geometry = Vec::with_capacity(geometry_len);
        for object in objects {
            geometry.extend_from_slice(&object.session.identity.geometry);
            geometry.extend(
                object_matrix(object.transform)
                    .to_cols_array()
                    .map(f32::to_bits),
            );
            geometry.extend_from_slice(&object.material.identity);
        }
        Self { sources, geometry }
    }
}

fn object_matrix(transform: shrimply_scene_3d::ResolvedTransform3d) -> Mat4 {
    math::model_matrix(
        transform.position,
        transform.anchor,
        transform.rotation_degrees,
        transform.rotation_order,
        transform.scale,
    )
}

fn streaming_bounds(
    objects: &[SceneObject<'_>],
    transforms: &[Mat4],
    fallback_positions: &[[f32; 4]],
) -> Result<(Vec3, f32), Render3dError> {
    let (mut minimum, mut maximum) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut has_object_points = false;
    for (object, &transform) in objects.iter().zip(transforms) {
        for &p in &object.session.mesh.positions {
            let point = transform.transform_point3(math::point3(p));
            minimum = minimum.min(point);
            maximum = maximum.max(point);
            has_object_points = true;
        }
    }
    if !has_object_points {
        for &p in fallback_positions {
            let point = math::point3(p);
            minimum = minimum.min(point);
            maximum = maximum.max(point);
        }
    }
    let center = (minimum + maximum) * 0.5;
    let mut radius_sq = 0.0_f32;
    if has_object_points {
        for (object, &transform) in objects.iter().zip(transforms) {
            for &p in &object.session.mesh.positions {
                radius_sq = radius_sq
                    .max(transform.transform_point3(math::point3(p)).distance_squared(center));
            }
        }
    } else {
        for &p in fallback_positions {
            radius_sq = radius_sq.max(math::point3(p).distance_squared(center));
        }
    }
    let radius = radius_sq.sqrt().max(f32::EPSILON);
    if !center.is_finite() || !radius.is_finite() {
        return Err(Render3dError::message(
            "combined 3D scene bounds are not finite",
        ));
    }
    Ok((center, radius))
}

fn remap_texture(
    mapping: &mut shrimply_scene_3d::TextureMapping,
    x: u32,
    source_width: u32,
    source_height: u32,
    width: u32,
    height: u32,
) {
    mapping.atlas = [
        (x as f32 + mapping.atlas[0] * source_width as f32) / width as f32,
        mapping.atlas[1] * source_height as f32 / height as f32,
        mapping.atlas[2] * source_width as f32 / width as f32,
        mapping.atlas[3] * source_height as f32 / height as f32,
    ];
}

fn reflected_texture_mapping(mapping: shrimply_scene_3d::TextureMapping) -> obj::TextureMapping {
    obj::TextureMapping {
        atlas: mapping.atlas,
        transform: mapping.transform,
        settings: mapping.settings,
        rotation_filter: mapping.rotation_filter,
    }
}

fn reflected_material(
    material: &shrimply_scene_3d::MeshMaterial,
    surface: [u32; 4],
    pbr: obj::PbrSettings,
) -> obj::MeshMaterial {
    obj::MeshMaterial {
        base_color_factor: material.base_color_factor.to_array(),
        metallic_roughness_normal_alpha: material.metallic_roughness_normal_alpha,
        flags: material.flags,
        base_color_texture: reflected_texture_mapping(material.base_color_texture),
        metallic_roughness_texture: reflected_texture_mapping(material.metallic_roughness_texture),
        normal_texture: reflected_texture_mapping(material.normal_texture),
        surface,
        pbr,
        toon: Default::default(),
    }
}

pub fn validate_scene(
    width: u32,
    height: u32,
    params: &SceneRenderParams,
) -> Result<(), Render3dError> {
    if width == 0 || height == 0 {
        return Err(Render3dError::message(
            "scene canvas dimensions must be nonzero",
        ));
    }
    if params.point_lights.len() > MAX_SCENE_LIGHTS || params.sun_lights.len() > MAX_SCENE_LIGHTS {
        return Err(Render3dError::message(format!(
            "a scene supports at most {MAX_SCENE_LIGHTS} point lights and {MAX_SCENE_LIGHTS} suns"
        )));
    }
    if params.grounds.len() > MAX_SCENE_GROUNDS {
        return Err(Render3dError::message(format!(
            "a scene supports at most {MAX_SCENE_GROUNDS} grounds"
        )));
    }
    let vecs_finite = [
        params.model_position,
        params.model_rotation_degrees,
        params.model_scale,
        params.camera_position,
        params.camera_rotation_degrees,
        params.shadow_receiver_position,
        params.shadow_receiver_rotation_degrees,
        params.environment_rotation_degrees,
    ]
    .iter()
    .all(|v| v.is_finite());
    let scalars_finite = [
        params.vertical_fov_degrees,
        params.orthographic_height,
        params.focus_distance,
        params.background_distance,
        params.f_stop,
        params.exposure_ev,
        params.metallic,
        params.roughness,
        params.subsurface,
        params.clearcoat,
        params.sheen,
        params.transmission,
        params.ior,
        params.toon_bands,
        params.toon_color_levels,
        params.toon_kuwahara_radius,
        params.toon_kuwahara_strength,
        params.toon_shadow_strength,
        params.toon_shadow_darkest_tone,
        params.toon_shadow_dot_size,
        params.toon_shadow_dot_density,
        params.toon_shadow_dot_distribution_randomness,
        params.toon_shadow_dot_size_randomness,
        params.toon_shadow_line_direction_degrees,
        params.toon_shadow_line_width,
        params.toon_shadow_line_density,
        params.toon_shadow_line_distribution_randomness,
        params.toon_shadow_line_width_randomness,
        params.toon_shadow_pattern_softness,
        params.toon_shadow_crosshatch_angle_degrees,
        params.toon_shadow_crosshatch_max_directions,
        params.toon_rim_strength,
        params.toon_rim_power,
        params.toon_specular_size,
        params.toon_specular_strength,
        params.toon_outline_width,
        params.toon_outline_opacity,
        params.toon_outline_depth_threshold,
        params.toon_outline_normal_angle_degrees,
        params.toon_outline_dog_inner_radius,
        params.toon_outline_dog_radius_ratio,
        params.toon_outline_dog_threshold,
        params.toon_outline_dog_sharpness,
        params.toon_outline_offset_variation,
        params.toon_outline_width_variation,
        params.toon_outline_offset_frequency,
        params.toon_outline_width_frequency,
        params.toon_outline_aggressiveness,
        params.toon_outline_noise_evolution,
        params.ground_toon_shadow_strength,
        params.shadow_receiver_opacity,
        params.ground_shadow_strength,
        params.ground_reflection,
        params.ground_roughness,
        params.ground_intensity,
        params.background_intensity,
        params.environment_intensity,
    ]
    .iter()
    .all(|v| v.is_finite());
    let colors_finite = [
        params.base_color_linear,
        params.environment_solid_color_linear,
        params.toon_shadow_color_linear,
        params.toon_rim_color_linear,
        params.toon_outline_color_linear,
        params.ground_toon_shadow_color_linear,
    ]
    .iter()
    .all(|c| c.is_finite());
    let lists_finite = params.point_lights.iter().all(|l| {
        l.position.is_finite()
            && l.color_linear.is_finite()
            && [l.intensity, l.range, l.radius].iter().all(|v| v.is_finite())
    }) && params.sun_lights.iter().all(|l| {
        l.rotation_degrees.is_finite()
            && l.color_linear.is_finite()
            && l.intensity.is_finite()
            && l.angular_radius_degrees.is_finite()
    }) && params.grounds.iter().all(|g| {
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
    if !(vecs_finite && scalars_finite && colors_finite && lists_finite) {
        return Err(Render3dError::message(
            "scene contains a non-finite evaluated value",
        ));
    }
    if params.model_scale.abs().min_element() <= f32::EPSILON {
        return Err(Render3dError::message("model scale must be nonzero"));
    }
    Ok(())
}
