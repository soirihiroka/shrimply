import material_support;
import material_noise;
#include "geometry.slang"
#include "surface_parameters.slang"

float eggshell_aggregate(float2 local, float pixel_size, float spacing, uint seed) {
    let pixel = pixel_size / spacing;
    let detail = 1.0 - smoothstep(0.47, 0.78, pixel);
    if (detail <= 0.0) {
        return 0.0;
    }

    let point = local / spacing;
    let first = int2(floor(point - 0.5));
    let footprint = max(0.42 * pixel, 1e-4);
    float grain = 0.0;
    for (int y = 0; y < 2; y += 1) {
        for (int x = 0; x < 2; x += 1) {
            let cell = first + int2(x, y);
            let hash = ika_noise_hash(cell, seed);
            let center = float2(cell) + 0.5 + 0.54 * (float2(hash, frac(hash * 251.0)) - 0.5);
            let offset = point - center;
            let radius = 0.14 + 0.18 * frac(hash * 43.0);
            let facet = offset + float2(offset.y, -offset.x) * (frac(hash * 127.0) - 0.5);
            let edge = 0.8 * max(abs(facet.x), abs(facet.y)) + 0.23 * (abs(facet.x) + abs(facet.y));
            let coverage = 1.0 - smoothstep(radius - footprint, radius + footprint, edge);
            let light = clamp(dot(offset, float2(-0.6, -0.8)) / radius, -1.0, 1.0);
            let tone = frac(hash * 67.0) - 0.54;
            grain += coverage * (0.46 * light + 0.57 * tone);
        }
    }
    return grain * detail;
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
    let stones = eggshell_aggregate(local, pixel_size, 2.55, 19u);
    let rotated = mul(local, float2x2(0.8, 0.6, -0.6, 0.8));
    let grit = eggshell_aggregate(rotated + float2(0.37, 0.59), pixel_size, 1.46, 41u);

    // Low-frequency tones describe the finish beneath the individual grains.
    let broad = ika_filtered_gradient_noise(local / 42.0 + float2(3.8, 5.2), pixel_size / 42.0, 79u);
    let mottling = ika_filtered_gradient_noise(rotated / 14.0 + float2(2.7, 6.1), pixel_size / 14.0, 101u);
    let tone = 0.50 * broad + 0.17 * mottling + 0.61 * stones + 0.31 * grit;
    return ika_shade_surface(color, grain * tone);
}

#include "surface_entry.slang"
