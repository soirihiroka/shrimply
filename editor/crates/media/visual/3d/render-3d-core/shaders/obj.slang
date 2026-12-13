import render_3d_abi;
import render_3d_composite;
import render_3d_ground;
import render_3d_material;
import render_3d_normals;
import render_3d_outline;
import render_3d_pbr;
import render_3d_sampling;
import render_3d_toon;

[[vk::binding(0, 0)]] ConstantBuffer<SceneUniforms> scene;
[[vk::binding(1, 0)]] Texture2D<float4> environment_texture;
[[vk::binding(2, 0)]] SamplerState environment_sampler;
[[vk::binding(3, 0)]] RaytracingAccelerationStructure scene_acceleration;
[[vk::binding(4, 0)]] RWTexture2D<float4> output_image;
[[vk::binding(5, 0)]] StructuredBuffer<float4> positions;
[[vk::binding(6, 0)]] StructuredBuffer<float4> normals;
[[vk::binding(7, 0)]] RWTexture2D<float4> denoiser_beauty;
[[vk::binding(8, 0)]] RWTexture2D<float4> denoiser_albedo;
[[vk::binding(9, 0)]] RWTexture2D<float4> denoiser_normal;
[[vk::binding(10, 0)]] StructuredBuffer<float4> tangents;
[[vk::binding(11, 0)]] StructuredBuffer<float4> tex_coords_0;
[[vk::binding(12, 0)]] StructuredBuffer<float4> tex_coords_1;
[[vk::binding(13, 0)]] StructuredBuffer<float4> vertex_colors;
[[vk::binding(14, 0)]] StructuredBuffer<MeshMaterial> mesh_materials;
[[vk::binding(15, 0)]] Texture2D<float4> material_texture;
[[vk::binding(16, 0)]] SamplerState material_sampler;
[[vk::binding(17, 0)]] Texture2D<float4> transmission_background_texture;
[[vk::binding(18, 0)]] RWTexture2D<float4> denoiser_background;
[[vk::binding(19, 0)]] RWTexture2D<float4> outline_guide;
[[vk::binding(20, 0)]] RWTexture2D<float2> outline_distance;
[[vk::binding(21, 0)]] StructuredBuffer<MeshInstance> mesh_instances;

[raypayload]
struct RayPayload
{
    float4 color : read(caller) : write(caller, closesthit, miss);
    float4 background : read(caller) : write(caller, closesthit, miss);
    float3 normal : read(caller) : write(caller, closesthit, miss);
    float depth : read(caller) : write(caller, closesthit, miss);
    float ray_distance : read(caller) : write(caller, closesthit, miss);
    float facing : read(caller) : write(caller, closesthit, miss);
    uint hit : read(caller) : write(caller, closesthit, miss);
    uint probe : read(closesthit) : write(caller);
    uint path_bounce : read(closesthit, miss) : write(caller);
    uint random_seed : read(closesthit) : write(caller);
    uint transmitted : read(closesthit, miss) : write(caller);
    uint material_index : read(caller) : write(caller, closesthit, miss);
};

[raypayload]
struct ShadowPayload
{
    float3 transmittance : read(caller, anyhit) : write(caller, miss, anyhit);
    uint visible : read(caller) : write(caller, miss);
};

#define OBJ_COMPOSITE_TEXTURE transmission_background_texture
#define OBJ_MATERIALS mesh_materials
#define OBJ_MATERIAL_TYPE MeshMaterial
#define OBJ_BASE_COLOR(m) (m).base_color_factor

PbrSettings material_pbr(MeshMaterial material)
{
    return material.flags.w != 0 ? material.pbr : scene.pbr;
}

float3 shadow_visibility(
    float3 world_position,
    float3 world_normal,
    float3 direction,
    float distance)
{
    RayDesc ray = make_shadow_ray(scene, world_position, world_normal, direction, distance);
    ShadowPayload shadow = { float3(1.0), 0 };
    TraceRay(
        scene_acceleration,
        RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH
            | RAY_FLAG_SKIP_CLOSEST_HIT_SHADER
            | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES,
        0xff, 1, 0, 1, ray, shadow);
    return shadow.visible != 0 ? shadow.transmittance : float3(0.0);
}

#include "modules/obj-common.slang"

RayPayload empty_payload(uint probe, uint path_bounce, uint random_seed, uint transmitted)
{
    RayPayload payload = {
        float4(0.0), float4(0.0), float3(0.0),
        RAY_MAXIMUM, RAY_MAXIMUM, 0.0, 0,
        probe, path_bounce, random_seed, transmitted, 0xffffffffu
    };
    return payload;
}

