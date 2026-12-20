mod bvh;
pub use bvh::software_bvh;
use panko::{Color, Mat4, Quat, Vec3, math::camera};
use shrimply_scene_3d::{
    self as s3d, MAX_VERTICAL_FOV_DEGREES, MIN_NEAR_PLANE, MIN_ORTHOGRAPHIC_HEIGHT,
    MIN_POINT_LIGHT_RANGE, MIN_VERTICAL_FOV_DEGREES, RotationOrder,
};

use crate::{
    GroundShape, MAX_SCENE_GROUNDS, MAX_SCENE_LIGHTS, Render3dError, SceneProjection,
    SceneRenderParams, map_normal_mode, obj, validate_scene,
};

const AUTOMATIC_CLIP_MARGIN: f32 = 1.1;
const MAX_CAMERA_DISTANCE: f32 = 1_000_000.0;

#[inline]
pub(crate) fn point3(p: [f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

#[inline]
fn xyz_rotation(degrees: Vec3) -> Quat {
    shrimply_transform_3d::rotation(degrees, RotationOrder::Xyz)
}

#[inline]
fn rgb_w(color: Color, w: f32) -> [f32; 4] {
    [color.r, color.g, color.b, w]
}

#[inline]
fn unit(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn half_turn_rad(degrees: f32) -> f32 {
    degrees.rem_euclid(180.0).to_radians()
}

fn fill_array<T: Default, U, const N: usize>(items: &[U], f: impl Fn(&U) -> T) -> [T; N] {
    let mut array = std::array::from_fn(|_| T::default());
    for (slot, item) in array.iter_mut().zip(items) {
        *slot = f(item);
    }
    array
}

pub(crate) fn resolve_scene_uniforms(
    width: u32,
    height: u32,
    params: &SceneRenderParams,
) -> Result<(obj::SceneUniforms, ika::scene_3d::Projection), Render3dError> {
    validate_scene(width, height, params)?;
    let (m, c, mat, env) = (
        &params.scene.model,
        &params.scene.camera,
        &params.scene.material,
        &params.scene.environment,
    );
    let model = m.matrix();
    let model_inverse = model.inverse();
    if !model.is_finite() || !model_inverse.is_finite() {
        return Err(Render3dError::message(
            "scene model transform exceeds the renderable range",
        ));
    }
    let camera_world = shrimply_transform_3d::camera_world(c.position, c.rotation_degrees);
    let view = camera_world.inverse();
    let center_view = view.transform_point3(model.transform_point3(Vec3::ZERO));
    let radius = m.scale.abs().max_element();
    let near = (-center_view.z - radius * AUTOMATIC_CLIP_MARGIN).max(MIN_NEAR_PLANE);
    let far = (-center_view.z + radius * AUTOMATIC_CLIP_MARGIN).max(near + MIN_NEAR_PLANE);
    let aspect = width as f32 / height as f32;
    let vertical_fov_degrees = c
        .vertical_fov_degrees
        .clamp(MIN_VERTICAL_FOV_DEGREES, MAX_VERTICAL_FOV_DEGREES);
    let projection = match c.projection {
        SceneProjection::Perspective => {
            camera::perspective(vertical_fov_degrees.to_radians(), aspect, [near, far])
        }
        SceneProjection::Orthographic => {
            let half_h = c
                .orthographic_height
                .clamp(MIN_ORTHOGRAPHIC_HEIGHT, MAX_CAMERA_DISTANCE)
                * 0.5;
            camera::orthographic(
                [-half_h * aspect, half_h * aspect],
                [-half_h, half_h],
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

    let point_lights =
        fill_array::<_, _, MAX_SCENE_LIGHTS>(&params.point_lights, |light| obj::PointLight {
            position_radius: light.position.extend(light.radius.max(0.0)).to_array(),
            color_intensity: rgb_w(light.color_linear, light.intensity.max(0.0)),
            range_padding: [light.range.max(MIN_POINT_LIGHT_RANGE), 0.0, 0.0, 0.0],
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
            position_opacity: ground.position.extend(unit(ground.opacity)).to_array(),
            basis_x_size: (rot * Vec3::X)
                .extend(ground.size.max(f32::EPSILON))
                .to_array(),
            normal_composite: (rot * Vec3::Y)
                .extend(u32::from(ground.composite_enabled) as f32)
                .to_array(),
            basis_z_intensity: (rot * Vec3::Z).extend(ground.intensity.max(0.0)).to_array(),
            settings: [
                unit(ground.reflection),
                unit(ground.shadow_strength),
                unit(ground.roughness),
                match ground.shape {
                    GroundShape::Infinite => 0.0,
                    GroundShape::Square => 1.0,
                },
            ],
        }
    });

    let aperture_radius = if c.projection == SceneProjection::Perspective && c.focus_distance > 0.0
    {
        let f_stop = c.f_stop.clamp(s3d::MIN_F_STOP, s3d::MAX_F_STOP);
        ((shrimply_transform_3d::focal_length_mm(vertical_fov_degrees as f64) as f32 / 1_000.0)
            / (2.0 * f_stop))
            .max(0.0)
    } else {
        0.0
    };
    let pbr = pbr_settings(mat, params.render_quality);
    let toon = toon_settings(params);
    let primary_ground = params.grounds.first();
    let (g_pos, g_rot, g_opacity, g_refl, g_shadow, g_rough, g_comp, g_int) =
        if let Some(g) = primary_ground {
            (
                g.position,
                g.rotation_degrees,
                unit(g.opacity),
                unit(g.reflection),
                unit(g.shadow_strength),
                unit(g.roughness),
                u32::from(g.composite_enabled) as f32,
                g.intensity.max(0.0),
            )
        } else {
            (Vec3::ZERO, Vec3::ZERO, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        };

    let uniforms = obj::SceneUniforms {
        model: model.to_cols_array(),
        model_inverse: model_inverse.to_cols_array(),
        normal: model_inverse.transpose().to_cols_array(),
        camera_world: camera_world.to_cols_array(),
        view_projection: view_projection.to_cols_array(),
        inverse_view_projection: inverse_view_projection.to_cols_array(),
        environment_inverse_rotation: Mat4::from_quat(xyz_rotation(env.rotation_degrees).inverse())
            .to_cols_array(),
        camera_position: c.position.extend(1.0).to_array(),
        camera_lens: [
            c.focus_distance.clamp(MIN_NEAR_PLANE, MAX_CAMERA_DISTANCE),
            aperture_radius,
            if c.projection == SceneProjection::Fisheye {
                c.vertical_fov_degrees
                    .clamp(MIN_VERTICAL_FOV_DEGREES, 360.0)
                    .to_radians()
                    * 0.5
            } else {
                (vertical_fov_degrees.to_radians() * 0.5).tan()
            },
            match c.projection {
                SceneProjection::Perspective => 0.0,
                SceneProjection::Orthographic => 1.0,
                SceneProjection::Equirectangular => 2.0,
                SceneProjection::Cylindrical => 3.0,
                SceneProjection::Fisheye => 4.0,
            },
        ],
        base_color: mat.base_color.to_linear().to_array(),
        point_lights,
        sun_lights,
        grounds,
        shadow_receiver_position_opacity: g_pos.extend(g_opacity).to_array(),
        shadow_receiver_normal_enabled: (xyz_rotation(g_rot) * Vec3::Y)
            .extend(u32::from(primary_ground.is_some()) as f32)
            .to_array(),
        ground_settings: [g_refl, g_shadow, g_rough, g_comp],
        transmission_background: [
            c.background_distance.max(MIN_NEAR_PLANE),
            0.0,
            match c.background_address_mode {
                s3d::BackgroundAddressMode::ExtendEdge => 0.0,
                s3d::BackgroundAddressMode::Repeat => 1.0,
                s3d::BackgroundAddressMode::Mirror => 2.0,
            },
            u32::from(c.background_plane_enabled) as f32,
        ],
        composed_plane_intensity: [g_int, c.background_intensity.max(0.0), 0.0, 0.0],
        material: [
            unit(mat.metallic),
            mat.roughness.clamp(s3d::MIN_ROUGHNESS, 1.0),
            2.0f32.powf(
                c.exposure_ev
                    .clamp(s3d::MIN_EXPOSURE_EV, s3d::MAX_EXPOSURE_EV),
            ),
            0.0,
        ],
        environment_color: rgb_w(env.solid_color.to_linear(), 1.0),
        point_light_count: params.point_lights.len() as u32,
        sun_light_count: params.sun_lights.len() as u32,
        ground_count: params.grounds.len() as u32,
        _ground_count_padding: 0,
        ground_toon_shadow: toon.shadow,
        ground_shading_model: params.shading_model,
        ground_toon_shadow_kind: toon.shadow_kind,
        normal_mode: map_normal_mode(mat.normal_mode),
        _ground_style_padding: 0,
        environment: obj::EnvironmentSettings {
            intensity: env.intensity.max(0.0),
            source: map_enum!(env.source, s3d::EnvironmentSource => obj::EnvironmentSource {
                Composite, Image, Black
            }),
            _padding: [0.0; 2],
        },
        sampling: sampling_budget(&pbr, toon.anti_aliasing, aperture_radius > 0.0),
        pbr,
        toon,
    };
    Ok((
        uniforms,
        ika::scene_3d::Projection::from_matrix(projection, height),
    ))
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
    let (min_samples, max_samples, relative_error) = match (adaptive, interactive) {
        (false, _) => (1, 1, 0.0),
        (true, true) => (
            INTERACTIVE_MIN_SAMPLES,
            requested / INTERACTIVE_DIVISOR,
            0.18,
        ),
        (true, false) => (requested, requested * 2, 0.02),
    };
    let anti_aliasing_samples = match anti_aliasing {
        AntiAliasing::None => 1,
        AntiAliasing::RotatedGrid2x => 2,
        AntiAliasing::Grid4x => 4,
        AntiAliasing::Stochastic8x => 8,
    };
    let dof_samples = if !depth_of_field {
        1
    } else if interactive {
        2
    } else {
        8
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

pub(crate) fn pbr_settings(
    m: &s3d::ResolvedPbrMaterial,
    render_quality: obj::RenderQuality,
) -> obj::PbrSettings {
    let is_pbr = m.shading_model == s3d::ShadingModel::Pbr;
    let mut settings = obj::PbrSettings::default();
    settings.path_tracing = if is_pbr {
        map_enum!(m.path_tracing, s3d::PathTracingMode => obj::PathTracingMode {
            Off, Samples1, Samples2, Preview, Samples8, Quality, Samples32, Samples64, Samples128
        })
    } else {
        obj::PathTracingMode::Off
    };
    settings.light_sampling_quality = map_enum!(m.light_sampling_quality, s3d::LightSamplingQuality => obj::LightSamplingQuality {
        Rays1, Rays2, Standard, High, Ultra, Rays32, Rays64
    });
    settings.render_quality = render_quality;
    settings.denoising = if is_pbr { m.denoising as u32 } else { 0 };
    settings.subsurface = unit(m.subsurface);
    settings.clearcoat = unit(m.clearcoat);
    settings.sheen = unit(m.sheen);
    settings.transmission = if is_pbr { unit(m.transmission) } else { 0.0 };
    settings.ior = m.ior.clamp(s3d::MIN_IOR, s3d::MAX_IOR);
    settings
}

fn toon_settings(p: &SceneRenderParams) -> obj::ToonSettings {
    let (t, o) = (&p.scene.material.toon, &p.scene.material.toon.outline);
    obj::ToonSettings {
        shadow: rgb_w(t.shadow_color.to_linear(), unit(t.shadow_strength)),
        rim: rgb_w(t.rim_color.to_linear(), t.rim_strength.max(0.0)),
        shading_model: p.shading_model,
        bands: t.bands.round().clamp(2.0, 16.0),
        texture_filter: map_enum!(t.texture_filter, s3d::ToonTextureFilter => obj::ToonTextureFilter {
            Direct, Kuwahara
        }),
        rim_power: t.rim_power.max(MIN_NEAR_PLANE),
        specular_size: unit(t.specular_size),
        specular_strength: t.specular_strength.max(0.0),
        color_levels: t.color_levels.round().clamp(2.0, 32.0),
        kuwahara_radius: t.kuwahara_radius.round().clamp(0.0, 4.0),
        kuwahara_strength: unit(t.kuwahara_strength),
        shadow_kind: map_enum!(t.shadow_kind, s3d::ToonShadowKind => obj::ToonShadowKind {
            Solid, Dots, Lines, Crosshatch
        }),
        shadow_darkest_tone: t.shadow_darkest_tone.clamp(s3d::MIN_TOON_SHADOW_TONE, 1.0),
        shadow_crosshatch_max_directions: t
            .shadow_crosshatch_max_directions
            .round()
            .clamp(1.0, 6.0),
        shadow_dot_size: t.shadow_dot_size.clamp(0.25, 64.0),
        shadow_dot_density: t.shadow_dot_density.clamp(0.001, 1.0),
        shadow_dot_distribution_randomness: unit(t.shadow_dot_distribution_randomness),
        shadow_dot_size_randomness: unit(t.shadow_dot_size_randomness),
        shadow_line_direction: half_turn_rad(t.shadow_line_direction_degrees),
        shadow_line_width: t.shadow_line_width.clamp(0.25, 64.0),
        shadow_line_density: t.shadow_line_density.clamp(0.001, 1.0),
        shadow_line_distribution_randomness: unit(t.shadow_line_distribution_randomness),
        shadow_line_width_randomness: unit(t.shadow_line_width_randomness),
        shadow_pattern_softness: t.shadow_pattern_softness.clamp(0.0, 4.0),
        shadow_crosshatch_angle: half_turn_rad(t.shadow_crosshatch_angle_degrees),
        _shadow_quantization_padding: [0.0; 2],
        outline_frequency: [
            o.offset_frequency.clamp(0.001, 1.0),
            o.width_frequency.clamp(0.001, 1.0),
        ],
        outline_color: o.color.to_linear().to_array(),
        outline_mode: p.toon_outline_mode,
        outline_width: o.width.clamp(0.25, 16.0),
        outline_opacity: unit(o.opacity),
        anti_aliasing: map_enum!(p.scene.camera.anti_aliasing, s3d::AntiAliasing => obj::AntiAliasing {
            None, RotatedGrid2x, Grid4x, Stochastic8x
        }),
        outline_quality: map_enum!(o.quality, s3d::ToonOutlineQuality => obj::OutlineQuality {
            Standard, High, Ultra
        }),
        outline_depth_threshold: unit(o.depth_threshold),
        outline_normal_cosine: o.normal_angle_degrees.clamp(0.0, 180.0).to_radians().cos(),
        outline_method: p.toon_outline_method,
        dog_inner_radius: o.dog_inner_radius.clamp(0.25, 16.0),
        dog_radius_ratio: o.dog_radius_ratio.clamp(1.01, 4.0),
        dog_threshold: o.dog_threshold.clamp(0.0, 0.25),
        dog_sharpness: o.dog_sharpness.clamp(1.0, 64.0),
        outline_offset_variation: o.offset_variation.clamp(0.0, 16.0),
        outline_width_variation: o.width_variation.clamp(0.0, 16.0),
        outline_noise_seed: o.noise_seed.round().clamp(0.0, u32::MAX as f32) as u32,
        outline_noise_evolution: o.noise_evolution,
        outline_aggressiveness: o.aggressiveness.clamp(0.1, 8.0),
    }
}

pub(crate) fn raster_uv(mapping: &obj::TextureMapping, uv: [f32; 4]) -> [f32; 2] {
    let [x, y, sx, sy] = mapping.transform;
    let (s, c) = mapping.rotation_filter[0].sin_cos();
    let (u, v) = (uv[0] * sx, uv[1] * sy);
    [x + c * u - s * v, y + s * u + c * v]
}

/// Diffuse vertex lighting. Use Ika's default fill light for unlit scenes.
pub(crate) fn raster_light(scene: &obj::SceneUniforms, position: Vec3, normal: Vec3) -> Color {
    let mut light = if scene.sun_light_count == 0 && scene.point_light_count == 0 {
        let direction = Vec3::new(-0.5, 0.65, 1.).normalize();
        Vec3::splat(0.45 + 0.55 * normal.dot(direction).abs())
    } else {
        Vec3::splat(0.02)
    };
    for sun in &scene.sun_lights[..scene.sun_light_count as usize] {
        let diffuse = normal.dot(-point3(sun.direction_angular_radius)).max(0.);
        light += point3(sun.color_intensity) * (sun.color_intensity[3] * diffuse);
    }
    for point in &scene.point_lights[..scene.point_light_count as usize] {
        let delta = point3(point.position_radius) - position;
        let falloff = (1. - delta.length() / point.range_padding[0]).max(0.);
        let diffuse = normal.dot(delta.normalize_or_zero()).max(0.);
        light += point3(point.color_intensity)
            * (point.color_intensity[3] * diffuse * falloff * falloff);
    }
    Color::from((light * scene.material[2]).to_array())
}
