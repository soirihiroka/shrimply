mod bvh;
pub use bvh::{SoftwareBvhNode, software_bvh};
use panko::{Color, Mat4, Quat, Vec3, math::camera};
use shrimply_scene_3d::RotationOrder;

use crate::{
    GroundShape, MAX_SCENE_GROUNDS, MAX_SCENE_LIGHTS, Render3dError, SceneProjection,
    SceneRenderParams, obj, validate_scene,
};

const AUTOMATIC_CLIP_MARGIN: f32 = 1.1;
const MIN_NEAR_PLANE: f32 = 0.001;
const MIN_ORTHOGRAPHIC_HEIGHT: f32 = 0.001;
const MIN_POINT_LIGHT_RANGE: f32 = 0.001;
const MIN_VERTICAL_FOV_DEGREES: f32 = 1.0;
const MAX_VERTICAL_FOV_DEGREES: f32 = 179.0;
const MAX_CAMERA_DISTANCE: f32 = 1_000_000.0;

#[inline]
pub(crate) fn point3(p: [f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

#[inline]
pub(crate) fn model_matrix(
    position: Vec3,
    anchor: Vec3,
    rotation_degrees: Vec3,
    rotation_order: RotationOrder,
    scale: Vec3,
) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        scale,
        shrimply_transform_3d::rotation(rotation_degrees, rotation_order),
        position,
    ) * Mat4::from_translation(-anchor)
}

#[inline]
fn xyz_rotation(degrees: Vec3) -> Quat {
    shrimply_transform_3d::rotation(degrees, RotationOrder::Xyz)
}

#[inline]
fn rgb_w(color: Color, w: f32) -> [f32; 4] {
    [color.r, color.g, color.b, w]
}

fn fill_array<T: Default, U, const N: usize>(items: &[U], f: impl Fn(&U) -> T) -> [T; N] {
    let mut array = std::array::from_fn(|_| T::default());
    for (slot, item) in array.iter_mut().zip(items) {
        *slot = f(item);
    }
    array
}