struct GroundReflectionTracer : IGroundReflectionTracer
{
    float4 radiance(float3 world_origin, float3 world_direction, uint path_bounce, uint random_seed)
    {
        RayDesc ray = make_object_ray(scene, world_origin, world_direction);
        RayPayload reflected = empty_payload(0u, path_bounce, random_seed, 0u);
        TraceRay(scene_acceleration, RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES, 0xff, 0, 0, 0, ray, reflected);
        return reflected.hit != 0 ? reflected.color : float4(0.0);
    }
};

void composite_virtual_surfaces(
    inout RayPayload payload,
    float3 world_origin,
    float3 world_direction,
    uint random_seed)
{
    float visible_distance = payload.hit != 0 ? payload.ray_distance : RAY_MAXIMUM;
    int ground_index = -1;
    float ground_distance = visible_distance + RAY_MINIMUM;
    float3 world_position = float3(0.0);
    float3 ground_normal = float3(0.0);
    if (payload.path_bounce != 0)
    {
        SharedCompositeSampler sampler;
        float4 virtual_color;
        float virtual_distance;
        int virtual_ground;
        if (!shared_sample_composed_planes(
                scene, sampler, world_origin, world_direction, 0.0,
                virtual_color, virtual_distance, virtual_ground)
            || virtual_distance >= visible_distance)
            return;

        float3 virtual_position = world_origin + world_direction * virtual_distance;
        payload.hit = 1;
        payload.material_index = 0xffffffffu;
        payload.normal = virtual_ground >= 0
            ? normalize(scene.grounds[virtual_ground].normal_composite.xyz)
            : -camera_forward(scene);
        payload.depth = length(scene.camera_position.xyz - virtual_position);
        payload.ray_distance = virtual_distance;
        payload.color = payload.transmitted != 0 ? float4(0.0) : virtual_color;
        payload.background = payload.transmitted != 0 ? virtual_color : float4(0.0);
        if (virtual_ground < 0)
            return;
        ground_index = virtual_ground;
        ground_distance = virtual_distance;
        world_position = virtual_position;
        ground_normal = payload.normal;
    }
    else
    {
        ground_index = intersect_scene_ground(
            scene, world_origin, world_direction, ground_distance,
            ground_distance, world_position, ground_normal);
    }
    if (ground_index < 0 || ground_distance >= visible_distance + RAY_MINIMUM)
        return;
    Ground ground = scene.grounds[ground_index];

    if (scene.ground_shading_model == ShadingModel::Depth)
    {
        payload.color = float4(float3(depth_buffer_value(scene, world_position)), ground.position_opacity.w);
        payload.background = float4(0.0);
        payload.normal = ground_normal;
        payload.depth = length(scene.camera_position.xyz - world_position);
        payload.ray_distance = ground_distance;
        payload.hit = 1;
        payload.material_index = 0xffffffffu;
        return;
    }

    uint state = random_seed;
    float shadow_occlusion = ground_shadow_occlusion(world_position, ground_normal, state);
    float receiver_strength = ground.settings.y * ground.position_opacity.w;
    float shadow_alpha = shadow_occlusion * receiver_strength;
    bool toon = scene.ground_shading_model == ShadingModel::Toon;
    float4 toon_shadow = toon
        ? toon_ground_shadow(scene, shadow_occlusion, receiver_strength, float2(DispatchRaysIndex().xy) + 0.5)
        : float4(0.0);
    GroundReflectionTracer reflection_tracer;
    float4 reflection = ground_reflection(
        scene, ground, world_position, ground_normal, world_direction,
        payload.path_bounce, state, reflection_tracer);
    if (payload.transmitted != 0)
    {
        composite_over(payload.background, reflection);
        if (toon)
        {
            payload.background.rgb = lerp(payload.background.rgb, toon_shadow.rgb, toon_shadow.a);
            payload.color.rgb = lerp(payload.color.rgb, toon_shadow.rgb, toon_shadow.a);
        }
        else
        {
            payload.background.rgb *= 1.0 - shadow_alpha;
            payload.color.rgb *= 1.0 - shadow_alpha;
        }
        return;
    }
    composite_over(payload.color, reflection);
    if (toon)
        composite_over(payload.color, toon_shadow);
    else
        composite_ground_shadow(payload.color, shadow_alpha);
}

