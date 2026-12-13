#include "scene-parameter.slang"

module render_3d_pbr;

import render_3d_abi;
import render_3d_sampling;

static const float MINIMUM_PDF = 0.00001;
public static const float SHARED_UNIFORM_ENVIRONMENT_PDF = 1.0 / (4.0 * PI);

public float aces_tone_map(float v) {
    return saturate((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14));
}

public float linear_to_srgb(float v) {
    return v <= 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

public float srgb_to_linear(float v) {
    return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4);
}

public float3 aces_tone_map_rgb(float3 c) { return float3(aces_tone_map(c.r), aces_tone_map(c.g), aces_tone_map(c.b)); }
public float3 linear_to_srgb_rgb(float3 c) { return float3(linear_to_srgb(c.r), linear_to_srgb(c.g), linear_to_srgb(c.b)); }
public float3 srgb_to_linear_rgb(float3 c) { return float3(srgb_to_linear(c.r), srgb_to_linear(c.g), srgb_to_linear(c.b)); }
public float3 tone_map_srgb(float3 c) { return linear_to_srgb_rgb(aces_tone_map_rgb(c)); }
public float3 display_radiance(float3 radiance, float3 bg) { return linear_to_srgb_rgb(saturate(aces_tone_map_rgb(radiance) + bg)); }

public struct PbrSurface {
    public float3 position;
    public float3 normal;
    public float3 view;
    public float3 base_color;
    public float metallic;
    public float roughness;
    public PbrSettings settings;
};

public struct PbrSample {
    public float3 direction;
    public float3 weight;
    public float pdf;
    public bool valid;
    public bool delta;
    public bool refracted;
};

float dielectric_f0(float ior) {
    float ratio = (ior - 1.0) / (ior + 1.0);
    return ratio * ratio;
}

float pow5(float x) {
    float x2 = x * x;
    return x2 * x2 * x;
}

public float3 pbr_fresnel(float3 base_color, float metallic, float cosine, float ior) {
    float3 f0 = lerp(float3(dielectric_f0(ior)), base_color, metallic);
    return f0 + (1.0 - f0) * pow5(1.0 - saturate(cosine));
}

float pbr_distribution_ggx(float n_dot_h, float roughness) {
    float a = roughness * roughness;
    float a2 = a * a;
    float d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, MINIMUM_PDF);
}

float pbr_geometry_schlick(float n_dot_d, float roughness) {
    float k = (roughness + 1.0) * (roughness + 1.0) * 0.125;
    return n_dot_d / max(n_dot_d * (1.0 - k) + k, MINIMUM_PDF);
}

float pbr_geometry(float n_dot_v, float n_dot_l, float roughness) {
    return pbr_geometry_schlick(n_dot_v, roughness) * pbr_geometry_schlick(n_dot_l, roughness);
}

public float3 pbr_light(PbrSurface s, float3 light, float3 radiance, float3 visibility) {
    float raw_n_dot_l = dot(s.normal, light);
    float n_dot_l = saturate(raw_n_dot_l);
    float wrapped = saturate((raw_n_dot_l + s.settings.subsurface) / (1.0 + s.settings.subsurface));
    if (max(n_dot_l, wrapped) <= 0.0 || max(visibility.r, max(visibility.g, visibility.b)) <= 0.0)
        return float3(0.0);

    float3 h = normalize(s.view + light);
    float n_dot_v = max(dot(s.normal, s.view), MINIMUM_PDF);
    float n_dot_h = saturate(dot(s.normal, h));
    float3 fresnel = pbr_fresnel(s.base_color, s.metallic, dot(h, s.view), s.settings.ior);
    float spec = pbr_distribution_ggx(n_dot_h, s.roughness) * pbr_geometry(n_dot_v, n_dot_l, s.roughness)
        / max(4.0 * n_dot_v * n_dot_l, MINIMUM_PDF);
    float3 diffuse = s.base_color * (1.0 - s.metallic) * (1.0 - s.settings.transmission)
        * (1.0 - fresnel) * lerp(n_dot_l, wrapped, s.settings.subsurface) / PI;
    float cc_r = lerp(0.04, s.roughness, 0.25);
    float clearcoat = s.settings.clearcoat * pbr_distribution_ggx(n_dot_h, cc_r)
        * pbr_geometry(n_dot_v, n_dot_l, cc_r) * 0.25;
    float3 sheen = s.base_color * s.settings.sheen * pow5(1.0 - n_dot_h);
    return (diffuse + (fresnel * spec + clearcoat + sheen) * n_dot_l) * radiance * visibility;
}

public float3 sample_ggx_half_vector(float3 normal, float roughness, inout uint state) {
    float a = roughness * roughness;
    float azimuth = 2.0 * PI * random_float(state);
    float u = random_float(state);
    float cosine = sqrt((1.0 - u) / (1.0 + (a * a - 1.0) * u));
    float sine = sqrt(max(0.0, 1.0 - cosine * cosine));
    return local_to_world(float3(sine * cos(azimuth), sine * sin(azimuth), cosine), normal);
}

