#include "modules/scene-parameter.slang"
import render_3d_abi;
import render_3d_composite;
import render_3d_ground;
import render_3d_material;
import render_3d_normals;
import render_3d_outline;
import render_3d_pbr;
import render_3d_sampling;
import render_3d_toon;

struct OutputSize
{
    uint width;
    uint height;
    uint denoising;
    uint guides;
};

struct ComputePbr
{
    uint4 modes;
    float4 surface;
    float ior;
    float3 padding;
};

struct ComputeMaterial
{
    float4 base_color;
    float4 metallic_roughness_normal_alpha;
    uint4 flags;
    TextureMapping base_color_texture;
    TextureMapping metallic_roughness_texture;
    TextureMapping normal_texture;
    uint4 surface;
    ComputePbr pbr;
};

#ifdef SHRIMPLY_SOFTWARE_RAYS
#include "modules/obj-software-resources.slang"
#else
#define OUTPUT_TEXEL(pixel) pixel
#define OBJECT_SHADING_MODEL scene.toon.shading_model
#define OBJECT_TRANSPORT true
#define OBJECT_GROUNDS true
#define OBJECT_GROUND_REFLECTIONS true
ConstantBuffer<SceneUniforms> scene;
ConstantBuffer<OutputSize> output_size;
ConstantBuffer<OutputSize> composite_size;
RaytracingAccelerationStructure scene_acceleration;
StructuredBuffer<float4> positions;
StructuredBuffer<float4> normals;
StructuredBuffer<float4> tangents;
StructuredBuffer<float4> tex_coords_0;
StructuredBuffer<float4> tex_coords_1;
StructuredBuffer<float4> vertex_colors;
StructuredBuffer<ComputeMaterial> materials;
Texture2D<float4> material_texture;
SamplerState material_sampler;
Texture2D<float4> environment_texture;
SamplerState environment_sampler;
Texture2D<float4> composite_texture;
StructuredBuffer<uint> composite_pixels;
RWTexture2D<float4> composite_texture_output;
StructuredBuffer<MeshInstance> mesh_instances;
RWStructuredBuffer<uint> output_pixels;
RWStructuredBuffer<float4> outline_guide;
RWStructuredBuffer<float2> outline_distance;
RWTexture2D<float4> denoiser_beauty;
RWTexture2D<float4> denoiser_background;
RWTexture2D<float4> denoiser_alpha;
RWTexture2D<float4> denoiser_depth_normal;
Texture2D<float4> denoised_texture;
Texture2D<float4> denoised_background_texture;
Texture2D<float4> denoised_alpha_texture;
#endif

#define OBJ_COMPOSITE_TEXTURE composite_texture
#define OBJ_MATERIALS materials
#define OBJ_MATERIAL_TYPE ComputeMaterial
#define OBJ_BASE_COLOR(m) (m).base_color

PbrSettings material_pbr(ComputeMaterial material)
{
    if (material.flags.w == 0)
        return scene.pbr;
    PbrSettings result;
    result.path_tracing = PathTracingMode(material.pbr.modes.x);
    result.light_sampling_quality = LightSamplingQuality(material.pbr.modes.y);
    result.render_quality = RenderQuality(material.pbr.modes.z);
    result.denoising = material.pbr.modes.w;
    result.subsurface = material.pbr.surface.x;
    result.clearcoat = material.pbr.surface.y;
    result.sheen = material.pbr.surface.z;
    result.transmission = material.pbr.surface.w;
    result.ior = material.pbr.ior;
    result._padding = material.pbr.padding;
    return result;
}

#include "modules/obj-common.slang"

float3 shadow_visibility(
    float3 world_position,
    float3 world_normal,
    float3 world_direction,
    float maximum)
{
    RayDesc ray = make_shadow_ray(scene, world_position, world_normal, world_direction, maximum);
    RayQuery<RAY_FLAG_FORCE_NON_OPAQUE | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES> query;
    query.TraceRayInline(scene_acceleration, RAY_FLAG_NONE, 0xff, ray);
    float3 visibility = float3(1.0);
    while (query.Proceed())
    {
        if (query.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE)
            continue;
        visibility *= surface_shadow_transmittance(
            query.CandidateInstanceIndex(),
            query.CandidateGeometryIndex(),
            query.CandidatePrimitiveIndex(),
            query.CandidateTriangleBarycentrics(),
            world_direction);
        if (max(visibility.r, max(visibility.g, visibility.b)) <= RAY_MINIMUM)
            query.CommitNonOpaqueTriangleHit();
    }
    return query.CommittedStatus() == COMMITTED_NOTHING ? visibility : 0.0;
}

