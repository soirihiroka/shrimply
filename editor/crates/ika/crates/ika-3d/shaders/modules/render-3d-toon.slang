#include "scene-parameter.slang"

module render_3d_toon;

import render_3d_abi;
import render_3d_sampling;

static const uint TOON_SHADOW_HASH_MULTIPLIER = 0x9e3779b9u;
static const uint TOON_SHADOW_HASH_CHANNEL = 0x85ebca6bu;
static const uint TOON_SHADOW_HASH_MIX = 0x7feb352du;
static const float TOON_SHADOW_HASH_SCALE = 1.0 / 16777216.0;
static const float TOON_GOLDEN_ANGLE = 2.39996322972865332;
static const float TOON_EPSILON = 0.00001;
static const int TOON_MAX_HATCH_DIRECTIONS = 6;
static const float KUWAHARA_DEPTH_REJECTION = 0.1;
static const float KUWAHARA_NORMAL_REJECTION_COSINE = 0.5;

public struct ToonTextureSample {
    public bool hit;
    public float3 color;
    public float3 normal;
    public float depth;
};

public interface IToonTextureTracer {
    ToonTextureSample sample(float2 position, uint2 dimensions);
}

public float3 toon_screen_space_kuwahara<T : IToonTextureTracer>(
    float3 center_color, float3 center_normal, float center_depth,
    float2 center_position, uint2 dimensions, ToonSettings settings, T tracer) {
    int radius = int(settings.kuwahara_radius);
    if (radius == 0 || settings.kuwahara_strength == 0.0)
        return center_color;

    float3 best_mean = center_color;
    float best_variance = RAY_MAXIMUM;
    for (int quadrant = 0; quadrant < 4; ++quadrant) {
        int2 dir = int2((quadrant & 1) == 0 ? -1 : 1, (quadrant & 2) == 0 ? -1 : 1);
        float3 sum = center_color;
        float3 sq_sum = center_color * center_color;
        float count = 1.0;
        for (int y = 0; y <= radius; ++y) {
            for (int x = 0; x <= radius; ++x) {
                if (x == 0 && y == 0)
                    continue;
                float2 pos = center_position + float2(dir * int2(x, y));
                if (!in_bounds(pos, dimensions))
                    continue;
                ToonTextureSample s = tracer.sample(pos, dimensions);
                if (!s.hit)
                    continue;
                float rel_depth = abs(center_depth - s.depth) / max(min(center_depth, s.depth), RAY_MINIMUM);
                if (rel_depth > KUWAHARA_DEPTH_REJECTION || dot(center_normal, s.normal) < KUWAHARA_NORMAL_REJECTION_COSINE)
                    continue;
                sum += s.color;
                sq_sum += s.color * s.color;
                count += 1.0;
            }
        }
        float3 mean = sum / count;
        float score = luminance(max(sq_sum / count - mean * mean, 0.0));
        if (score < best_variance) {
            best_variance = score;
            best_mean = mean;
        }
    }
    return lerp(center_color, best_mean, settings.kuwahara_strength);
}

float toon_hash_finish(uint state) {
    state ^= state >> 16;
    state *= TOON_SHADOW_HASH_MIX;
    state ^= state >> 15;
    return float(state & 0x00ffffffu) * TOON_SHADOW_HASH_SCALE;
}

float toon_shadow_hash(int index, uint channel) {
    return toon_hash_finish(asuint(index) * TOON_SHADOW_HASH_MULTIPLIER ^ channel);
}

float toon_shadow_hash(int2 index, uint channel) {
    return toon_hash_finish(asuint(index.x) * TOON_SHADOW_HASH_MULTIPLIER ^ asuint(index.y) * TOON_SHADOW_HASH_CHANNEL ^ channel);
}

float toon_jittered_size(float base_size, float randomness, float hash) {
    return max(base_size * lerp(1.0 - randomness, 1.0 + randomness, hash), 0.25);
}

float toon_soft_coverage(float half_size, float softness, float dist) {
    return 1.0 - smoothstep(max(half_size - softness, 0.0), half_size + softness, dist);
}