pub fn resolve_scene_uniforms(
    width: u32,
    height: u32,
    params: &SceneRenderParams,
) -> Result<obj::SceneUniforms, Render3dError> {
    validate_scene(width, height, params)?;

    let model = model_matrix(
        params.model_position,
        params.model_anchor,
        params.model_rotation_degrees,
        params.model_rotation_order,
        params.model_scale,
    );
    let model_inverse = model.inverse();
    if !model.is_finite() || !model_inverse.is_finite() {
        return Err(Render3dError::message(
            "scene model transform exceeds the renderable range",
        ));
    }
    let camera_world =
        shrimply_transform_3d::camera_world(params.camera_position, params.camera_rotation_degrees);
    let view = camera_world.inverse();
    let center_view = view.transform_point3(model.transform_point3(Vec3::ZERO));
    let radius = params.model_scale.abs().max_element();
    let near = (-center_view.z - radius * AUTOMATIC_CLIP_MARGIN).max(MIN_NEAR_PLANE);
    let far = (-center_view.z + radius * AUTOMATIC_CLIP_MARGIN).max(near + MIN_NEAR_PLANE);
    let aspect = width as f32 / height as f32;
    let vertical_fov_degrees = params
        .vertical_fov_degrees
        .clamp(MIN_VERTICAL_FOV_DEGREES, MAX_VERTICAL_FOV_DEGREES);
    let projection = match params.camera_projection {
        SceneProjection::Perspective => {
            camera::perspective(vertical_fov_degrees.to_radians(), aspect, [near, far])
        }
        SceneProjection::Orthographic => {
            let half_height = params
                .orthographic_height
                .clamp(MIN_ORTHOGRAPHIC_HEIGHT, MAX_CAMERA_DISTANCE)
                * 0.5;
            camera::orthographic(
                [-half_height * aspect, half_height * aspect],
                [-half_height, half_height],
                [near, far],
            )
        }
        SceneProjection::Equirectangular
        | SceneProjection::Cylindrical
        | SceneProjection::Fisheye => {
            camera::perspective(90.0f32.to_radians(), aspect, [near, far])
        }
    };
    let view_projection = projection * view;
    let inverse_view_projection = view_projection.inverse();
    if !view_projection.is_finite() || !inverse_view_projection.is_finite() {
        return Err(Render3dError::message(
            "scene camera transform exceeds the renderable range",
        ));
    }

    let point_lights = fill_array::<_, _, MAX_SCENE_LIGHTS>(&params.point_lights, |light| {
        obj::PointLight {
            position_radius: light.position.extend(light.radius.max(0.0)).to_array(),
            color_intensity: rgb_w(light.color_linear, light.intensity.max(0.0)),
            range_padding: [light.range.max(MIN_POINT_LIGHT_RANGE), 0.0, 0.0, 0.0],
        }
    });
    let sun_lights = fill_array::<_, _, MAX_SCENE_LIGHTS>(&params.sun_lights, |light| {
        let direction = xyz_rotation(light.rotation_degrees) * Vec3::NEG_Z;
        obj::SunLight {
            direction_angular_radius: direction
                .extend(light.angular_radius_degrees.clamp(0.0, 45.0).to_radians())
                .to_array(),
            color_intensity: rgb_w(light.color_linear, light.intensity.max(0.0)),
        }
    });
    let grounds = fill_array::<_, _, MAX_SCENE_GROUNDS>(&params.grounds, |ground| {
        let rot = xyz_rotation(ground.rotation_degrees);
        obj::Ground {
            position_opacity: ground
                .position
                .extend(ground.opacity.clamp(0.0, 1.0))
                .to_array(),
            basis_x_size: (rot * Vec3::X)
                .extend(ground.size.max(f32::EPSILON))
                .to_array(),
            normal_composite: (rot * Vec3::Y)
                .extend(u32::from(ground.composite_enabled) as f32)
                .to_array(),
            basis_z_intensity: (rot * Vec3::Z)
                .extend(ground.intensity.max(0.0))
                .to_array(),
            settings: [
                ground.reflection.clamp(0.0, 1.0),
                ground.shadow_strength.clamp(0.0, 1.0),
                ground.roughness.clamp(0.0, 1.0),
                match ground.shape {
                    GroundShape::Infinite => 0.0,
                    GroundShape::Square => 1.0,
                },
            ],
        }
    });

    let aperture_radius = match params.camera_projection {
        SceneProjection::Perspective if params.focus_distance > 0.0 => {
            let f_stop = params
                .f_stop
                .clamp(shrimply_scene_3d::MIN_F_STOP, shrimply_scene_3d::MAX_F_STOP);
            (shrimply_transform_3d::focal_length_mm(vertical_fov_degrees as f64) as f32 / 1_000.0)
                / (2.0 * f_stop)
        }
        _ => 0.0,
    }
    .max(0.0);
    let pbr = pbr_settings(params);
    let toon = toon_settings(params);

    Ok(obj::SceneUniforms {
        model: model.to_cols_array(),
        model_inverse: model_inverse.to_cols_array(),
        normal: model_inverse.transpose().to_cols_array(),
        camera_world: camera_world.to_cols_array(),
        view_projection: view_projection.to_cols_array(),
        inverse_view_projection: inverse_view_projection.to_cols_array(),
        environment_inverse_rotation: Mat4::from_quat(
            xyz_rotation(params.environment_rotation_degrees).inverse(),
        )
        .to_cols_array(),
        camera_position: params.camera_position.extend(1.0).to_array(),
        camera_lens: [
            params
                .focus_distance
                .clamp(MIN_NEAR_PLANE, MAX_CAMERA_DISTANCE),
            aperture_radius,
            match params.camera_projection {
                SceneProjection::Fisheye => {
                    params
                        .vertical_fov_degrees
                        .clamp(MIN_VERTICAL_FOV_DEGREES, 360.0)
                        .to_radians()
                        * 0.5
                }
                _ => (vertical_fov_degrees.to_radians() * 0.5).tan(),
            },
            match params.camera_projection {
                SceneProjection::Perspective => 0.0,
                SceneProjection::Orthographic => 1.0,
                SceneProjection::Equirectangular => 2.0,
                SceneProjection::Cylindrical => 3.0,
                SceneProjection::Fisheye => 4.0,
            },
        ],
        base_color: params.base_color_linear.to_array(),
        point_lights,
        sun_lights,
        grounds,
        shadow_receiver_position_opacity: params
            .shadow_receiver_position
            .extend(params.shadow_receiver_opacity.clamp(0.0, 1.0))
            .to_array(),
        shadow_receiver_normal_enabled: (xyz_rotation(params.shadow_receiver_rotation_degrees)
            * Vec3::Y)
            .extend(u32::from(params.shadow_receiver_enabled) as f32)
            .to_array(),
        ground_settings: [
            params.ground_reflection.clamp(0.0, 1.0),
            params.ground_shadow_strength.clamp(0.0, 1.0),
            params.ground_roughness.clamp(0.0, 1.0),
            u32::from(params.ground_composite_enabled) as f32,
        ],
        transmission_background: [
            params
                .background_distance
                .max(shrimply_scene_3d::MIN_NEAR_PLANE),
            0.0,
            match params.background_address_mode {
                shrimply_scene_3d::BackgroundAddressMode::ExtendEdge => 0.0,
                shrimply_scene_3d::BackgroundAddressMode::Repeat => 1.0,
                shrimply_scene_3d::BackgroundAddressMode::Mirror => 2.0,
            },
            u32::from(params.background_plane_enabled) as f32,
        ],
        composed_plane_intensity: [
            params.ground_intensity.max(0.0),
            params.background_intensity.max(0.0),
            0.0,
            0.0,
        ],
        material: [
            params.metallic.clamp(0.0, 1.0),
            params
                .roughness
                .clamp(shrimply_scene_3d::MIN_ROUGHNESS, 1.0),
            2.0f32.powf(params.exposure_ev.clamp(
                shrimply_scene_3d::MIN_EXPOSURE_EV,
                shrimply_scene_3d::MAX_EXPOSURE_EV,
            )),
            0.0,
        ],
        environment_color: rgb_w(params.environment_solid_color_linear, 1.0),
        point_light_count: params.point_lights.len() as u32,
        sun_light_count: params.sun_lights.len() as u32,
        ground_count: params.grounds.len() as u32,
        _ground_count_padding: 0,
        ground_toon_shadow: rgb_w(
            params.ground_toon_shadow_color_linear,
            params.ground_toon_shadow_strength.clamp(0.0, 1.0),
        ),
        ground_shading_model: params.ground_shading_model,
        ground_toon_shadow_kind: params.ground_toon_shadow_kind,
        normal_mode: params.normal_mode,
        _ground_style_padding: 0,
        environment: obj::EnvironmentSettings {
            intensity: params.environment_intensity.max(0.0),
            source: match params.environment_source {
                shrimply_scene_3d::EnvironmentSource::Composite => obj::EnvironmentSource::Composite,
                shrimply_scene_3d::EnvironmentSource::Image => obj::EnvironmentSource::Image,
                shrimply_scene_3d::EnvironmentSource::Black => obj::EnvironmentSource::Black,
            },
            _padding: [0.0; 2],
        },
        sampling: sampling_budget(&pbr, toon.anti_aliasing, aperture_radius > 0.0),
        pbr,
        toon,
    })
}