RayPayload trace_surface(float2 sample_position, uint2 dimensions, bool probe, uint random_seed)
{
    RayPayload payload = empty_payload(probe ? 1u : 0u, 0u, random_seed, 0u);
    CameraRay camera = camera_ray(scene, sample_position, dimensions, !probe, random_seed);
    if (!camera.valid)
        return payload;
    TraceRay(scene_acceleration, RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES, 0xff, 0, 0, 0, camera.object_ray, payload);
    if (!probe)
        composite_virtual_surfaces(payload, camera.ground_origin, camera.world_direction, random_seed);
    return payload;
}

struct ObjToonTextureTracer : IToonTextureTracer
{
    ToonTextureSample sample(float2 position, uint2 dimensions)
    {
        RayPayload payload = trace_surface(position, dimensions, true, 0);
        ToonTextureSample result = { payload.hit != 0, payload.color.rgb, payload.normal, payload.depth };
        return result;
    }
};

struct ObjRegionOutlineStorage : IRegionOutlineStorage
{
    float4 guide(float2 position, uint2 dimensions)
    {
        if (any(position < float2(0.0)) || any(position >= float2(dimensions)))
            return float4(0.0, 0.0, 0.0, RAY_MAXIMUM);
        return outline_guide[uint2(position)];
    }

    float2 distance(float2 position, uint2 dimensions)
    {
        if (any(position < float2(0.0)) || any(position >= float2(dimensions)))
            return float2(RAY_MAXIMUM);
        return outline_distance[uint2(position)];
    }
};

struct ObjOutlineTracer : IOutlineTracer
{
    OutlineSurface trace(float2 position, uint2 dimensions, uint sample_index)
    {
        RayPayload payload = trace_surface(position, dimensions, true, sample_index);
        OutlineSurface result = { payload.hit, payload.normal, payload.depth, payload.facing };
        return result;
    }
};

[shader("raygeneration")]
void raygen_main()
{
    uint2 pixel = DispatchRaysIndex().xy;
    uint2 dimensions = DispatchRaysDimensions().xy;
    SamplingBudget budget = scene.sampling;
    SampleMoments moments = { float4(0.0), float4(0.0), float4(0.0), 0u };
    for (uint sample_index = 0u; sample_index < budget.maximum_samples; ++sample_index)
    {
        float2 offset = sample_offset(budget, scene.toon.anti_aliasing, sample_index, pixel);
        RayPayload sample = trace_surface(
            float2(pixel) + 0.5 + offset, dimensions, false, random_seed(pixel, sample_index));
        if (accumulate_sample(moments, budget, sample.color, sample.background))
            break;
    }
    float4 color = moments.color;
    bool outlines = scene.toon.outline_mode != OutlineMode::Off;
    if (outlines && scene.toon.outline_method == OutlineMethod::RegionBoundary)
    {
        RayPayload guide = trace_surface(float2(pixel) + 0.5, dimensions, true, 0);
        outline_guide[pixel] = guide.hit != 0
            ? float4(guide.normal, guide.depth)
            : float4(0.0, 0.0, 0.0, RAY_MAXIMUM);
    }
    if (outlines && scene.toon.outline_method != OutlineMethod::RegionBoundary)
    {
        ObjOutlineTracer outline_tracer;
        color = apply_traced_outline(color, float2(pixel) + 0.5, dimensions, scene.toon, outline_tracer);
    }
    if (scene.toon.shading_model == ShadingModel::Toon)
        color.rgb = toon_palette_quantize(color.rgb, scene.toon.color_levels);
    if (scene.pbr.denoising != 0)
    {
        RayPayload guide = trace_surface(float2(pixel) + 0.5, dimensions, true, 0);
        denoiser_beauty[pixel] = color;
        denoiser_background[pixel] = moments.background;
        denoiser_albedo[pixel] = guide.hit != 0 ? float4(guide.color.rgb, 1.0) : float4(0.0);
        denoiser_normal[pixel] = guide.hit != 0 ? float4(guide.normal, 1.0) : float4(0.0);
    }
    else
        output_image[pixel] = color;
}

[shader("raygeneration")]
void outline_distance_main()
{
    uint2 pixel = DispatchRaysIndex().xy;
    uint2 dimensions = DispatchRaysDimensions().xy;
    if (scene.toon.outline_mode == OutlineMode::Off
        || scene.toon.outline_method != OutlineMethod::RegionBoundary)
        return;
    ObjRegionOutlineStorage storage;
    outline_distance[pixel] = region_horizontal_outline_distances(
        float2(pixel) + 0.5, dimensions, scene.toon.outline_mode, scene.toon, storage);
}

