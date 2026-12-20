#include "scene-parameter.slang"

module render_3d_composite;

import render_3d_abi;
import render_3d_ground;
import render_3d_pbr;
import render_3d_sampling;

float3 camera_local_direction(SCENE_UNIFORMS scene, float3 direction) {
    return float3(
        dot(direction, camera_axis(scene.camera_world, float3(1.0, 0.0, 0.0))),
        dot(direction, camera_axis(scene.camera_world, float3(0.0, 1.0, 0.0))),
        dot(direction, camera_forward(scene)));
}

public float2 shared_composite_world_uv(SCENE_UNIFORMS scene, float3 direction) {
    float3 rotated = normalize(mul(scene.environment_inverse_rotation, float4(direction, 0.0)).xyz);
    float3 local = camera_local_direction(scene, rotated);
    float2 hemisphere = float2(atan2(local.x, abs(local.z)), atan2(local.y, length(local.xz))) * (2.0 / PI);
    return float2(hemisphere.x * 0.5 + 0.5, 0.5 - hemisphere.y * 0.5);
}

public bool shared_composed_background_uv(SCENE_UNIFORMS scene, float3 world_position, uint2 dims, out float2 uv) {
    uv = float2(0.0);
    float3 cam_dir = camera_local_direction(scene, normalize(world_position - scene.camera_position.xyz));
    float2 ndc;
    switch (CameraProjection(uint(scene.camera_lens.w))) {
    case CameraProjection::Equirectangular:
        ndc = float2(atan2(cam_dir.x, cam_dir.z) / PI, asin(clamp(cam_dir.y, -1.0, 1.0)) * (2.0 / PI));
        break;
    case CameraProjection::Cylindrical: {
        float horiz = length(cam_dir.xz);
        if (horiz <= RAY_MINIMUM)
            return false;
        ndc = float2(atan2(cam_dir.x, cam_dir.z) / PI, cam_dir.y / (horiz * scene.camera_lens.z));
        break;
    }
    case CameraProjection::Fisheye: {
        float lens_r = acos(clamp(cam_dir.z, -1.0, 1.0)) / scene.camera_lens.z;
        if (lens_r > 1.0)
            return false;
        float trans = length(cam_dir.xy);
        float2 lens_dir = trans > RAY_MINIMUM ? cam_dir.xy / trans : float2(0.0);
        ndc = lens_dir * lens_r * float(min(dims.x, dims.y)) / float2(dims);
        break;
    }
    default: {
        float4 clip = mul(scene.view_projection, float4(world_position, 1.0));
        if (clip.w <= RAY_MINIMUM)
            return false;
        ndc = clip.xy / clip.w;
        break;
    }
    }
    uv = float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    uint mode = uint(scene.transmission_background.z);
    uv = mode == 0 ? saturate(uv) : (mode == 1 ? frac(uv) : 1.0 - abs(frac(uv * 0.5) * 2.0 - 1.0));
    return true;
}

public interface ICompositeSampler {
    uint2 composite_dimensions();
    float4 composite_sample(float2 uv, float lod);
    float3 environment_sample(float3 direction, float lod);
}

public float4 shared_sample_composite<T : ICompositeSampler>(T sampler, float2 uv, float lod) {
    float4 s = sampler.composite_sample(uv, lod);
    float3 straight = s.a > 1e-5 ? saturate(s.rgb / s.a) : float3(0.0);
    return float4(srgb_to_linear_rgb(straight) * s.a, s.a);
}

public bool shared_environment_enabled(SCENE_UNIFORMS scene) {
    return scene.environment.source == EnvironmentSource::Black
        || scene.environment.source == EnvironmentSource::Image
        || (scene.environment.source == EnvironmentSource::Composite && scene.transmission_background.y != 0.0)
        || (scene.transmission_background.y != 0.0
            && (scene.transmission_background.w != 0.0 || scene.ground_count != 0));
}

