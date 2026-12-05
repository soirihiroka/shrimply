import material_support;
import material_noise;
#include "geometry.slang"
#include "surface_parameters.slang"

struct HatchPattern {
    float2 normal;
    float2x2 footprint;
    float periods;
    float duty;
    float roughness;
    bool cross;
};

float hatch_bundle(int2 cell, float2 point, float2 offset, HatchPattern pattern) {
    let turn = pattern.cross && (cell.x & 1) != (cell.y & 1);
    let base = choose(pattern.normal, float2(-pattern.normal.y, pattern.normal.x), turn);
    let bend = (2.0 * ika_noise_hash(cell, 37u) - 1.0) * 1.45 * pattern.roughness;
    let normal = normalize(base + bend * float2(-base.y, base.x));
    let shift = ika_noise_hash(cell, 71u);

    // The envelope reaches zero before a corner leaves the neighborhood.
    // Warping this envelope separately keeps the ink strokes straight.
    let taper = 1.0 - smoothstep(0.18, 1.0, dot(offset, offset));
    let weight = taper * lerp(1.0, 0.75 + 0.25 * shift, pattern.roughness);
    let phase = dot(point, normal) * pattern.periods + shift * pattern.roughness;
    let footprint = max(length(mul(normal, pattern.footprint)), 1e-4);
    let resolved = ika_periodic_coverage(phase, pattern.duty, footprint);
    // Fade unresolved lines to their mean coverage to avoid moiré.
    return weight * lerp(resolved, pattern.duty, smoothstep(0.46, 0.90, footprint));
}

float4 material(SurfaceInput input) {
    let color = param(0u);
    let settings = param(1u);
    let shape = param(2u);
    let span = clamp(shape.x, 1.0, 1000.0);
    let roughness = clamp(shape.y, 0.0, 1.0);
    let rate = clamp(settings.x, 0.01, 1000.0) * 0.01;
    let periods = rate * span;
    let axes = float2x2(0.8, 0.6, -0.6, 0.8);
    let point = mul(input.local - input.bounds.xy, axes) / span;
    let noise_point = 0.81 * point + float2(7.4, 13.1);
    let drift = float2(
        ika_gradient_noise(noise_point, 11u, true),
        ika_gradient_noise(noise_point, 29u, true));
    let lattice = point + (0.32 + 0.76 * roughness) * drift + float2(0.37, 0.61);
    let corner = floor(lattice);
    HatchPattern pattern = {
        mul(float2(-settings.y, shape.z), axes),
        transpose(float2x2(ddx(point) * periods, ddy(point) * periods)),
        periods,
        clamp(settings.z * rate, 0.0, 1.0),
        roughness,
        settings.w > 0.5};
    float uncovered = 1.0;
    for (int y = 0; y <= 1; y++) {
        for (int x = 0; x <= 1; x++) {
            let cell = corner + float2(float(x), float(y));
            uncovered *= 1.0 - hatch_bundle(int2(cell), point, lattice - cell, pattern);
        }
    }
    return float4(color.rgb, color.a * (1.0 - uncovered));
}

#include "surface_entry.slang"
