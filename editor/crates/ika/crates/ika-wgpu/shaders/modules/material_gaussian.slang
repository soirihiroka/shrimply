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

float4 gaussian_sample(Texture2D<float4> source, SamplerState source_sampler, float2 uv, bool linear_space) {
    float4 premul = source.SampleLevel(source_sampler, uv, 0.0);
    if (linear_space) {
        let color = straight(premul);
        premul = float4(svg_linear(clamp(color.rgb, float3(0.), float3(1.))) * color.a, color.a);
    }
    return premul;
}

bool in_unit_bounds(float2 uv) {
    return all(uv >= float2(0.0)) && all(uv < float2(1.0));
}

float4 gaussian_pair_clamped(
    Texture2D<float4> source,
    SamplerState source_sampler,
    float2 uv_a,
    float2 uv_b,
    float2 uv_pair,
    float w_a,
    float w_b,
    float w_pair
) {
    if (in_unit_bounds(uv_a) && in_unit_bounds(uv_b)) {
        return source.SampleLevel(source_sampler, uv_pair, 0.0) * w_pair;
    }
    float4 sum = float4(0.0);
    if (in_unit_bounds(uv_a)) {
        sum += source.SampleLevel(source_sampler, uv_a, 0.0) * w_a;
    }
    if (in_unit_bounds(uv_b)) {
        sum += source.SampleLevel(source_sampler, uv_b, 0.0) * w_b;
    }
    return sum;
}

float4 gaussian_axis(
    Texture2D<float4> source,
    SamplerState source_sampler,
    float2 uv,
    float sigma,
    float2 axis,
    bool linear_space,
    bool extend_edges,
    float4 uv_bounds = float4(0.0, 0.0, 1.0, 1.0),
) {
    if (sigma <= 0.0) {
        return source.SampleLevel(source_sampler, clamp(uv, uv_bounds.xy, uv_bounds.zw), 0.0);
    }
    let dimension = float2(texture_size(source));
    let direction = axis / dimension;
    let radius = ceil(3.0 * sigma);
    // Wide shadows sample proportionally farther apart while retaining a
    // bounded pair of passes. Ordinary radii sample every covered pixel.
    let step = max(radius / 24.0, 1.0);
    let taps = int(ceil(radius / step));
    let inv_sigma = 1.0 / sigma;
    let axis_aligned = axis.x == 0.0 || axis.y == 0.0;
    float4 total = float4(0.0);
    float weight_sum = 1.0;
    if (extend_edges) {
        total = gaussian_sample(source, source_sampler, clamp(uv, uv_bounds.xy, uv_bounds.zw), linear_space);
    } else if (in_unit_bounds(uv)) {
        total = gaussian_sample(source, source_sampler, uv, linear_space);
    }
    // Multiplicative Gaussian recurrence: exp(-0.5 * (i * k)^2) using 1 exp() per pixel.
    let k = step * inv_sigma;
    let g = exp(-0.5 * k * k);
    let d = g * g;
    float w = 1.0;
    float m = g;
    if (!linear_space && step == 1.0 && axis_aligned) {
        // Exact linear-filtered paired Gaussian taps: combining adjacent unit-spaced
        // taps (i, i + 1) with weight w_a + w_b at offset i + w_b / (w_a + w_b) is
        // mathematically identical under bilinear filtering while halving texture fetches.
        for (int i = 1; i <= taps; i += 2) {
            let o_a = float(i);
            w *= m;
            m *= d;
            let w_a = w;
            if (i + 1 <= taps) {
                let o_b = float(i + 1);
                w *= m;
                m *= d;
                let w_b = w;
                let w_pair = w_a + w_b;
                let offset = o_a + w_b / w_pair;
                weight_sum += 2.0 * w_pair;
                if (extend_edges) {
                    let delta = direction * offset;
                    total += (
                        source.SampleLevel(source_sampler, clamp(uv + delta, uv_bounds.xy, uv_bounds.zw), 0.0)
                        + source.SampleLevel(source_sampler, clamp(uv - delta, uv_bounds.xy, uv_bounds.zw), 0.0)
                    ) * w_pair;
                } else {
                    let delta_a = direction * o_a;
                    let delta_b = direction * o_b;
                    let delta_pair = direction * offset;
                    total += gaussian_pair_clamped(
                        source, source_sampler, uv + delta_a, uv + delta_b, uv + delta_pair, w_a, w_b, w_pair
                    );
                    total += gaussian_pair_clamped(
                        source, source_sampler, uv - delta_a, uv - delta_b, uv - delta_pair, w_a, w_b, w_pair
                    );
                }
            } else {
                weight_sum += 2.0 * w_a;
                let delta = direction * o_a;
                let pos_uv = uv + delta;
                if (extend_edges) {
                    total += source.SampleLevel(source_sampler, clamp(pos_uv, uv_bounds.xy, uv_bounds.zw), 0.0) * w_a;
                } else if (in_unit_bounds(pos_uv)) {
                    total += source.SampleLevel(source_sampler, pos_uv, 0.0) * w_a;
                }
                let neg_uv = uv - delta;
                if (extend_edges) {
                    total += source.SampleLevel(source_sampler, clamp(neg_uv, uv_bounds.xy, uv_bounds.zw), 0.0) * w_a;
                } else if (in_unit_bounds(neg_uv)) {
                    total += source.SampleLevel(source_sampler, neg_uv, 0.0) * w_a;
                }
            }
        }
    } else {
        for (int i = 1; i <= taps; i++) {
            let offset = float(i) * step;
            w *= m;
            m *= d;
            let weight = w;
            let delta = direction * offset;
            weight_sum += 2.0 * weight;
            let pos_uv = uv + delta;
            if (extend_edges) {
                total += gaussian_sample(source, source_sampler, clamp(pos_uv, uv_bounds.xy, uv_bounds.zw), linear_space) * weight;
            } else if (in_unit_bounds(pos_uv)) {
                total += gaussian_sample(source, source_sampler, pos_uv, linear_space) * weight;
            }
            let neg_uv = uv - delta;
            if (extend_edges) {
                total += gaussian_sample(source, source_sampler, clamp(neg_uv, uv_bounds.xy, uv_bounds.zw), linear_space) * weight;
            } else if (in_unit_bounds(neg_uv)) {
                total += gaussian_sample(source, source_sampler, neg_uv, linear_space) * weight;
            }
        }
    }
    let premul = total / weight_sum;
    if (linear_space) {
        let color = straight(premul);
        return float4(svg_srgb(clamp(color.rgb, float3(0.), float3(1.))) * color.a, color.a);
    }
    return premul;
}
