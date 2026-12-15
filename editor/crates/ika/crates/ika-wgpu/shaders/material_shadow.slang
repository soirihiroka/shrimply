import scene_geometry;
#include "surface_parameters.slang"

// Integrated Gaussian across the rounded contour. No offscreen surface or
// framebuffer sample, and no shadow under translucent client content.
float shadow_edge(float2 p) {
    let shape = param(1u);
    let pointer = param(3u).zw;
    return pointer.y != 0.0 ? popover_edge(p, param(2u), shape.x, pointer).z
                            : box_edge(p, param(2u), shape.x, shape.w > 0.5);
}

float4 material(SurfaceInput input) {
    let ink = param(0u);
    let shape = param(1u);
    let edge = shadow_edge(input.local);
    let aa = max(fwidth(edge), 0.0001);
    // A negative sigma draws the shape itself, or an inset stroke.
    if (shape.z < 0.0) {
        let outer = saturate(0.5 - edge / aa);
        let inner = shape.y > 0.0 ? saturate(0.5 - (edge + shape.y) / aa) : 0.0;
        return float4(ink.rgb, ink.a * (outer - inner));
    }
    let offset = param(3u).xy;
    let d = any(offset != float2(0.0)) ? shadow_edge(input.local - offset) : edge;
    let pixel = max(fwidth(d), 0.0001);
    let z = (d - shape.y) / max(shape.z, 0.001);
    let coverage = shape.z > 0.0
        ? 1.0 / (1.0 + exp(clamp(z * (1.5976 + 0.07056 * z * z), -20.0, 20.0)))
        : saturate(0.5 + (shape.y - d) / pixel);
    return float4(ink.rgb, ink.a * coverage * saturate(0.5 + edge / aa));
}

#include "surface_entry.slang"
