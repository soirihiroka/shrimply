#include "scene-parameter.slang"

module render_3d_ground;

import render_3d_abi;
import render_3d_pbr;
import render_3d_sampling;
import render_3d_toon;

public bool intersect_ground(
    Ground ground, float3 world_origin, float3 world_direction,
    out float distance, out float3 position, out float3 normal) {
    normal = normalize(ground.normal_composite.xyz);
    float denominator = dot(world_direction, normal);
    distance = RAY_MAXIMUM;
    position = float3(0.0);
    if (abs(denominator) <= RAY_MINIMUM)
        return false;
    distance = dot(ground.position_opacity.xyz - world_origin, normal) / denominator;
    if (distance <= RAY_MINIMUM)
        return false;
    position = world_origin + world_direction * distance;
    if (ground.settings.w != 0.0) {
        float3 local = position - ground.position_opacity.xyz;
        float half_size = ground.basis_x_size.w * 0.5;
        if (abs(dot(local, normalize(ground.basis_x_size.xyz))) > half_size
            || abs(dot(local, normalize(ground.basis_z_intensity.xyz))) > half_size)
            return false;
    }
    return true;
}

public int intersect_scene_ground(
    SCENE_UNIFORMS scene, float3 world_origin, float3 world_direction, float max_distance,
    out float distance, out float3 position, out float3 normal) {
    SCENE_ARRAY_VIEW(Ground, scene, grounds);

    int ground_index = -1;
    distance = max_distance;
    position = float3(0.0);
    normal = float3(0.0);
    for (uint i = 0; i < scene.ground_count; ++i) {
        float cand_dist;
        float3 cand_pos, cand_norm;
        if (intersect_ground(SCENE_ARRAY_AT(scene, grounds, i), world_origin, world_direction, cand_dist, cand_pos, cand_norm)
            && cand_dist < distance) {
            ground_index = int(i);
            distance = cand_dist;
            position = cand_pos;
            normal = cand_norm;
        }
    }
    return ground_index;
}

public interface IGroundReflectionTracer {
    float4 radiance(float3 world_origin, float3 world_direction, uint path_bounce, uint random_seed);
}

public struct GroundReflectionRay {
    public bool valid;
    public float3 origin;
    public float3 direction;
    public uint path_bounce;
    public uint random_seed;
    public float opacity;
    public bool tone_map;
};

public GroundReflectionRay sample_ground_reflection(
    SCENE_UNIFORMS scene, Ground ground, float3 world_position, float3 normal,
    float3 world_direction, uint path_bounce, inout uint random_seed) {
    GroundReflectionRay result;
    result.valid = false;
    result.origin = float3(0.0);
    result.direction = float3(0.0);
    result.path_bounce = path_bounce + 1u;
    result.random_seed = random_seed;
    result.opacity = ground.position_opacity.w * ground.settings.x;
    result.tone_map = path_bounce == 0u && scene.pbr.denoising == 0u;
    if (ground.settings.x <= 0.0 || ground.position_opacity.w <= 0.0)
        return result;
    float3 refl_normal = ground.settings.z > 0.0 ? sample_ggx_half_vector(normal, ground.settings.z, random_seed) : normal;
    result.direction = reflect(world_direction, refl_normal);
    if (dot(result.direction, normal) <= RAY_MINIMUM)
        return result;
    result.valid = true;
    result.origin = world_position + result.direction * RAY_MINIMUM;
    result.random_seed = random_seed;
    return result;
}

public float4 finish_ground_reflection(GroundReflectionRay ray, float4 radiance) {
    radiance.a *= ray.opacity;
    if (ray.tone_map)
        radiance.rgb = tone_map_srgb(radiance.rgb);
    return radiance;
}

public float4 ground_reflection<T : IGroundReflectionTracer>(
    SCENE_UNIFORMS scene, Ground ground, float3 world_position, float3 normal,
    float3 world_direction, uint path_bounce, inout uint random_seed, T tracer) {
    GroundReflectionRay ray = sample_ground_reflection(
        scene, ground, world_position, normal, world_direction, path_bounce, random_seed);
    if (!ray.valid)
        return float4(0.0);
    return finish_ground_reflection(ray, tracer.radiance(ray.origin, ray.direction, ray.path_bounce, ray.random_seed));
}

