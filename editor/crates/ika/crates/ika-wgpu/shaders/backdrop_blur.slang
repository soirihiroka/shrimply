import material_gaussian;
import material_support;
import raster;

struct BlurUniforms {
    float4 parameters_and_bounds[7];
    float4 viewport;
};

struct BlurVertex {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] nointerpolation uint axis : TEXCOORD1;
};

[[vk::binding(0, 0)]] Texture2D<float4> source;
[[vk::binding(1, 0)]] SamplerState source_sampler;
[[vk::binding(2, 0)]] ConstantBuffer<BlurUniforms> blur_input;

[shader("vertex")]
BlurVertex vertex(uint index : SV_VertexID, uint axis : SV_InstanceID) {
    let uv = fullscreen_triangle_uv(index);
    BlurVertex result = {float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0), uv, axis};
    return result;
}

[shader("fragment")]
float4 fragment(BlurVertex pixel) : SV_Target {
    let src_size = float2(texture_size(source));
    let axis = pixel.axis == 1u ? float2(0., 1.) : float2(1., 0.);
    let scale = pixel.axis == 1u
        ? src_size.y * blur_input.viewport.y
        : src_size.x * blur_input.viewport.x;
    let uv_clip = blur_input.parameters_and_bounds[3];
    let uv_bounds = (blur_input.viewport.z > 1.5 && uv_clip.z > uv_clip.x && uv_clip.w > uv_clip.y)
        ? uv_clip
        : float4(0.0, 0.0, 1.0, 1.0);
    float sigma = blur_input.viewport.w * scale;
    let pocket = blur_input.parameters_and_bounds[2];
    if (blur_input.viewport.z > 1.5 && pocket.y > 0.0) {
        let basis = blur_input.parameters_and_bounds[4];
        let origin = blur_input.parameters_and_bounds[5];
        let bounds = blur_input.parameters_and_bounds[6];
        let y = origin.y + dot(basis.yw, pixel.uv / blur_input.viewport.xy);
        let distance = pocket.w > 0.0 ? bounds.w - y : y - bounds.y;
        sigma *= saturate((distance - pocket.x) / pocket.y);
    }
    return gaussian_axis(
        source,
        source_sampler,
        pixel.uv,
        sigma,
        axis,
        false,
        true,
        uv_bounds
    );
}
