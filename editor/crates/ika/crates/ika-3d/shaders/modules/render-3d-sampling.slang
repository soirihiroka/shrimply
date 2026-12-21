#include "scene-parameter.slang"

module render_3d_sampling;

import render_3d_abi;

public static const float RAY_MINIMUM = 0.001;
public static const float RAY_MAXIMUM = 100000.0;
public static const float PI = 3.14159265358979323846;
public static const uint MINIMUM_VARIANCE_SAMPLES = 2u;

static const float GOLDEN_ANGLE = 2.39996322972865332;
static const uint PIXEL_HASH_X = 0x9e3779b9u;
static const uint PIXEL_HASH_Y = 0x85ebca6bu;
static const uint SAMPLE_HASH = 0xc2b2ae35u;
static const uint HASH_MULTIPLIER_A = 0x7feb352du;
static const uint HASH_MULTIPLIER_B = 0x846ca68bu;
static const float UINT_TO_UNIT_FLOAT = 1.0 / 4294967296.0;
static const float3 LINEAR_LUMINANCE_WEIGHTS = float3(0.2126, 0.7152, 0.0722);
static const float MINIMUM_ADAPTIVE_MEAN = 0.02;

public struct CameraRay {
    public RayDesc object_ray;
    public float3 world_origin;
    public float3 world_direction;
    public float3 ground_origin;
    public bool valid;
};

public struct SampleMoments {
    public float4 color;
    public float4 background;
    public float4 squared_error;
    public uint count;
};

public interface IShadowTracer {
    float3 shadow(float3 world_position, float3 normal, float3 direction, float maximum);
}

public float luminance(float3 color) { return dot(color, LINEAR_LUMINANCE_WEIGHTS); }
public float3 barycentric_weights(float2 uv) { return float3(1.0 - uv.x - uv.y, uv.x, uv.y); }
public bool in_bounds(float2 p, uint2 dims) { return !any(p < float2(0.0)) && !any(p >= float2(dims)); }
public float3 camera_axis(float4x4 camera_world, float3 axis) { return normalize(mul(camera_world, float4(axis, 0.0)).xyz); }
public float3 camera_forward(SCENE_UNIFORMS scene) { return camera_axis(scene.camera_world, float3(0.0, 0.0, -1.0)); }

public float depth_buffer_value(SCENE_UNIFORMS scene, float3 world_position) {
    float4 clip = mul(scene.view_projection, float4(world_position, 1.0));
    return saturate(clip.z / max(abs(clip.w), RAY_MINIMUM));
}

public RayDesc make_object_ray(SCENE_UNIFORMS scene, float3 origin, float3 direction) {
    RayDesc ray = {
        mul(scene.model_inverse, float4(origin, 1.0)).xyz,
        RAY_MINIMUM,
        normalize(mul(scene.model_inverse, float4(direction, 0.0)).xyz),
        RAY_MAXIMUM
    };
    return ray;
}

public RayDesc make_shadow_ray(SCENE_UNIFORMS scene, float3 pos, float3 normal, float3 dir, float maximum) {
    float3 world_origin = pos + normal * RAY_MINIMUM;
    float3 object_origin = mul(scene.model_inverse, float4(world_origin, 1.0)).xyz;
    float3 object_target = mul(scene.model_inverse, float4(world_origin + dir * maximum, 1.0)).xyz;
    float3 delta = object_target - object_origin;
    RayDesc ray = { object_origin, RAY_MINIMUM, normalize(delta), max(length(delta) - RAY_MINIMUM, RAY_MINIMUM) };
    return ray;
}

public bool point_light_sample(
    PointLight light, float3 sampled_position, float3 world_position,
    out float3 direction, out float distance, out float3 radiance) {
    float3 delta = sampled_position - world_position;
    float distance_squared = dot(delta, delta);
    distance = sqrt(distance_squared);
    direction = delta / max(distance, RAY_MINIMUM);
    radiance = float3(0.0);
    if (distance >= light.range_padding.x)
        return false;
    float atten = 1.0 - distance / light.range_padding.x;
    float falloff = (atten * atten) / max(distance_squared, 0.01);
    radiance = light.color_intensity.rgb * light.color_intensity.w * falloff;
    return true;
}

