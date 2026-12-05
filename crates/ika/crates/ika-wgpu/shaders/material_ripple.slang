import material_support;
import material_noise;
#include "geometry.slang"
#include "surface_parameters.slang"

float4 material(SurfaceInput input) {
    let tint = param(0u);
    let settings = param(1u);
    let origin = clamp(settings.xy, float2(0.0), float2(1.0));
    let progress = clamp(settings.z, 0.0, 1.0);
    let grain = clamp(settings.w, 0.0, 1.0);

    let extent = max(input.bounds.zw - input.bounds.xy, float2(0.0));
    let distance = length((input.uv - origin) * extent);
    let far_corner = max(origin, float2(1.0) - origin) * extent;
    let feather = clamp(min(extent.x, extent.y) * 0.06, 0.5, 6.0);
    let remaining = 1.0 - progress;
    let radius = (length(far_corner) + feather) * (1.0 - remaining * remaining);

    let coverage = 1.0 - smoothstep(radius - feather, radius + feather, distance);
    let crest = 1.0 - smoothstep(0.0, feather * 2.0, abs(distance - radius));
    let fade = smoothstep(0.0, 0.08, progress) * (1.0 - smoothstep(0.4, 1.0, progress));
    let speckle = ika_noise_hash(int2(floor(input.local)), 0u);
    let texture = lerp(1.0, 0.78 + 0.22 * speckle, grain);
    let alpha = tint.a * coverage * lerp(0.66, 1.0, crest) * fade * texture;
    return float4(tint.rgb, alpha);
}

#include "surface_entry.slang"
