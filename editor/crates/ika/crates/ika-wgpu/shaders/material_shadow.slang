#define IKA_SHADOW 1
import scene_geometry;
#include "surface_parameters.slang"

// Integrated Gaussian across the rounded contour. No offscreen surface or
// framebuffer sample, and no shadow under translucent client content.
float shadow_edge(float2 p) {
    let shape = param(1u);
    if (shape.w == 2.0) {
        let bounds = param(2u);
        let extent = (bounds.zw - bounds.xy) * 0.5;
        return capsule_edge(p - bounds.xy - extent, extent);
    }
    let pointer = param(3u).zw;
    return shape.w < 0.0 ? popover_edge(p, param(2u), shape.x, pointer).z
                            : box_edge(p, param(2u), shape.x, shape.w == 1.0);
}

// Integrate vertical strips analytically, then sample the long
// axis of the capsule within the Gaussian's support.
float capsule_shadow(float2 local, float sigma) {
    let bounds = param(2u);
    float2 half_size = (bounds.zw - bounds.xy) * 0.5;
    float2 p = local - (bounds.xy + half_size);
    if (half_size.y > half_size.x) {
        half_size = half_size.yx;
        p = p.yx;
    }
    let r = half_size.y;
    let lo = max(-half_size.x, p.x - 3.5 * sigma);
    let hi = min( half_size.x, p.x + 3.5 * sigma);
    if (lo >= hi || abs(p.y) >= r + 3.5 * sigma) return 0.0;
    let step_x = (hi - lo) / 8.0;
    let shoulder = (CORNER_SPAN - 1.0) * r;
    let blend = saturate((half_size.x - r) / shoulder);
    float mass = 0.0;
    [unroll] for (int i = 0; i < 8; ++i) {
        let x = lo + (float(i) + 0.5) * step_x;
        let dx = abs(x) - half_size.x + r;
        let arc = max(0.0, dx);
        let h = sqrt(max(0.0, r * r - arc * arc));
        // Evaluate the continuous part of the capsule at the circular boundary.
        let uv = float2(max(0.0, dx + shoulder), h + shoulder);
        let t = min(1.0, uv.x / uv.y);
        let distance = length(uv) - CORNER_SPAN * r * capsule_radius(t);
        let height = dx < h ? h - blend * distance : h;
        let z = (p.x - x) / sigma;
        let span = shadow_coverage((p.y - height) / sigma) - shadow_coverage((p.y + height) / sigma);
        mass += span * exp(-0.5 * z * z);
    }
    return mass * step_x * 0.39894228 / sigma;
}

// Only filled capsules use the backdrop pipeline. Core Animation rounds
// premultiplied color, coverage and the source-over result to half precision.
// The render target blends alpha separately.
float4 capsule_color(Vertex input, float opacity) {
    let ink = param(0u);
    let coverage = capsule_coverage(input.uv, param(1u).xy);
    let original = image.Load(int3(int2(input.position.xy), 0)).rgb;
    let tint = half_rgba(float4(ink.rgb * ink.a, ink.a));
    let src = half_rgba(tint * coverage);
    if (src.a * opacity <= 0.0) discard;
    let result = half_channels(src.rgb + half_channels(original) * half_value(1.0 - src.a));
    return float4(lerp(original, result, opacity), src.a * opacity);
}

float4 material(SurfaceInput input) {
    let ink = param(0u);
    let shape = param(1u);
    if (shape.w == 3.0) {
        let bounds = param(2u);
        let extent = (bounds.zw - bounds.xy) * 0.5;
        let p = input.local - bounds.xy - extent;
        let outer = glass_profile(p, extent, shape.x, false).z;
        let inner = glass_profile(p, extent - shape.y, shape.z, false).z;
        let pixel = max(length(ddx(p)), 1e-5);
        let coverage = saturate(0.5 - outer / pixel) - saturate(0.5 - inner / pixel);
        return float4(ink.rgb, ink.a * coverage);
    }
    if (shape.w == 4.0) {
        let coverage = capsule_shadow(input.local - param(3u).xy, max(shape.z, 1e-5));
        return float4(ink.rgb, ink.a * coverage);
    }
    let edge = shadow_edge(input.local);
    let aa = max(fwidth(edge), 0.0001);
    // A negative sigma draws an inset stroke or an expanded mask.
    if (shape.z < 0.0) {
        let outer = saturate(0.5 - (edge - max(-shape.y, 0.0)) / aa);
        let inner = shape.y > 0.0 ? saturate(0.5 - (edge + shape.y) / aa) : 0.0;
        return float4(ink.rgb, ink.a * (outer - inner));
    }
    let offset = param(3u).xy;
    if (shape.w == 2.0 && shape.z > 0.0) {
        let coverage = shape.y > 0.0
            ? ring_coverage(shadow_edge(input.local - offset) + shape.y, (4.0 / 3.0) * shape.z, shape.z)
            : capsule_shadow(input.local - offset, shape.z);
        return float4(ink.rgb, ink.a * coverage * saturate(0.5 + edge / aa));
    }
    let d = any(offset != float2(0.0)) ? shadow_edge(input.local - offset) : edge;
    let pixel = max(fwidth(d), 0.0001);
    let z = (d - shape.y) / max(shape.z, 0.001);
    let coverage = shape.z > 0.0
        ? shadow_coverage(z)
        : saturate(0.5 + (shape.y - d) / pixel);
    return float4(ink.rgb, ink.a * coverage * saturate(0.5 + edge / aa));
}

#include "surface_entry.slang"
