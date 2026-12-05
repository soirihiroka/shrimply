import material_support;
import material_noise;
#include "geometry.slang"
#define IKA_CUSTOM_SURFACE
#include "surface_parameters.slang"

// Keep the callable interface in the emitted module. The build replaces this
// function with the authored material before WebGPU compiles the shader.
[noinline]
float4 material(SurfaceInput input) {
    let seed = uint(input.pixel.x);
    let cell = int2(input.pixel);
    let noise = ika_noise_hash(cell, seed) +
                ika_noise_gradient(cell, seed, false).x +
                ika_gradient_noise(input.uv, seed, false) +
                ika_filtered_gradient_noise(input.local, input.bounds.x, seed);
    let tone = ika_periodic_coverage(input.local.x, input.uv.x, input.bounds.y) + noise;
    return ika_shade_surface(param(seed) + backdrop(input.pixel) + frosted_backdrop(input.pixel), tone);
}

#include "surface_entry.slang"
