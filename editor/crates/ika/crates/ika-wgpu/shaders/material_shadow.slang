import scene_geometry;
#include "surface_parameters.slang"

// Integrated Gaussian across the rounded contour. No offscreen surface or
// framebuffer sample, and no shadow under translucent client content.
float4 material(SurfaceInput input) {
    let ink = param(0u);
    let shape = param(1u);
    let continuous = shape.w > 0.5;
    let edge = box_edge(input.local, param(2u), shape.x, continuous);
    let offset = param(3u).xy;
    let d = any(offset != float2(0.0))
        ? box_edge(input.local - offset, param(2u), shape.x, continuous)
        : edge;
    let pixel = max(fwidth(d), 0.0001);
    let z = (d - shape.y) / max(shape.z, 0.001);
    let coverage = shape.z > 0.0
        ? 1.0 / (1.0 + exp(clamp(z * (1.5976 + 0.07056 * z * z), -20.0, 20.0)))
        : saturate(0.5 + (shape.y - d) / pixel);
    return float4(ink.rgb, ink.a * coverage * saturate(0.5 + edge / max(fwidth(edge), 0.0001)));
}

#include "surface_entry.slang"
