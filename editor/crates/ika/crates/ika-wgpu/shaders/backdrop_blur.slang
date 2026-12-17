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
    if (pixel.axis == 4u || pixel.axis == 5u) {
        let uv_clip = blur_input.parameters_and_bounds[3];
        let uv_bounds = (blur_input.viewport.z > 1.5 && uv_clip.z > uv_clip.x && uv_clip.w > uv_clip.y)
            ? uv_clip
            : float4(0.0, 0.0, 1.0, 1.0);
        if (pixel.axis == 5u) {
            let d = 1.0 / src_size;
            return 0.25 * (
                source.SampleLevel(source_sampler, clamp(pixel.uv + float2(-d.x, -d.y), uv_bounds.xy, uv_bounds.zw), 0.0)
                + source.SampleLevel(source_sampler, clamp(pixel.uv + float2( d.x, -d.y), uv_bounds.xy, uv_bounds.zw), 0.0)
                + source.SampleLevel(source_sampler, clamp(pixel.uv + float2(-d.x,  d.y), uv_bounds.xy, uv_bounds.zw), 0.0)
                + source.SampleLevel(source_sampler, clamp(pixel.uv + float2( d.x,  d.y), uv_bounds.xy, uv_bounds.zw), 0.0)
            );
        }
        return source.SampleLevel(source_sampler, clamp(pixel.uv, uv_bounds.xy, uv_bounds.zw), 0.0);
    }
    // Glass reads a trilinear pyramid starting at 1/4 resolution (4x4 box mip 0),
    // with each subsequent level applying a variance-matched 9-tap bilinear filter.
    if (pixel.axis >= 2u) {
        let sidebar = blur_input.parameters_and_bounds[2].x == 6.0;
        if (pixel.axis == 2u) {
            let base = pixel.position.xy * (4.0 / src_size);
            let d = 1.0 / src_size;
            let center = 0.25 * (
                source.SampleLevel(source_sampler, base + float2(-d.x, -d.y), 0.0)
                + source.SampleLevel(source_sampler, base + float2( d.x, -d.y), 0.0)
                + source.SampleLevel(source_sampler, base + float2(-d.x,  d.y), 0.0)
                + source.SampleLevel(source_sampler, base + float2( d.x,  d.y), 0.0)
            );
            // Resolve genuine source transparency over the window before
            // reusing alpha for the bounded pyramid's sample coverage.
            if (sidebar) {
                let bg = blur_input.parameters_and_bounds[0].rgb;
                return float4(center.rgb + bg * (1.0 - center.a), 1.0);
            }
            return center;
        }
        let step = 2.0 / src_size;
        let center = source.SampleLevel(source_sampler, pixel.position.xy * step, 0.0);
        float4 sum = 0.105469 * center;
        [unroll] for (int i = 0; i < 4; ++i) {
            let x = (i & 1) == 0 ? 1.0 : -1.0;
            let y = (i & 2) == 0 ? 1.0 : -1.0;
            let axis = i < 2 ? float2(x * 1.467402, 0.0) : float2(0.0, x * 1.467402);
            sum += 0.14654541 * source.SampleLevel(source_sampler, (pixel.position.xy + axis) * step, 0.0);
            sum += 0.0770874 * source.SampleLevel(source_sampler, (pixel.position.xy + float2(x, y)) * step, 0.0);
        }
        // The bounded sidebar pyramid is cleared beyond the capture.
        // Renormalize before storing each mip so a uniform backdrop stays
        // uniform even when the filter straddles the edge of the snapshot.
        if (sidebar && sum.a > 0.0) return float4(sum.rgb / sum.a, 1.0);
        return sum;
    }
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
