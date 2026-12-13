import background_common;

[[vk::binding(0, 0)]] RWStructuredBuffer<uint> output_pixels;
[[vk::binding(1, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> pixels;
[[vk::binding(2, 0)]] ConstantBuffer<BackgroundUniforms> uniforms;

[shader("compute")]
[numthreads(16, 16, 1)]
void render_background(uint3 id : SV_DispatchThreadID) {
    if (id.x >= uniforms.common.width || id.y >= uniforms.common.height) return;
    output_pixels[id.y * uniforms.common.width + id.x] = packRgba(backgroundColor(uniforms, id.xy));
}

[shader("compute")]
[numthreads(16, 16, 1)]
void generate_background(uint3 id : SV_DispatchThreadID) {
    if (id.x >= uniforms.common.width || id.y >= uniforms.common.height) return;
    pixels.Store(int2(id.xy), backgroundColor(uniforms, id.xy));
}