void pbr_lobe_probabilities(float metallic, PbrSettings settings, out float p_diff, out float p_spec, out float p_glass) {
    p_glass = settings.transmission * (1.0 - metallic);
    p_spec = lerp(max(dielectric_f0(settings.ior), 0.08), 0.9, metallic) * (1.0 - p_glass);
    p_diff = (1.0 - metallic) * (1.0 - settings.transmission);
    float sum = p_diff + p_spec + p_glass;
    p_diff /= sum;
    p_spec /= sum;
    p_glass /= sum;
}

public float pbr_reflection_pdf(PbrSurface s, float3 light) {
    float n_dot_l = saturate(dot(s.normal, light));
    if (n_dot_l <= 0.0)
        return 0.0;
    float3 h = normalize(s.view + light);
    float n_dot_h = saturate(dot(s.normal, h));
    float v_dot_h = saturate(dot(s.view, h));
    float p_diff, p_spec, p_glass;
    pbr_lobe_probabilities(s.metallic, s.settings, p_diff, p_spec, p_glass);
    float spec_pdf = pbr_distribution_ggx(n_dot_h, s.roughness) * n_dot_h / max(4.0 * v_dot_h, MINIMUM_PDF);
    return p_diff * (n_dot_l / PI) + p_spec * spec_pdf;
}

public PbrSample pbr_sample(PbrSurface s, bool front_face, inout uint state) {
    float p_diff, p_spec, p_glass;
    pbr_lobe_probabilities(s.metallic, s.settings, p_diff, p_spec, p_glass);

    float choice = random_float(state);
    PbrSample result;
    result.valid = true;
    result.delta = false;
    result.refracted = false;
    if (choice < p_diff)
        result.direction = sample_cosine_hemisphere(s.normal, state);
    else if (choice < p_diff + p_spec) {
        if (s.roughness <= 0.0) {
            result.direction = reflect(-s.view, s.normal);
            result.valid = dot(s.normal, result.direction) > 0.0;
            result.pdf = 0.0;
            result.delta = true;
            result.weight = pbr_fresnel(s.base_color, s.metallic, dot(s.normal, s.view), s.settings.ior)
                / max(p_spec, MINIMUM_PDF);
            return result;
        }
        result.direction = reflect(-s.view, sample_ggx_half_vector(s.normal, s.roughness, state));
    } else {
        float eta = front_face ? 1.0 / s.settings.ior : s.settings.ior;
        float fresnel = pbr_fresnel(float3(1.0), 0.0, dot(s.normal, s.view), s.settings.ior).r;
        float3 microfacet = s.roughness <= 0.0 ? s.normal : sample_ggx_half_vector(s.normal, s.roughness, state);
        float3 refracted = refract(-s.view, microfacet, eta);
        bool reflect_glass = dot(refracted, refracted) <= MINIMUM_PDF || random_float(state) < fresnel;
        result.direction = reflect_glass ? reflect(-s.view, microfacet) : normalize(refracted);
        result.valid = dot(result.direction, result.direction) > MINIMUM_PDF;
        result.pdf = 0.0;
        result.delta = true;
        result.refracted = !reflect_glass;
        result.weight = (reflect_glass ? float3(1.0) : s.base_color) * s.settings.transmission / max(p_glass, MINIMUM_PDF);
        return result;
    }

    float n_dot_l = saturate(dot(s.normal, result.direction));
    float n_dot_v = saturate(dot(s.normal, s.view));
    float3 h = normalize(s.view + result.direction);
    float n_dot_h = saturate(dot(s.normal, h));
    float v_dot_h = saturate(dot(s.view, h));
    if (n_dot_l <= 0.0 || v_dot_h <= 0.0) {
        result.valid = false;
        result.weight = float3(0.0);
        return result;
    }

    float dist = pbr_distribution_ggx(n_dot_h, s.roughness);
    float3 fresnel = pbr_fresnel(s.base_color, s.metallic, v_dot_h, s.settings.ior);
    float3 diff_brdf = s.base_color * (1.0 - s.metallic) * (1.0 - s.settings.transmission)
        * (1.0 - fresnel) / PI * lerp(1.0, 1.0 + s.settings.subsurface, s.settings.subsurface)
        + s.base_color * s.settings.sheen * pow5(1.0 - n_dot_h);
    float3 spec_brdf = fresnel * dist * pbr_geometry(n_dot_v, n_dot_l, s.roughness)
        / max(4.0 * n_dot_v * n_dot_l, MINIMUM_PDF)
        + s.settings.clearcoat * float3(0.04) * pbr_distribution_ggx(n_dot_h, lerp(0.04, s.roughness, 0.25));

    float mixture_pdf = p_diff * (n_dot_l / PI) + p_spec * dist * n_dot_h / max(4.0 * v_dot_h, MINIMUM_PDF);
    result.pdf = mixture_pdf;
    result.weight = (diff_brdf + spec_brdf) * n_dot_l / max(mixture_pdf, MINIMUM_PDF);
    return result;
}