public bool shared_sample_transmission_background_at_lod<T : ICompositeSampler>(
    SCENE_UNIFORMS scene, T sampler, float3 world_position, float lod, out float4 background) {
    background = float4(0.0);
    float2 uv;
    if (scene.transmission_background.y == 0.0
        || !shared_composed_background_uv(scene, world_position, sampler.composite_dimensions(), uv))
        return false;
    background = shared_sample_composite(sampler, uv, lod);
    return true;
}

bool intersect_background_plane<T : ICompositeSampler>(
    SCENE_UNIFORMS scene, T sampler, float3 origin, float3 direction, float lod, float max_dist,
    out float distance, out float4 background) {
    distance = RAY_MAXIMUM;
    background = float4(0.0);
    if (scene.transmission_background.w == 0.0)
        return false;
    float3 forward = camera_forward(scene);
    float denom = dot(direction, forward);
    if (abs(denom) <= RAY_MINIMUM)
        return false;
    float3 center = scene.camera_position.xyz + forward * scene.transmission_background.x;
    float t = dot(center - origin, forward) / denom;
    if (t <= RAY_MINIMUM || t >= max_dist
        || !shared_sample_transmission_background_at_lod(scene, sampler, origin + direction * t, lod, background))
        return false;
    background.rgb *= scene.composed_plane_intensity.y;
    distance = t;
    return true;
}

public bool shared_sample_composed_planes<T : ICompositeSampler>(
    SCENE_UNIFORMS scene, T sampler, float3 world_origin, float3 world_direction, float lod,
    out float4 color, out float distance, out int ground_index) {
    SCENE_ARRAY_VIEW(Ground, scene, grounds);

    color = float4(0.0);
    distance = RAY_MAXIMUM;
    ground_index = -1;
    if (scene.transmission_background.y == 0.0)
        return false;

    for (uint i = 0; i < scene.ground_count; ++i) {
        Ground ground = SCENE_ARRAY_AT(scene, grounds, i);
        if (ground.normal_composite.w == 0.0)
            continue;
        float g_dist;
        float3 g_pos, g_norm;
        float4 g_color;
        if (intersect_ground(ground, world_origin, world_direction, g_dist, g_pos, g_norm)
            && g_dist < distance
            && shared_sample_transmission_background_at_lod(scene, sampler, g_pos, lod, g_color)) {
            g_color.rgb *= ground.basis_z_intensity.w;
            color = g_color;
            distance = g_dist;
            ground_index = int(i);
        }
    }

    float bg_dist;
    float4 bg_color;
    if (intersect_background_plane(scene, sampler, world_origin, world_direction, lod, distance, bg_dist, bg_color)) {
        color = bg_color;
        distance = bg_dist;
        ground_index = -1;
    }
    return distance < RAY_MAXIMUM;
}

public float3 shared_sample_environment<T : ICompositeSampler>(
    SCENE_UNIFORMS scene, T sampler, float3 world_origin, float3 direction, float lod, out bool composed_hit) {
    float4 composed_color;
    float composed_distance;
    int ground_index;
    composed_hit = shared_sample_composed_planes(
        scene, sampler, world_origin, direction, lod, composed_color, composed_distance, ground_index);
    if (composed_hit)
        return composed_color.rgb;
    if (scene.environment.source == EnvironmentSource::Image)
        return sampler.environment_sample(direction, lod);
    if (scene.environment.source == EnvironmentSource::Composite && scene.transmission_background.y != 0.0)
        return shared_sample_composite(sampler, shared_composite_world_uv(scene, direction), lod).rgb;
    if (scene.environment.source == EnvironmentSource::Black)
        return scene.environment_color.rgb;
    return float3(0.0);
}

public bool shared_sample_transmission_background<T : ICompositeSampler>(
    SCENE_UNIFORMS scene, T sampler, float3 origin, float3 direction, out float4 background) {
    float distance;
    return intersect_background_plane(scene, sampler, origin, direction, 0.0, RAY_MAXIMUM, distance, background);
}
