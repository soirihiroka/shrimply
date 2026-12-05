import raster;

[[vk::binding(0, 0)]] Texture2DMS<float4> accumulated;
[[vk::binding(1, 0)]] Texture2DMS<float4> revealage;

[shader("vertex")]
float4 vertex(uint index : SV_VertexID) : SV_Position {
    let xy = fullscreen_triangle_uv(index);
    return float4(xy * 2.0 - 1.0, 0.0, 1.0);
}

[shader("fragment")]
float4 fragment(float4 position : SV_Position, uint sample_index : SV_SampleIndex) : SV_Target {
    let pixel = int2(position.xy);
    let color = accumulated.Load(pixel, sample_index);
    let alpha = 1.0 - revealage.Load(pixel, sample_index).r;
    return float4(color.rgb * (alpha / max(color.a, 0.00001)), alpha);
}