public uint hash_finalize(uint state) {
    state ^= state >> 16;
    state *= HASH_MULTIPLIER_A;
    state ^= state >> 15;
    state *= HASH_MULTIPLIER_B;
    return state ^ (state >> 16);
}

public uint random_seed(uint2 pixel, uint sample_index) {
    return hash_finalize(pixel.x * PIXEL_HASH_X ^ pixel.y * PIXEL_HASH_Y ^ sample_index * SAMPLE_HASH);
}

public float random_float(inout uint state) {
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    return float(state) * UINT_TO_UNIT_FLOAT;
}

public float2 random_disk(inout uint state) {
    float radius = sqrt(random_float(state));
    float angle = 2.0 * PI * random_float(state);
    return radius * float2(cos(angle), sin(angle));
}

public void tangent_frame(float3 normal, out float3 tangent, out float3 bitangent) {
    tangent = normalize(abs(normal.y) < 0.999
        ? cross(normal, float3(0.0, 1.0, 0.0))
        : cross(normal, float3(1.0, 0.0, 0.0)));
    bitangent = cross(normal, tangent);
}

public float3 local_to_world(float3 local, float3 normal) {
    float3 tangent, bitangent;
    tangent_frame(normal, tangent, bitangent);
    return normalize(local.x * tangent + local.y * bitangent + local.z * normal);
}

public float3 sample_cosine_hemisphere(float3 normal, inout uint state) {
    float2 disk = random_disk(state);
    return local_to_world(float3(disk, sqrt(max(0.0, 1.0 - dot(disk, disk)))), normal);
}

public float3 sample_unit_sphere(inout uint state) {
    float z = 1.0 - 2.0 * random_float(state);
    float angle = 2.0 * PI * random_float(state);
    float radius = sqrt(max(0.0, 1.0 - z * z));
    return float3(radius * cos(angle), radius * sin(angle), z);
}

public float3 sample_cone(float3 axis, float angular_radius, inout uint state) {
    if (angular_radius <= 0.0)
        return axis;
    float cosine = lerp(1.0, cos(angular_radius), random_float(state));
    float sine = sqrt(max(0.0, 1.0 - cosine * cosine));
    float angle = 2.0 * PI * random_float(state);
    return local_to_world(float3(sine * cos(angle), sine * sin(angle), cosine), axis);
}

public float2 stochastic_pixel_offset(uint index, uint count, uint2 pixel) {
    float radius = sqrt((float(index) + 0.5) / float(max(count, 1u))) * 0.48;
    uint seed = random_seed(pixel, 0);
    float angle = float(index) * GOLDEN_ANGLE + 2.0 * PI * random_float(seed);
    return float2(cos(angle), sin(angle)) * radius;
}

public float2 anti_aliasing_offset(uint index, AntiAliasing strategy, uint2 pixel) {
    if (strategy == AntiAliasing::RotatedGrid2x)
        return index == 0 ? float2(-0.25, 0.25) : float2(0.25, -0.25);
    if (strategy == AntiAliasing::Grid4x)
        return float2((index & 1) == 0 ? -0.25 : 0.25, (index & 2) == 0 ? -0.25 : 0.25);
    if (strategy == AntiAliasing::Stochastic8x)
        return stochastic_pixel_offset(index, 8, pixel);
    return float2(0.0);
}

public float2 sample_offset(SamplingBudget budget, AntiAliasing mode, uint index, uint2 pixel) {
    return budget.maximum_samples == budget.anti_aliasing_samples
        ? anti_aliasing_offset(index, mode, pixel)
        : stochastic_pixel_offset(index, budget.maximum_samples, pixel);
}

public float power_heuristic(float a, float b) {
    float a2 = a * a;
    return a2 / max(a2 + b * b, 0.0000001);
}

