import material_gaussian;
import scene_geometry;
#include "surface_parameters.slang"

// Keep scroll gestures independent of compilation of the layer effects shader.
float4 material(SurfaceInput input) {
    let settings = param(0u);
    // HWUI StretchEffect.cpp, in normalized viewport coordinates.
    // Mirror each axis independently so its pulled edge stays fixed.
    static const float INTERPOLATION_STRENGTH_VALUE = 0.7;
    let distance = abs(settings.zw);
    let leading = settings.zw > 0.0;
    let bounds = param(1u);
    let local = (input.uv - bounds.xy) / max(bounds.zw, float2(1e-6));
    let offset = select(leading, 1.0 - saturate(local), saturate(local));
    let variation = lerp(float2(1.0), offset, INTERPOLATION_STRENGTH_VALUE);
    let warped = 1.0 / (1.0 + distance) - offset / (1.0 + distance * variation);
    let transformed = bounds.xy + bounds.zw * select(leading, warped, 1.0 - warped);
    // Keep labels fixed on X, the ruler on Y, and the shared corner on both.
    let uv = select(local == saturate(local), select(distance > 0.0, transformed, input.uv), input.uv);
    return straight(ika_surface_layer.SampleLevel(image_sampler, uv, 0.0) * settings.y);
}

#include "surface_entry.slang"