public bool pbr_bounce_ray(
    PbrSurface s, bool front_face, uint path_bounce, inout uint state,
    out PbrSample sample, out float survival, out float3 origin) {
    sample = pbr_sample(s, front_face, state);
    survival = 1.0;
    origin = float3(0.0);
    if (sample.valid && path_bounce >= 2u) {
        survival = clamp(max(sample.weight.r, max(sample.weight.g, sample.weight.b)), 0.1, 0.95);
        sample.valid = random_float(state) <= survival;
    }
    if (!sample.valid)
        return false;
    float side = dot(sample.direction, s.normal) >= 0.0 ? 1.0 : -1.0;
    origin = s.position + s.normal * (RAY_MINIMUM * side);
    return true;
}

public float3 integrate_pbr_direct_lights<T : IShadowTracer>(
    SCENE_UNIFORMS scene, PbrSurface s, uint light_samples, bool path_tracing, inout uint state, T tracer) {
    SCENE_ARRAY_VIEW(SunLight, scene, sun_lights);
    SCENE_ARRAY_VIEW(PointLight, scene, point_lights);

    float3 shaded = path_tracing ? float3(0.0) : s.base_color * 0.02;
    for (uint i = 0; i < scene.sun_light_count; ++i) {
        SunLight light = SCENE_ARRAY_AT(scene, sun_lights, i);
        float3 center = normalize(-light.direction_angular_radius.xyz);
        float3 radiance = light.color_intensity.rgb * light.color_intensity.w;
        float3 acc = float3(0.0);
        for (uint j = 0; j < light_samples; ++j) {
            float3 dir = sample_cone(center, light.direction_angular_radius.w, state);
            acc += pbr_light(s, dir, radiance, tracer.shadow(s.position, s.normal, dir, RAY_MAXIMUM));
        }
        shaded += acc / float(light_samples);
    }
    for (uint i = 0; i < scene.point_light_count; ++i) {
        PointLight light = SCENE_ARRAY_AT(scene, point_lights, i);
        float3 acc = float3(0.0);
        for (uint j = 0; j < light_samples; ++j) {
            float3 pos = light.position_radius.xyz + sample_unit_sphere(state) * light.position_radius.w;
            float3 dir, radiance;
            float distance;
            if (!point_light_sample(light, pos, s.position, dir, distance, radiance))
                continue;
            acc += pbr_light(s, dir, radiance, tracer.shadow(s.position, s.normal, dir, distance));
        }
        shaded += acc / float(light_samples);
    }
    return shaded;
}

public float2 environment_coordinates(float4x4 inverse_rotation, float3 direction) {
    float3 r = normalize(mul(inverse_rotation, float4(direction, 0.0)).xyz);
    return float2(frac(atan2(r.z, r.x) / (2.0 * PI) + 0.5), acos(clamp(r.y, -1.0, 1.0)) / PI);
}

public interface IPbrEnvironmentTracer {
    float3 radiance(float3 world_origin, float3 direction, out bool composed_hit);
    float3 visibility(float3 world_position, float3 normal, float3 direction);
}

public struct PbrEnvironmentSample {
    public float3 direction;
    public float3 contribution;
    public float weight_sum;
    public float target;
    public uint count;
};

public PbrEnvironmentSample sample_pbr_environment<T : IPbrEnvironmentTracer>(
    SCENE_UNIFORMS scene, PbrSurface s, inout uint state, T tracer) {
    uint candidate_count = scene.pbr.render_quality == RenderQuality::Interactive
        ? MINIMUM_VARIANCE_SAMPLES
        : uint(scene.pbr.light_sampling_quality);

    PbrEnvironmentSample result = { float3(0.0), float3(0.0), 0.0, 0.0, candidate_count };
    for (uint i = 0; i < candidate_count; ++i) {
        float3 light = sample_unit_sphere(state);
        bool composed_hit;
        float3 radiance = tracer.radiance(s.position, light, composed_hit);
        if (!composed_hit)
            radiance *= scene.environment.intensity;
        float mis = power_heuristic(SHARED_UNIFORM_ENVIRONMENT_PDF, pbr_reflection_pdf(s, light));
        float3 contribution = pbr_light(s, light, radiance, float3(1.0)) * mis;
        float target = max(luminance(contribution), 0.0);
        float weight = target / SHARED_UNIFORM_ENVIRONMENT_PDF;
        result.weight_sum += weight;
        if (weight > 0.0 && random_float(state) * result.weight_sum < weight) {
            result.direction = light;
            result.contribution = contribution;
            result.target = target;
        }
    }
    return result;
}

public float3 finish_pbr_environment(PbrEnvironmentSample sample, float3 visibility) {
    if (sample.target <= 0.0)
        return float3(0.0);
    return sample.contribution * visibility * sample.weight_sum / (float(sample.count) * sample.target);
}

public float3 integrate_pbr_environment<T : IPbrEnvironmentTracer>(
    SCENE_UNIFORMS scene, PbrSurface s, inout uint state, T tracer) {
    PbrEnvironmentSample sample = sample_pbr_environment(scene, s, state, tracer);
    if (sample.target <= 0.0)
        return float3(0.0);
    return finish_pbr_environment(sample, tracer.visibility(s.position, s.normal, sample.direction));
}