[shader("raygeneration")]
void outline_main()
{
    uint2 pixel = DispatchRaysIndex().xy;
    uint2 dimensions = DispatchRaysDimensions().xy;
    if (scene.toon.outline_mode == OutlineMode::Off
        || scene.toon.outline_method != OutlineMethod::RegionBoundary)
        return;
    ObjRegionOutlineStorage storage;
    if (sample_region_outline(float2(pixel) + 0.5, dimensions, scene.toon, storage) == 0.0)
        return;
    bool denoising = scene.pbr.denoising != 0;
    float4 color = composite_outline(
        denoising ? denoiser_beauty[pixel] : output_image[pixel], 1.0, scene.toon);
    if (scene.toon.shading_model == ShadingModel::Toon)
        color.rgb = toon_palette_quantize(color.rgb, scene.toon.color_levels);
    if (denoising)
        denoiser_beauty[pixel] = color;
    else
        output_image[pixel] = color;
}

[shader("miss")]
void primary_miss(inout RayPayload payload)
{
    payload.color = float4(0.0);
    payload.background = float4(0.0);
    payload.normal = float3(0.0);
    payload.depth = RAY_MAXIMUM;
    payload.ray_distance = RAY_MAXIMUM;
    payload.facing = 0.0;
    payload.hit = 0;
    payload.material_index = 0xffffffffu;
    if (payload.path_bounce == 0)
        return;

    float3 world_origin = mul(scene.model, float4(WorldRayOrigin(), 1.0)).xyz;
    float3 world_direction = normalize(mul(scene.model, float4(WorldRayDirection(), 0.0)).xyz);
    SharedCompositeSampler sampler;
    if (payload.transmitted != 0
        && shared_sample_transmission_background(
            scene, sampler, world_origin, world_direction, payload.background))
        return;

    bool has_environment = shared_environment_enabled(scene);
    bool composed_hit = false;
    float3 environment = has_environment
        ? sample_environment(world_origin, world_direction, 0.0, composed_hit)
        : float3(0.0);
    if (!composed_hit)
        environment *= scene.environment.intensity;
    payload.color = float4(environment, has_environment ? 1.0 : 0.0);
}

[shader("miss")]
void shadow_miss(inout ShadowPayload payload)
{
    payload.visible = 1;
}

[shader("anyhit")]
void alpha_any_hit(
    inout RayPayload _payload,
    in BuiltInTriangleIntersectionAttributes attributes)
{
    if (!candidate_hit_accepted(
        InstanceID(), GeometryIndex(), PrimitiveIndex(), attributes.barycentrics))
        IgnoreHit();
}

[shader("anyhit")]
void shadow_alpha_any_hit(
    inout ShadowPayload payload,
    in BuiltInTriangleIntersectionAttributes attributes)
{
    float3 world_direction = normalize(mul(scene.model, float4(WorldRayDirection(), 0.0)).xyz);
    payload.transmittance *= surface_shadow_transmittance(
        InstanceID(), GeometryIndex(), PrimitiveIndex(), attributes.barycentrics, world_direction);
    if (max(payload.transmittance.r, max(payload.transmittance.g, payload.transmittance.b))
        <= RAY_MINIMUM)
    {
        payload.transmittance = float3(0.0);
        return;
    }
    IgnoreHit();
}