float toon_shadow_dots(float2 position, ToonSettings settings) {
    float period = max(1.0 / settings.shadow_dot_density, settings.shadow_dot_size + 1.0);
    float softness = max(settings.shadow_pattern_softness, 0.001);
    int2 base_cell = int2(floor(position / period));
    float coverage = 0.0;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            int2 cell = base_cell + int2(x, y);
            float diameter = toon_jittered_size(
                settings.shadow_dot_size, settings.shadow_dot_size_randomness,
                toon_shadow_hash(cell, TOON_SHADOW_HASH_CHANNEL));
            float2 jitter = float2(
                toon_shadow_hash(cell, 0u),
                toon_shadow_hash(cell, TOON_SHADOW_HASH_MULTIPLIER)) - 0.5;
            float2 center = (float2(cell) + 0.5) * period
                + jitter * max(period - diameter, 0.0) * settings.shadow_dot_distribution_randomness;
            coverage = max(coverage, toon_soft_coverage(diameter * 0.5, softness, length(position - center)));
        }
    }
    return coverage;
}

float toon_shadow_lines(float2 position, ToonSettings settings, float direction, uint family) {
    float sine, cosine;
    sincos(direction, sine, cosine);
    float coordinate = dot(position, float2(-sine, cosine));
    float period = max(1.0 / settings.shadow_line_density, settings.shadow_line_width + 1.0);
    float softness = max(settings.shadow_pattern_softness, 0.001);
    int base_line = int(floor(coordinate / period));
    float coverage = 0.0;
    for (int offset = -1; offset <= 1; ++offset) {
        int line = base_line + offset;
        float line_width = toon_jittered_size(
            settings.shadow_line_width, settings.shadow_line_width_randomness,
            toon_shadow_hash(line, TOON_SHADOW_HASH_CHANNEL ^ family * TOON_SHADOW_HASH_MULTIPLIER));
        float jitter = (toon_shadow_hash(line, family * TOON_SHADOW_HASH_CHANNEL) - 0.5)
            * max(period - line_width, 0.0) * settings.shadow_line_distribution_randomness;
        float center = (float(line) + 0.5) * period + jitter;
        coverage = max(coverage, toon_soft_coverage(line_width * 0.5, softness, abs(coordinate - center)));
    }
    return coverage;
}

public float toon_tone_index(float illumination, ToonSettings s) { return round(saturate(illumination) * (s.bands - 1.0)); }
public float toon_tone_value(float tone_index, ToonSettings s) { return tone_index / (s.bands - 1.0); }
public float toon_quantized_intensity(float v, ToonSettings s) { return toon_tone_value(toon_tone_index(v, s), s); }
public float3 toon_palette_quantize(float3 c, float levels) { return round(saturate(c) * (levels - 1.0)) / (levels - 1.0); }
public float toon_outline_fresnel(float facing, float width) { return smoothstep(saturate(1.0 - width * 0.08), 1.0, facing); }

public float toon_shadow_pattern(float2 position, float tone_index, ToonSettings settings) {
    float darkness = 1.0 - toon_tone_value(tone_index, settings);
    if (darkness <= 0.0)
        return 0.0;
    switch (settings.shadow_kind) {
    case ToonShadowKind::Dots:
        return toon_shadow_dots(position, settings);
    case ToonShadowKind::Lines:
        return toon_shadow_lines(position, settings, settings.shadow_line_direction, 0u);
    case ToonShadowKind::Crosshatch: {
        int count = int(ceil(darkness * settings.shadow_crosshatch_max_directions));
        float coverage = 0.0;
        for (int f = 0; f < TOON_MAX_HATCH_DIRECTIONS; ++f) {
            if (f >= count)
                break;
            coverage = max(coverage, toon_shadow_lines(
                position, settings, settings.shadow_line_direction + float(f) * TOON_GOLDEN_ANGLE, uint(f)));
        }
        return coverage;
    }
    default:
        return darkness;
    }
}

