struct Varying {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
};

[[vk::binding(0, 0)]] Texture2D<float4> pixels;
[[vk::binding(1, 0)]] SamplerState linear_filter;

[shader("vertex")]
Varying vertex(uint index : SV_VertexID) {
    let uv = float2((index << 1u) & 2u, index & 2u);
    return {float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0), uv};
}

[shader("fragment")]
float4 fragment(Varying input) : SV_Target0 {
    return pixels.Sample(linear_filter, input.uv);
}