[shader("closesthit")]
void closest_hit(
    inout RayPayload payload,
    in BuiltInTriangleIntersectionAttributes attributes)
{
    ComputeSurface surface = load_surface(
        InstanceID(), GeometryIndex(), PrimitiveIndex(), attributes.barycentrics);
    MeshMaterial mesh_material = mesh_materials[surface.material_index];
    PbrSettings surface_pbr = material_pbr(mesh_material);
    ToonSettings surface_toon = scene.toon;

    float3 view = -normalize(mul(scene.model, float4(WorldRayDirection(), 0.0)).xyz);
    bool front_face = dot(surface.normal, view) >= 0.0;
    if (!front_face)
        surface.normal = -surface.normal;

    payload.normal = surface.normal;
    payload.depth = length(scene.camera_position.xyz - surface.world_position);
    float3 world_ray_origin = mul(scene.model, float4(WorldRayOrigin(), 1.0)).xyz;
    payload.ray_distance = length(surface.world_position - world_ray_origin);
    payload.facing = 1.0 - saturate(dot(surface.normal, view));
    payload.hit = 1;
    payload.material_index = surface.material_index;
    float alpha = mesh_material.flags.x != 0 ? surface.mesh_base_color.a : scene.base_color.a;
    if (payload.probe != 0)
    {
        payload.color = float4(surface.base_color, surface.mesh_base_color.a);
        return;
    }
    if (surface_toon.shading_model == ShadingModel::Depth)
    {
        payload.color = float4(float3(depth_buffer_value(scene, surface.world_position)), alpha);
        return;
    }

    if (surface_toon.shading_model == ShadingModel::Toon
        && surface_toon.texture_filter == ToonTextureFilter::Kuwahara
        && mesh_material.flags.x != 0
        && mesh_material.base_color_texture.settings.x != 0)
    {
        ObjToonTextureTracer kuwahara_tracer;
        surface.base_color = toon_screen_space_kuwahara(
            surface.base_color,
            surface.normal,
            payload.depth,
            float2(DispatchRaysIndex().xy) + 0.5,
            DispatchRaysDimensions().xy,
            surface_toon,
            kuwahara_tracer);
    }

    bool toon = surface_toon.shading_model == ShadingModel::Toon;
    bool path_tracing = scene.pbr.path_tracing != PathTracingMode::Off;
    bool stochastic_transport = path_tracing || surface_pbr.transmission > 0.0;
    uint state = payload.random_seed;
    SharedShadowTracer shadow_tracer;
    ToonDirectLighting toon_lighting;
    float3 color = float3(0.0);
    if (toon)
    {
        toon_lighting = integrate_toon_direct_lights(
            scene, surface.world_position, surface.normal, view, surface_toon, shadow_tracer);
    }
    else
    {
        uint light_samples = stochastic_transport ? 1u : uint(scene.pbr.light_sampling_quality);
        color = integrate_pbr_direct_lights(
            scene, surface.world_position, surface.normal, view,
            surface.base_color, surface.metallic, surface.roughness,
            surface_pbr, light_samples, path_tracing, state, shadow_tracer);
    }

    float3 env_diffuse = float3(0.0);
    float3 env_reflection = float3(0.0);
    if (!toon && stochastic_transport && shared_environment_enabled(scene))
    {
        SharedPbrEnvironmentTracer env_tracer;
        color += integrate_pbr_environment(
            scene, surface.world_position, surface.normal, view,
            surface.base_color, surface.metallic, surface.roughness,
            surface_pbr, state, env_tracer);
    }
    else if (!stochastic_transport || toon)
    {
        sample_surface_environment(
            surface.world_position, surface.normal, view, surface.roughness,
            env_diffuse, env_reflection);
        if (!toon)
            color += surface_static_environment(surface, view, surface_pbr, env_diffuse, env_reflection);
    }

    float4 background = float4(0.0);
    if (!toon && stochastic_transport && payload.path_bounce < uint(scene.sampling.transport_bounces))
    {
        PbrSample sample = pbr_sample(
            surface.normal, view, front_face,
            surface.base_color, surface.metallic, surface.roughness, surface_pbr, state);
        float survival = 1.0;
        if (sample.valid && payload.path_bounce >= 2)
        {
            survival = clamp(max(sample.weight.r, max(sample.weight.g, sample.weight.b)), 0.1, 0.95);
            sample.valid = random_float(state) <= survival;
        }
        if (sample.valid)
        {
            float side = dot(sample.direction, surface.normal) >= 0.0 ? 1.0 : -1.0;
            float3 origin = surface.world_position + surface.normal * (RAY_MINIMUM * side);
            RayDesc bounce_ray = make_object_ray(scene, origin, sample.direction);
            RayPayload bounce = empty_payload(
                0u, payload.path_bounce + 1, state,
                payload.transmitted != 0 || sample.refracted ? 1u : 0u);
            TraceRay(scene_acceleration, RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES, 0xff, 0, 0, 0, bounce_ray, bounce);
            composite_virtual_surfaces(bounce, origin, sample.direction, state);
            float env_mis = bounce.hit == 0 && shared_environment_enabled(scene) && !sample.delta
                ? power_heuristic(sample.pdf, SHARED_UNIFORM_ENVIRONMENT_PDF)
                : 1.0;
            color += bounce.color.rgb * sample.weight * env_mis / survival;
            background.rgb += bounce.background.rgb * sample.weight / survival;
            background.a = saturate(background.a
                + bounce.background.a * max(sample.weight.r, max(sample.weight.g, sample.weight.b)) / survival);
        }
    }

    if (toon)
        color = toon_surface_color(
            surface.base_color, surface.normal, view, float2(DispatchRaysIndex().xy) + 0.5,
            env_diffuse * 0.25, env_reflection * surface.metallic, surface_toon, toon_lighting);

    if (payload.path_bounce == 0)
    {
        color *= scene.material.z;
        if (scene.pbr.denoising == 0)
            color = display_radiance(color, background.rgb);
    }
    payload.color = float4(color, alpha);
    payload.background = background;
}