fn sampling_budget(
    pbr: &obj::PbrSettings,
    anti_aliasing: obj::AntiAliasing,
    depth_of_field: bool,
) -> obj::SamplingBudget {
    use obj::{AntiAliasing, PathTracingMode, RenderQuality, SamplingBudget, TransportBounces};

    const INTERACTIVE_MIN_SAMPLES: u32 = 2;
    const INTERACTIVE_DIVISOR: u32 = 8;

    let interactive = pbr.render_quality == RenderQuality::Interactive;
    let adaptive = pbr.path_tracing != PathTracingMode::Off;
    let requested = pbr.path_tracing as u32;
    let (min_samples, max_samples, relative_error) = if !adaptive {
        (1, 1, 0.0)
    } else if interactive {
        (INTERACTIVE_MIN_SAMPLES, requested / INTERACTIVE_DIVISOR, 0.18)
    } else {
        (requested, requested * 2, 0.02)
    };
    let anti_aliasing_samples = match anti_aliasing {
        AntiAliasing::None => 1,
        AntiAliasing::RotatedGrid2x => 2,
        AntiAliasing::Grid4x => 4,
        AntiAliasing::Stochastic8x => 8,
    };
    let dof_samples = match (depth_of_field, interactive) {
        (false, _) => 1,
        (true, true) => 2,
        (true, false) => 8,
    };
    let mut ground_light_samples = pbr.light_sampling_quality as u32;
    if interactive {
        ground_light_samples = ground_light_samples.min(INTERACTIVE_MIN_SAMPLES);
    }
    let transmission_samples = if pbr.transmission > 0.0 {
        ground_light_samples
    } else {
        1
    };
    let minimum_samples = min_samples
        .max(anti_aliasing_samples)
        .max(dof_samples)
        .max(transmission_samples);
    SamplingBudget {
        minimum_samples,
        maximum_samples: max_samples.max(minimum_samples),
        anti_aliasing_samples,
        relative_error,
        adaptive: u32::from(adaptive),
        ground_light_samples,
        transport_bounces: if pbr.path_tracing == PathTracingMode::Preview {
            TransportBounces::Preview
        } else {
            TransportBounces::Final
        },
        _padding: 0,
    }
}

pub(crate) fn pbr_settings(params: &SceneRenderParams) -> obj::PbrSettings {
    let pbr = params.shading_model == obj::ShadingModel::Pbr;
    obj::PbrSettings {
        path_tracing: if pbr {
            params.path_tracing
        } else {
            obj::PathTracingMode::Off
        },
        light_sampling_quality: params.light_sampling_quality,
        render_quality: params.render_quality,
        denoising: if pbr { params.denoising as u32 } else { 0 },
        subsurface: params.subsurface.clamp(0.0, 1.0),
        clearcoat: params.clearcoat.clamp(0.0, 1.0),
        sheen: params.sheen.clamp(0.0, 1.0),
        transmission: if pbr {
            params.transmission.clamp(0.0, 1.0)
        } else {
            0.0
        },
        ior: params
            .ior
            .clamp(shrimply_scene_3d::MIN_IOR, shrimply_scene_3d::MAX_IOR),
        _padding: [0.0; 3],
    }
}

