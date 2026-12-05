#ifdef IKA_CUSTOM_SURFACE
#define IKA_SURFACE_ABI [noinline]
#else
#define IKA_SURFACE_ABI
#endif

struct SurfaceInput {
    float2 uv;
    float2 local;
    float4 bounds;
    float2 pixel;
};

struct SurfaceUniforms {
    IKA_SURFACE_ABI float4 parameters[6];
    float4 bounds;
    float4 viewport;
};

[[vk::binding(2, 1)]] ConstantBuffer<SurfaceUniforms> surface;
[[vk::binding(3, 1)]] Texture2D<float4> ika_surface_layer;

IKA_SURFACE_ABI float4 param(uint index) {
    return surface.parameters[min(index, 3u)];
}

IKA_SURFACE_ABI float4 backdrop(float2 pixel) {
    if (surface.viewport.z == 0.0) {
        return float4(0.0);
    }
    return image.SampleLevel(image_sampler, pixel * surface.viewport.xy, 0.0);
}

IKA_SURFACE_ABI float4 frosted_backdrop(float2 pixel) {
    if (surface.viewport.w == 0.0) {
        return backdrop(pixel);
    }
    return ika_surface_layer.SampleLevel(image_sampler, pixel * surface.viewport.xy, 0.0);
}

// Integrate a centered periodic stripe across the pixel footprint.
IKA_SURFACE_ABI float ika_periodic_coverage(float phase, float width, float footprint) {
    let center = frac(phase + 0.5 * width);
    let low = center - 0.5 * footprint;
    let high = center + 0.5 * footprint;
    let inside = (floor(high) - floor(low)) * width + min(frac(high), width) - min(frac(low), width);
    return clamp(inside / footprint, 0.0, 1.0);
}

IKA_SURFACE_ABI float4 ika_shade_surface(float4 color, float tone) {
    let range = choose(color.rgb, float3(1.0) - color.rgb, tone > 0.0);
    return float4(color.rgb + tone * range, color.a);
}