public bool adaptive_converged(float4 mean, float4 squared_error, uint sample_count, float relative_error) {
    if (sample_count < MINIMUM_VARIANCE_SAMPLES)
        return false;
    float4 variance = squared_error / float(sample_count - 1u);
    float color_se = sqrt(max(max(variance.r, max(variance.g, variance.b)), 0.0) / float(sample_count));
    float alpha_se = sqrt(max(variance.a, 0.0) / float(sample_count));
    float color_scale = max(max(abs(mean.r), max(abs(mean.g), abs(mean.b))), MINIMUM_ADAPTIVE_MEAN);
    return color_se <= relative_error * color_scale && alpha_se <= relative_error;
}

public bool accumulate_sample(inout SampleMoments state, SamplingBudget budget, float4 color, float4 background) {
    state.count += 1u;
    float4 delta = color - state.color;
    state.color += delta / float(state.count);
    state.background += (background - state.background) / float(state.count);
    state.squared_error += delta * (color - state.color);
    return state.count >= budget.maximum_samples || (budget.adaptive != 0u
        && state.count >= budget.minimum_samples
        && adaptive_converged(state.color, state.squared_error, state.count, budget.relative_error));
}

public CameraRay camera_ray(SCENE_UNIFORMS scene, float2 sample_position, uint2 dimensions, bool depth_of_field, uint seed) {
    CameraRay result;
    result.valid = false;
    float2 uv = sample_position / float2(dimensions);
    float2 ndc = float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    float3 pinhole_direction;
    CameraProjection projection = CameraProjection(uint(scene.camera_lens.w));
    if (projection == CameraProjection::Equirectangular
        || projection == CameraProjection::Cylindrical
        || projection == CameraProjection::Fisheye) {
        float3 camera_direction;
        if (projection == CameraProjection::Equirectangular) {
            float lon = ndc.x * PI, lat = ndc.y * PI * 0.5, r = cos(lat);
            camera_direction = float3(sin(lon) * r, sin(lat), -cos(lon) * r);
        } else if (projection == CameraProjection::Cylindrical) {
            float lon = ndc.x * PI;
            camera_direction = normalize(float3(sin(lon), ndc.y * scene.camera_lens.z, -cos(lon)));
        } else {
            float2 lens_pos = ndc * float2(dimensions) / float(min(dimensions.x, dimensions.y));
            float lens_r = length(lens_pos);
            if (lens_r > 1.0)
                return result;
            float angle = lens_r * scene.camera_lens.z;
            float2 lens_dir = lens_r > RAY_MINIMUM ? lens_pos / lens_r : float2(0.0);
            camera_direction = float3(lens_dir * sin(angle), -cos(angle));
        }
        result.world_origin = scene.camera_position.xyz;
        result.world_direction = camera_axis(scene.camera_world, camera_direction);
        pinhole_direction = result.world_direction;
    } else {
        float4 near_point = mul(scene.inverse_view_projection, float4(ndc, 0.0, 1.0));
        float4 far_point = mul(scene.inverse_view_projection, float4(ndc, 1.0, 1.0));
        result.world_origin = near_point.xyz / near_point.w;
        float3 far_position = far_point.xyz / far_point.w;
        result.world_direction = normalize(far_position - result.world_origin);
        pinhole_direction = normalize(far_position - scene.camera_position.xyz);
    }

    float3 forward = camera_forward(scene);
    float plane_t = dot(result.world_origin - scene.camera_position.xyz, forward)
        / max(dot(result.world_direction, forward), RAY_MINIMUM);
    result.ground_origin = result.world_origin - result.world_direction * plane_t;
    if (depth_of_field && scene.camera_lens.y > 0.0) {
        float3 pinhole_origin = scene.camera_position.xyz;
        float focus_t = scene.camera_lens.x / max(dot(pinhole_direction, forward), RAY_MINIMUM);
        float3 focus_position = pinhole_origin + pinhole_direction * focus_t;
        float3 lens_tangent, lens_bitangent;
        tangent_frame(forward, lens_tangent, lens_bitangent);
        float2 lens_sample = random_disk(seed) * scene.camera_lens.y;
        result.world_origin = pinhole_origin + lens_tangent * lens_sample.x + lens_bitangent * lens_sample.y;
        result.ground_origin = result.world_origin;
        result.world_direction = normalize(focus_position - result.world_origin);
    }
    result.object_ray = make_object_ray(scene, result.world_origin, result.world_direction);
    result.valid = true;
    return result;
}