pub(crate) fn toon_settings(params: &SceneRenderParams) -> obj::ToonSettings {
    obj::ToonSettings {
        shadow: rgb_w(
            params.toon_shadow_color_linear,
            params.toon_shadow_strength.clamp(0.0, 1.0),
        ),
        rim: rgb_w(
            params.toon_rim_color_linear,
            params.toon_rim_strength.max(0.0),
        ),
        shading_model: params.shading_model,
        bands: params.toon_bands.round().clamp(2.0, 16.0),
        texture_filter: params.toon_texture_filter,
        rim_power: params.toon_rim_power.max(MIN_NEAR_PLANE),
        specular_size: params.toon_specular_size.clamp(0.0, 1.0),
        specular_strength: params.toon_specular_strength.max(0.0),
        color_levels: params.toon_color_levels.round().clamp(2.0, 32.0),
        kuwahara_radius: params.toon_kuwahara_radius.round().clamp(0.0, 4.0),
        kuwahara_strength: params.toon_kuwahara_strength.clamp(0.0, 1.0),
        shadow_kind: params.toon_shadow_kind,
        shadow_darkest_tone: params
            .toon_shadow_darkest_tone
            .clamp(shrimply_scene_3d::MIN_TOON_SHADOW_TONE, 1.0),
        shadow_crosshatch_max_directions: params
            .toon_shadow_crosshatch_max_directions
            .round()
            .clamp(1.0, 6.0),
        shadow_dot_size: params.toon_shadow_dot_size.clamp(0.25, 64.0),
        shadow_dot_density: params.toon_shadow_dot_density.clamp(0.001, 1.0),
        shadow_dot_distribution_randomness: params
            .toon_shadow_dot_distribution_randomness
            .clamp(0.0, 1.0),
        shadow_dot_size_randomness: params.toon_shadow_dot_size_randomness.clamp(0.0, 1.0),
        shadow_line_direction: params
            .toon_shadow_line_direction_degrees
            .rem_euclid(180.0)
            .to_radians(),
        shadow_line_width: params.toon_shadow_line_width.clamp(0.25, 64.0),
        shadow_line_density: params.toon_shadow_line_density.clamp(0.001, 1.0),
        shadow_line_distribution_randomness: params
            .toon_shadow_line_distribution_randomness
            .clamp(0.0, 1.0),
        shadow_line_width_randomness: params.toon_shadow_line_width_randomness.clamp(0.0, 1.0),
        shadow_pattern_softness: params.toon_shadow_pattern_softness.clamp(0.0, 4.0),
        shadow_crosshatch_angle: params
            .toon_shadow_crosshatch_angle_degrees
            .rem_euclid(180.0)
            .to_radians(),
        _shadow_quantization_padding: [0.0; 2],
        outline_frequency: [
            params.toon_outline_offset_frequency.clamp(0.001, 1.0),
            params.toon_outline_width_frequency.clamp(0.001, 1.0),
        ],
        outline_color: params.toon_outline_color_linear.to_array(),
        outline_mode: params.toon_outline_mode,
        outline_width: params.toon_outline_width.clamp(0.25, 16.0),
        outline_opacity: params.toon_outline_opacity.clamp(0.0, 1.0),
        anti_aliasing: params.anti_aliasing,
        outline_quality: params.toon_outline_quality,
        outline_depth_threshold: params.toon_outline_depth_threshold.clamp(0.0, 1.0),
        outline_normal_cosine: params
            .toon_outline_normal_angle_degrees
            .clamp(0.0, 180.0)
            .to_radians()
            .cos(),
        outline_method: params.toon_outline_method,
        dog_inner_radius: params.toon_outline_dog_inner_radius.clamp(0.25, 16.0),
        dog_radius_ratio: params.toon_outline_dog_radius_ratio.clamp(1.01, 4.0),
        dog_threshold: params.toon_outline_dog_threshold.clamp(0.0, 0.25),
        dog_sharpness: params.toon_outline_dog_sharpness.clamp(1.0, 64.0),
        outline_offset_variation: params.toon_outline_offset_variation.clamp(0.0, 16.0),
        outline_width_variation: params.toon_outline_width_variation.clamp(0.0, 16.0),
        outline_noise_seed: params.toon_outline_noise_seed,
        outline_noise_evolution: params.toon_outline_noise_evolution,
        outline_aggressiveness: params.toon_outline_aggressiveness.clamp(0.1, 8.0),
    }
}
