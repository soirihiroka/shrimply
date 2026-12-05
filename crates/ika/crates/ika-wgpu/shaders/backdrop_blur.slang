import material_gaussian;
import material_support;

struct BlurUniforms {
    float4 parameters_and_bounds[7];
    float4 viewport;
};

struct BlurVertex {
    float4 position : SV_Position;
    [[vk::location(0)]] nointerpolation uint axis : TEXCOORD0;
};

[[vk::binding(0, 0)]] Texture2D<float4> source;
[[vk::binding(1, 0)]] SamplerState source_sampler;
[[vk::binding(2, 0)]] ConstantBuffer<BlurUniforms> blur_input;

[shader("vertex")]
BlurVertex vertex(uint index : SV_VertexID, uint axis : SV_InstanceID) {
    let xy = float2(float((index << 1u) & 2u), float(index & 2u));
    BlurVertex result = {float4(xy * 2.0 - 1.0, 0.0, 1.0), axis};
    return result;
}

[shader("fragment")]
float4 fragment(BlurVertex pixel) : SV_Target {
    let uv = pixel.position.xy / float2(texture_size(source));
    let axis = pixel.axis == 1u ? float2(0., 1.) : float2(1., 0.);
    return gaussian_axis(source, source_sampler, uv, blur_input.viewport.w, axis, false, true);
}