public float integrate_ground_shadow<T : IShadowTracer>(
    SCENE_UNIFORMS scene, float3 world_position, float3 normal, inout uint state, T tracer) {
    SCENE_ARRAY_VIEW(SunLight, scene, sun_lights);
    SCENE_ARRAY_VIEW(PointLight, scene, point_lights);

    uint sample_count = scene.sampling.ground_light_samples;
    float total_illum = 0.0;
    float blocked_illum = 0.0;
    for (uint i = 0; i < scene.sun_light_count; ++i) {
        SunLight light = SCENE_ARRAY_AT(scene, sun_lights, i);
        float3 center = normalize(-light.direction_angular_radius.xyz);
        float base_lum = luminance(light.color_intensity.rgb) * light.color_intensity.w;
        for (uint s = 0; s < sample_count; ++s) {
            float3 dir = sample_cone(center, light.direction_angular_radius.w, state);
            float illum = base_lum * max(dot(normal, dir), 0.0);
            float vis = saturate(luminance(tracer.shadow(world_position, normal, dir, RAY_MAXIMUM)));
            total_illum += illum;
            blocked_illum += illum * (1.0 - vis);
        }
    }
    for (uint i = 0; i < scene.point_light_count; ++i) {
        PointLight light = SCENE_ARRAY_AT(scene, point_lights, i);
        for (uint s = 0; s < sample_count; ++s) {
            float3 pos = light.position_radius.xyz + sample_unit_sphere(state) * light.position_radius.w;
            float3 dir, radiance;
            float distance;
            if (!point_light_sample(light, pos, world_position, dir, distance, radiance))
                continue;
            float illum = luminance(radiance) * max(dot(normal, dir), 0.0);
            float vis = saturate(luminance(tracer.shadow(world_position, normal, dir, distance)));
            total_illum += illum;
            blocked_illum += illum * (1.0 - vis);
        }
    }
    return total_illum <= RAY_MINIMUM ? 0.0 : saturate(blocked_illum / total_illum);
}

public void composite_over(inout float4 destination, float4 source) {
    float dst_w = destination.a * (1.0 - source.a);
    float out_a = source.a + dst_w;
    destination.rgb = out_a > 0.0 ? (source.rgb * source.a + destination.rgb * dst_w) / out_a : float3(0.0);
    destination.a = out_a;
}

public void composite_ground_shadow(inout float4 destination, float shadow_alpha) {
    if (shadow_alpha > 0.0)
        composite_over(destination, float4(0.0, 0.0, 0.0, shadow_alpha));
}

public float4 toon_ground_shadow(SCENE_UNIFORMS scene, float shadow_occlusion, float receiver_strength, float2 pixel_pos) {
    ToonSettings settings = scene.toon;
    settings.shading_model = scene.ground_shading_model;
    settings.shadow_kind = scene.ground_toon_shadow_kind;
    settings.shadow = scene.ground_toon_shadow;
    float3 color = settings.shadow.rgb * scene.material.z;
    if (scene.pbr.denoising == 0)
        color = tone_map_srgb(color);
    float tone_index = toon_tone_index(1.0 - shadow_occlusion, settings);
    float alpha = receiver_strength * settings.shadow.w * toon_shadow_pattern(pixel_pos, tone_index, settings);
    return float4(color, alpha);
}

public void apply_ground_shading_opaque(
    SCENE_UNIFORMS scene, inout float4 target, float4 reflection,
    float shadow_occlusion, float receiver_strength, float2 pixel_pos) {
    composite_over(target, reflection);
    if (scene.ground_shading_model == ShadingModel::Toon)
        composite_over(target, toon_ground_shadow(scene, shadow_occlusion, receiver_strength, pixel_pos));
    else
        composite_ground_shadow(target, shadow_occlusion * receiver_strength);
}
