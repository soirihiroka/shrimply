import raster;

struct Placement {
    float4 rect;
    float2 viewport;
    uint rotation;
    uint premultiplied;
};

[[vk::push_constant]] ConstantBuffer<Placement> placement;
[[vk::binding(0, 0)]] Texture2D<float4> picture;
[[vk::binding(1, 0)]] SamplerState picture_sampler;

struct Vertex {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
};

[shader("vertex")]
Vertex vertex(uint index : SV_VertexID) {
    float2 xy = float2(index & 1u, index >> 1u);
    float2 screen = (placement.rect.xy + placement.rect.zw * xy) / placement.viewport;
    float2 uv = xy;
    switch (placement.rotation) {
    case 1u: uv = float2(xy.y, 1.0 - xy.x); break;
    case 2u: uv = 1.0 - xy; break;
    case 3u: uv = float2(1.0 - xy.y, xy.x); break;
    default: break;
    }
    return {float4(2.0 * screen - 1.0, 0.0, 1.0), uv};
}

[shader("fragment")]
float4 fragment(Vertex input) : SV_Target0 {
    float4 pixel = picture.Sample(picture_sampler, input.uv);
    return placement.premultiplied != 0u ? pixel : premultiply_rgba(pixel);
}
