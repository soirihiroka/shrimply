import raster;

// One invocation per output texel, with inputs in a WebGL 2 uniform block.
struct PixelInputs {
    float4 size;
    float4 values[256];
};
[[vk::binding(0, 0)]] ConstantBuffer<PixelInputs> pixel_inputs;

[noinline]
float ika_input(uint index) {
    return pixel_inputs.values[index / 4u][index % 4u];
}

// Replaced by the same pixel function used by the compute entry point.
[noinline]
float4 ika_pixel(float2 uv, uint2 size) {
    return float4(uv, ika_input(size.x), ika_input(size.y));
}

[shader("vertex")]
float4 vertex(uint index : SV_VertexID) : SV_Position {
    return float4(fullscreen_triangle_uv(index) * 2.0 - 1.0, 0.0, 1.0);
}

[shader("fragment")]
float4 fragment(float4 position : SV_Position) : SV_Target {
    let size = pixel_inputs.size.xy;
    return ika_pixel(position.xy / size, uint2(size));
}
