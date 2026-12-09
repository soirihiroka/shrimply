import color;
import material_support;

float4 straight(float4 color) {
    if (color.a == 0.0) { return float4(0.0); }
    return float4(color.rgb / color.a, color.a);
}

float3 svg_linear(float3 rgb) {
    return float3(
        srgb_to_linear_channel(rgb.r),
        srgb_to_linear_channel(rgb.g),
        srgb_to_linear_channel(rgb.b));
}

float3 svg_srgb(float3 rgb) {
    return float3(
        linear_channel_to_srgb(rgb.r),
        linear_channel_to_srgb(rgb.g),
        linear_channel_to_srgb(rgb.b));
}

float4 gaussian_axis(Texture2D<float4> source, SamplerState source_sampler, float2 uv, float sigma, float2 axis, bool linear_space, bool extend_edges) {
    if (sigma <= 0.0) {
        return source.SampleLevel(source_sampler, uv, 0.0);
    }
    let dimension = float2(texture_size(source));
    let direction = axis / dimension;
    let radius = ceil(3.0 * sigma);
    // Wide shadows sample proportionally farther apart while retaining a
    // bounded pair of passes. Ordinary radii sample every covered pixel.
    let step = max(radius / 24.0, 1.0);
    let taps = int(ceil(radius / step));
    float4 total = float4(0.0);
    float weight_sum = 0.0;
    for (int i = -taps; i <= taps; i++) {
        let offset = float(i) * step;
        let normalized = offset / sigma;
        let weight = exp(-0.5 * normalized * normalized);
        let sample_uv = uv + direction * offset;
        weight_sum += weight;
        if (extend_edges || (all(sample_uv >= float2(0.0)) && all(sample_uv < float2(1.0)))) {
            float4 premul = source.SampleLevel(source_sampler, sample_uv, 0.0);
            if (linear_space) {
                let color = straight(premul);
                premul = float4(svg_linear(clamp(color.rgb, float3(0.), float3(1.))) * color.a, color.a);
            }
            total += premul * weight;
        }
    }
    let premul = total / weight_sum;
    if (linear_space) {
        let color = straight(premul);
        return float4(svg_srgb(clamp(color.rgb, float3(0.), float3(1.))) * color.a, color.a);
    }
    return premul;
}
