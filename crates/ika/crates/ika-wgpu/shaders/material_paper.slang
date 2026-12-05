import material_support;
import material_noise;
#include "geometry.slang"
#include "surface_parameters.slang"

float paper_strands(float2 local, float pixel_size, float spacing, uint seed) {
    let pixel = pixel_size / spacing;
    let detail = 1.0 - smoothstep(0.39, 0.58, pixel);
    if (detail <= 0.0) {
        return 0.0;
    }

    let position = local / spacing;
    let first = int2(floor(position - 0.5));
    let footprint = max(pixel * 0.5, 0.0001);
    float fibers = 0.0;
    for (int y = 0; y < 2; y += 1) {
        for (int x = 0; x < 2; x += 1) {
            let cell = first + int2(x, y);
            let hash = ika_noise_hash(cell, seed);
            // An excluded center is at least one cell away. Even at the
            // largest filter radius, jitter, length, and width stay inside that limit.
            let jitter = float2(hash, frac(hash * 251.0)) - 0.5;
            let delta = position - (float2(cell) + 0.5 + 0.40 * jitter);
            let angle = frac(hash * 139.0) * 6.2831853;
            let axis = float2(cos(angle), sin(angle));
            let across = float2(-axis.y, axis.x);
            let t = dot(delta, axis);
            let half_length = 0.12 + 0.25 * frac(hash * 47.0);
            let radius = 0.017 + 0.027 * frac(hash * 73.0);
            let taper = 1.0 - 0.75 * smoothstep(0.45 * half_length, half_length, abs(t));
            let centerline = min(abs(t), half_length);
            let bend = (frac(hash * 103.0) - 0.5) * centerline * centerline;
            let cross_distance = abs(dot(delta, across) - bend);
            let half_width = radius * taper;
            let crossed = min(2.0 * half_width, footprint + half_width - cross_distance);
            let across_coverage = clamp(crossed / (2.0 * footprint), 0.0, 1.0);
            let end_coverage = clamp(0.5 + (half_length - abs(t)) / (2.0 * footprint), 0.0, 1.0);
            let shade = 0.28 - 0.85 * frac(hash * 199.0);
            fibers += shade * across_coverage * end_coverage;
        }
    }
    return fibers * detail;
}

float paper_texture(float2 local, float pixel_size, uint seed) {
    let salt = seed * 0x9e3779b9u;
    let long = paper_strands(local, pixel_size, 2.7, salt ^ 17u);
    let fine = paper_strands(local, pixel_size, 1.3, salt ^ 43u);
    let cell_size = 1.35;
    let grain = ika_filtered_gradient_noise(
        local / cell_size + float2(0.29, 0.37), pixel_size / cell_size, salt ^ 83u);
    return 0.33 * long + 0.20 * fine + 0.045 * grain;
}

float4 material(SurfaceInput input) {
    let color = param(0u);
    let settings = param(1u);
    let grain = clamp(settings.x, 0.0, 1.0);
    if (grain == 0.0) {
        return color;
    }
    let local = (input.local - input.bounds.xy) / clamp(settings.y, 0.01, 100.0);
    let pixel_size = max(length(ddx(local)), length(ddy(local)));
    let seed = clamp(settings.z, 0.0, 16777215.0);
    let key = uint(seed);
    let blend = frac(seed);
    float pattern = paper_texture(local, pixel_size, key);
    if (blend > 0.0) {
        pattern = lerp(pattern, paper_texture(local, pixel_size, key + 1u), smoothstep(0.0, 1.0, blend));
    }
    return ika_shade_surface(color, grain * pattern);
}

#include "surface_entry.slang"