public float3 toon_tone_fill(float3 base_color, float3 light_color, float tone, ToonSettings settings) {
    float base_lum = luminance(base_color);
    float light_lum = luminance(light_color);
    float3 tinted = base_color * (light_lum > TOON_EPSILON ? light_color / light_lum : float3(1.0));
    float tinted_lum = luminance(tinted);
    float factor = lerp(settings.shadow_darkest_tone, 1.0, tone);
    return tinted_lum > TOON_EPSILON ? saturate(tinted * (base_lum * factor) / tinted_lum) : base_color * factor;
}

public struct ToonDirectLighting {
    public float illumination;
    public float shadow_illuminance;
    public float blocked_illuminance;
    public float3 light_color;
    public float3 specular_color;
};

void accumulate_toon_light(
    inout ToonDirectLighting result, float3 normal, float3 view,
    float3 light, float3 radiance, float visibility, ToonSettings settings) {
    float amount = saturate(dot(normal, light));
    float incident = luminance(radiance);
    float light_illum = incident * amount;
    result.illumination += light_illum;
    result.shadow_illuminance += incident;
    result.blocked_illuminance += max(incident - light_illum * visibility, 0.0);
    result.light_color += radiance * amount;
    float highlight = saturate(dot(normal, normalize(view + light)));
    result.specular_color += radiance * (step(1.0 - settings.specular_size, highlight) * settings.specular_strength);
}

public ToonDirectLighting integrate_toon_direct_lights<T : IShadowTracer>(
    SCENE_UNIFORMS scene, float3 world_position, float3 normal, float3 view, ToonSettings settings, T tracer) {
    SCENE_ARRAY_VIEW(SunLight, scene, sun_lights);
    SCENE_ARRAY_VIEW(PointLight, scene, point_lights);

    ToonDirectLighting result = { 0.0, 0.0, 0.0, float3(0.0), float3(0.0) };
    for (uint i = 0; i < scene.sun_light_count; ++i) {
        SunLight source = SCENE_ARRAY_AT(scene, sun_lights, i);
        float3 light = normalize(-source.direction_angular_radius.xyz);
        float vis = saturate(luminance(tracer.shadow(world_position, normal, light, RAY_MAXIMUM)));
        accumulate_toon_light(result, normal, view, light, source.color_intensity.rgb * source.color_intensity.w, vis, settings);
    }
    for (uint i = 0; i < scene.point_light_count; ++i) {
        PointLight source = SCENE_ARRAY_AT(scene, point_lights, i);
        float3 light, radiance;
        float distance;
        if (!point_light_sample(source, source.position_radius.xyz, world_position, light, distance, radiance))
            continue;
        float vis = saturate(luminance(tracer.shadow(world_position, normal, light, distance)));
        accumulate_toon_light(result, normal, view, light, radiance, vis, settings);
    }
    return result;
}

public float3 toon_surface_color(
    float3 base_color, float3 normal, float3 view, float2 pixel_position,
    float3 env_light, float3 env_reflection, ToonSettings settings, ToonDirectLighting lighting) {
    lighting.illumination += luminance(env_light);
    lighting.light_color += env_light;
    float tone_index = toon_tone_index(lighting.illumination, settings);
    float3 color = toon_tone_fill(base_color, lighting.light_color, toon_tone_value(tone_index, settings), settings)
        + env_reflection + lighting.specular_color;
    float rim = pow(1.0 - saturate(dot(normal, view)), settings.rim_power) * settings.rim.w;
    color += settings.rim.rgb * toon_quantized_intensity(rim, settings);
    float shadow_occlusion = lighting.shadow_illuminance > RAY_MINIMUM
        ? saturate(lighting.blocked_illuminance / lighting.shadow_illuminance) : 0.0;
    float pattern = toon_shadow_pattern(pixel_position, toon_tone_index(1.0 - shadow_occlusion, settings), settings);
    return lerp(color, settings.shadow.rgb, settings.shadow.w * pattern);
}