uint pack_color(float4 color)
{
    uint4 value = uint4(round(saturate(color) * 255.0));
    return value.r | (value.g << 8) | (value.b << 16) | (value.a << 24);
}

float4 unpack_color(uint color)
{
    return float4(color & 0xffu, (color >> 8) & 0xffu, (color >> 16) & 0xffu, color >> 24) / 255.0;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void obj_composite_upload_compute(uint3 thread_id : SV_DispatchThreadID)
{
    uint2 pixel = thread_id.xy;
    uint2 dimensions = uint2(composite_size.width, composite_size.height);
    if (pixel.x >= dimensions.x || pixel.y >= dimensions.y)
        return;
    composite_texture_output[OUTPUT_TEXEL(pixel)] = unpack_color(
        composite_pixels[pixel.y * dimensions.x + pixel.x]);
}

bool trace_surface_hit(RayDesc ray, out ComputeSurface surface, out float ray_distance)
{
    RayQuery<RAY_FLAG_FORCE_NON_OPAQUE | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES> query;
    query.TraceRayInline(scene_acceleration, RAY_FLAG_NONE, 0xff, ray);
    while (query.Proceed())
    {
        if (query.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE
            && candidate_hit_accepted(
                query.CandidateInstanceIndex(),
                query.CandidateGeometryIndex(),
                query.CandidatePrimitiveIndex(),
                query.CandidateTriangleBarycentrics()))
            query.CommitNonOpaqueTriangleHit();
    }
    if (query.CommittedStatus() != COMMITTED_TRIANGLE_HIT)
    {
        ray_distance = RAY_MAXIMUM;
        return false;
    }
    surface = load_surface(
        query.CommittedInstanceIndex(),
        query.CommittedGeometryIndex(),
        query.CommittedPrimitiveIndex(),
        query.CommittedTriangleBarycentrics());
    ray_distance = query.CommittedRayT();
    return true;
}

OutlineSurface trace_outline_surface(float2 position, uint2 dimensions, uint sample_index)
{
    OutlineSurface miss = { 0u, float3(0.0), RAY_MAXIMUM, 0.0 };
    CameraRay camera = camera_ray(scene, position, dimensions, false, sample_index);
    ComputeSurface surface;
    float ray_distance;
    if (!camera.valid || !trace_surface_hit(camera.object_ray, surface, ray_distance))
        return miss;
    float3 view = -camera.world_direction;
    if (dot(surface.normal, view) < 0.0)
        surface.normal = -surface.normal;
    OutlineSurface result = {
        1u,
        surface.normal,
        length(scene.camera_position.xyz - surface.world_position),
        1.0 - saturate(dot(surface.normal, view))
    };
    return result;
}

struct ComputeOutlineTracer : IOutlineTracer
{
    OutlineSurface trace(float2 position, uint2 dimensions, uint sample_index)
    {
        return trace_outline_surface(position, dimensions, sample_index);
    }
};

struct ComputeRegionOutlineStorage : IRegionOutlineStorage
{
    float4 guide(float2 position, uint2 dimensions)
    {
        if (any(position < float2(0.0)) || any(position >= float2(dimensions)))
            return float4(0.0, 0.0, 0.0, RAY_MAXIMUM);
        uint2 pixel = uint2(position);
        return outline_guide[pixel.y * dimensions.x + pixel.x];
    }

    float2 distance(float2 position, uint2 dimensions)
    {
        if (any(position < float2(0.0)) || any(position >= float2(dimensions)))
            return float2(RAY_MAXIMUM);
        uint2 pixel = uint2(position);
        return outline_distance[pixel.y * dimensions.x + pixel.x];
    }
};

struct ComputeToonTextureTracer : IToonTextureTracer
{
    ToonTextureSample sample(float2 position, uint2 dimensions)
    {
        ToonTextureSample result = { false, float3(0.0), float3(0.0), RAY_MAXIMUM };
        CameraRay camera = camera_ray(scene, position, dimensions, false, 0u);
        ComputeSurface surface;
        float ray_distance;
        if (!camera.valid || !trace_surface_hit(camera.object_ray, surface, ray_distance))
            return result;
        float3 view = -camera.world_direction;
        if (dot(surface.normal, view) < 0.0)
            surface.normal = -surface.normal;
        result.hit = true;
        result.color = surface.base_color;
        result.normal = surface.normal;
        result.depth = length(scene.camera_position.xyz - surface.world_position);
        return result;
    }
};

float3 pbr_direct_lighting(ComputeSurface surface, float3 world_direction, inout uint seed)
{
    float3 view = -world_direction;
    if (dot(surface.normal, view) < 0.0)
        surface.normal = -surface.normal;
    PbrSettings surface_pbr = material_pbr(materials[surface.material_index]);
    bool path_tracing = scene.pbr.path_tracing != PathTracingMode::Off;
    bool stochastic_transport = OBJECT_TRANSPORT && (path_tracing || surface_pbr.transmission > 0.0);
    uint light_samples = stochastic_transport ? 1u : uint(scene.pbr.light_sampling_quality);
    SharedShadowTracer tracer;
    return integrate_pbr_direct_lights(
        scene, surface.world_position, surface.normal, view,
        surface.base_color, surface.metallic, surface.roughness,
        surface_pbr, light_samples, path_tracing, seed, tracer);
}

ComputeSurface prepare_lighting_surface(ComputeSurface surface, float3 world_direction, uint2 pixel)
{
    ComputeMaterial material = materials[surface.material_index];
    if (dot(surface.normal, -world_direction) < 0.0)
        surface.normal = -surface.normal;
    if (OBJECT_SHADING_MODEL == ShadingModel::Toon
        && scene.toon.texture_filter == ToonTextureFilter::Kuwahara
        && material.flags.x != 0
        && material.base_color_texture.settings.x != 0)
    {
        ComputeToonTextureTracer tracer;
        surface.base_color = toon_screen_space_kuwahara(
            surface.base_color,
            surface.normal,
            length(scene.camera_position.xyz - surface.world_position),
            float2(pixel) + 0.5,
            uint2(output_size.width, output_size.height),
            scene.toon,
            tracer);
    }
    return surface;
}

float3 surface_display_color(float3 color, uint path_bounce)
{
    if (path_bounce == 0u)
    {
        color *= scene.material.z;
        if (scene.pbr.denoising == 0u)
            color = tone_map_srgb(color);
    }
    return color;
}

struct TransportResult
{
    float3 radiance;
    float3 background;
    float alpha;
};

struct GroundTransportContinuation
{
    GroundReflectionRay reflection;
    float4 virtual_color;
    float3 radiance;
    float3 background;
    float3 throughput;
    float alpha;
    float shadow_occlusion;
    float receiver_strength;
    uint transmitted;
};

// Transport lighting and advancement share one implementation across backends.
// A wavefront host dispatches the same two steps that the monolithic wrapper loops.
#include "modules/obj-compute-transport.slang"
#include "modules/obj-compute-sampling.slang"

void object_finish_pixel(uint2 pixel, uint2 dimensions, float4 color, float4 background)
{
    if (scene.toon.outline_mode != OutlineMode::Off
        && scene.toon.outline_method != OutlineMethod::RegionBoundary)
    {
        ComputeOutlineTracer tracer;
        color = apply_traced_outline(color, float2(pixel) + 0.5, dimensions, scene.toon, tracer);
    }
    if (OBJECT_SHADING_MODEL == ShadingModel::Toon)
        color.rgb = toon_palette_quantize(color.rgb, scene.toon.color_levels);
    uint pixel_index = pixel.y * dimensions.x + pixel.x;
    if (output_size.denoising != 0)
    {
        denoiser_beauty[OUTPUT_TEXEL(pixel)] = color;
#ifdef SHRIMPLY_SOFTWARE_RAYS
        // Refraction shares the beauty coverage for edge-aware spatial filtering.
        // Final output alpha remains in the separate, unfiltered coverage buffer.
        denoiser_background[OUTPUT_TEXEL(pixel)] = float4(background.rgb, color.a);
#else
        denoiser_background[OUTPUT_TEXEL(pixel)] = background;
#endif
        denoiser_alpha[OUTPUT_TEXEL(pixel)] = color.aaaa;
#ifdef SHRIMPLY_SOFTWARE_RAYS
        CameraRay camera = camera_ray(scene, float2(pixel) + 0.5, dimensions, false, 0u);
        ComputeSurface guide;
        float distance;
        bool hit = camera.valid && trace_surface_hit(camera.object_ray, guide, distance);
        if (hit && dot(guide.normal, -camera.world_direction) < 0.0)
            guide.normal = -guide.normal;
        denoiser_depth_normal[OUTPUT_TEXEL(pixel)] = hit
            ? float4(length(scene.camera_position.xyz - guide.world_position), guide.normal)
            : float4(RAY_MAXIMUM, 0.0, 0.0, 0.0);
        if (output_size.guides != 0)
            denoiser_albedo[OUTPUT_TEXEL(pixel)] = hit ? float4(guide.base_color, 1.0) : float4(0.0);
#else
        OutlineSurface guide = trace_outline_surface(float2(pixel) + 0.5, dimensions, 0u);
        denoiser_depth_normal[OUTPUT_TEXEL(pixel)] = guide.hit != 0
            ? float4(guide.depth, guide.normal)
            : float4(RAY_MAXIMUM, 0.0, 0.0, 0.0);
#endif
    }
    else
        output_pixels[pixel_index] = pack_color(color);
    if (scene.toon.outline_mode != OutlineMode::Off
        && scene.toon.outline_method == OutlineMethod::RegionBoundary)
    {
        OutlineSurface guide = trace_outline_surface(float2(pixel) + 0.5, dimensions, 0u);
        outline_guide[pixel_index] = guide.hit != 0
            ? float4(guide.normal, guide.depth)
            : float4(0.0, 0.0, 0.0, RAY_MAXIMUM);
    }
}

[shader("compute")]
[numthreads(8, 8, 1)]
void obj_compute(uint3 thread_id : SV_DispatchThreadID)
{
    uint2 pixel = thread_id.xy;
    uint2 dimensions = uint2(output_size.width, output_size.height);
    if (pixel.x >= dimensions.x || pixel.y >= dimensions.y)
        return;

    SamplingBudget budget = scene.sampling;
    SampleMoments moments = { float4(0.0), float4(0.0), float4(0.0), 0u };
    for (uint sample_index = 0u; sample_index < budget.maximum_samples; ++sample_index)
    {
        float2 offset = sample_offset(budget, scene.toon.anti_aliasing, sample_index, pixel);
        float4 sample_background;
        float4 sample_color = render_sample(
            float2(pixel) + 0.5 + offset, pixel, dimensions,
            random_seed(pixel, sample_index), sample_background);
        if (accumulate_sample(moments, budget, sample_color, sample_background))
            break;
    }
    object_finish_pixel(pixel, dimensions, moments.color, moments.background);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void obj_denoise_composite_compute(uint3 thread_id : SV_DispatchThreadID)
{
    uint2 pixel = thread_id.xy;
    uint2 dimensions = uint2(output_size.width, output_size.height);
    if (pixel.x >= dimensions.x || pixel.y >= dimensions.y)
        return;
    float3 color = display_radiance(
        denoised_texture[OUTPUT_TEXEL(pixel)].rgb,
        denoised_background_texture[OUTPUT_TEXEL(pixel)].rgb);
    output_pixels[pixel.y * dimensions.x + pixel.x] = pack_color(
        float4(color, denoised_alpha_texture[OUTPUT_TEXEL(pixel)].r));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void obj_outline_distance_compute(uint3 thread_id : SV_DispatchThreadID)
{
    uint2 pixel = thread_id.xy;
    uint2 dimensions = uint2(output_size.width, output_size.height);
    if (pixel.x >= dimensions.x || pixel.y >= dimensions.y)
        return;
    ComputeRegionOutlineStorage storage;
    outline_distance[pixel.y * dimensions.x + pixel.x] = region_horizontal_outline_distances(
        float2(pixel) + 0.5, dimensions, scene.toon.outline_mode, scene.toon, storage);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void obj_outline_compute(uint3 thread_id : SV_DispatchThreadID)
{
    uint2 pixel = thread_id.xy;
    uint2 dimensions = uint2(output_size.width, output_size.height);
    if (pixel.x >= dimensions.x || pixel.y >= dimensions.y)
        return;
    ComputeRegionOutlineStorage storage;
    float coverage = sample_region_outline(float2(pixel) + 0.5, dimensions, scene.toon, storage);
    if (coverage == 0.0)
        return;
    uint pixel_index = pixel.y * dimensions.x + pixel.x;
    float4 color = composite_outline(
        output_size.denoising != 0
            ? denoiser_beauty[OUTPUT_TEXEL(pixel)]
            : unpack_color(output_pixels[pixel_index]),
        coverage,
        scene.toon);
    if (OBJECT_SHADING_MODEL == ShadingModel::Toon)
        color.rgb = toon_palette_quantize(color.rgb, scene.toon.color_levels);
    if (output_size.denoising != 0)
    {
        denoiser_beauty[OUTPUT_TEXEL(pixel)] = color;
        denoiser_alpha[OUTPUT_TEXEL(pixel)] = color.aaaa;
    }
    else
        output_pixels[pixel_index] = pack_color(color);
}

#include "modules/obj-compute-surface.slang"
#include "modules/obj-wavefront.slang"
