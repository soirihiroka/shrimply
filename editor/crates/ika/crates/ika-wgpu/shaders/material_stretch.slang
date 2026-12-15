import material_gaussian;
import scene_geometry;
#include "surface_parameters.slang"

// Keep scroll gestures independent of compilation of the layer effects shader.
float4 material(SurfaceInput input) {
    let settings = param(0u);
    // HWUI StretchEffect.cpp, in normalized viewport coordinates.
    // Mirror the sampling curve for pulls at the bottom edge.
    static const float INTERPOLATION_STRENGTH_VALUE = 0.7;
    let distance = abs(settings.x);
    let offset = settings.x > 0.0 ? 1.0 - input.uv.y : input.uv.y;
    let variation = lerp(1.0, offset, INTERPOLATION_STRENGTH_VALUE);
    let y = 1.0 / (1.0 + distance) - offset / (1.0 + distance * variation);
    let uv = float2(input.uv.x, settings.x > 0.0 ? y : 1.0 - y);
    return straight(ika_surface_layer.SampleLevel(image_sampler, uv, 0.0) * settings.y);
}

#include "surface_entry.slang"
