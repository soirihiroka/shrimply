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
    let inv_sigma = 1.0 / sigma;
    // Across the straight middle of a capsule, the vertical half-height is
    // identically r, so the separable 2D Gaussian integrates analytically.
    let flat = half_size.x - CORNER_SPAN * r;
    if (flat > 0.0 && lo >= -flat && hi <= flat) {
        let span = shadow_coverage((p.y - r) * inv_sigma) - shadow_coverage((p.y + r) * inv_sigma);
        return span * (shadow_coverage((p.x - hi) * inv_sigma) - shadow_coverage((p.x - lo) * inv_sigma));
    }
    static const float GL5_U[5] = {
        0.046910077, 0.230765345, 0.5, 0.769234655, 0.953089923
    };
    static const float GL5_W[5] = {
        0.1184634425, 0.2393143352, 0.2844444444, 0.2393143352, 0.1184634425
    };
    let span_x = hi - lo;
    let shoulder = (CORNER_SPAN - 1.0) * r;
    let blend = saturate((half_size.x - r) / shoulder);
    float mass = 0.0;
    [unroll] for (int i = 0; i < 5; ++i) {
        let x = lo + GL5_U[i] * span_x;
        let dx = abs(x) - half_size.x + r;
        let arc = max(0.0, dx);
        let h = sqrt(max(0.0, r * r - arc * arc));
        // Evaluate the continuous part of the capsule at the circular boundary.
        let uv = float2(max(0.0, dx + shoulder), h + shoulder);
        let t = min(1.0, uv.x / uv.y);
        let distance = length(uv) - CORNER_SPAN * r * capsule_radius(t);
        let height = dx < h ? h - blend * distance : h;
        let z = (p.x - x) * inv_sigma;
        let span = shadow_coverage((p.y - height) * inv_sigma) - shadow_coverage((p.y + height) * inv_sigma);
        mass += GL5_W[i] * span * exp(-0.5 * z * z);
    }
    return mass * span_x * 0.39894228 * inv_sigma;
}

float4 material(SurfaceInput input) {
    let ink = param(0u);
    let shape = param(1u);
    if (shape.w == 2.0 && shape.z < 0.0) {
        let coverage = capsule_coverage(input.uv, shape.xy);
        return float4(ink.rgb, ink.a * coverage);
    }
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
    let cutout = saturate(0.5 + edge / aa);
    let offset = param(3u).xy;
    if (shape.w == 2.0 && shape.z > 0.0) {
        if (cutout <= 0.0) return float4(0.0);
        let coverage = shape.y > 0.0
            ? ring_coverage(shadow_edge(input.local - offset) + shape.y, (4.0 / 3.0) * shape.z, shape.z)
            : capsule_shadow(input.local - offset, shape.z);
        return float4(ink.rgb, ink.a * coverage * cutout);
    }
    if (shape.z > 0.0) {
        if (cutout <= 0.0) return float4(0.0);
        let d = any(offset != float2(0.0)) ? shadow_edge(input.local - offset) : edge;
        let z = (d - shape.y) / max(shape.z, 0.001);
        return float4(ink.rgb, ink.a * shadow_coverage(z) * cutout);
    }
    let d = any(offset != float2(0.0)) ? shadow_edge(input.local - offset) : edge;
    let pixel = max(fwidth(d), 0.0001);
    let coverage = saturate(0.5 + (shape.y - d) / pixel);
    return float4(ink.rgb, ink.a * coverage * cutout);
}

#include "surface_entry.slang"
