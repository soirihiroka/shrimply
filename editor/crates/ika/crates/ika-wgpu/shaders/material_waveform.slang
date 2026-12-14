import scene_geometry;
#include "surface_parameters.slang"

[[vk::binding(4, 1)]] StructuredBuffer<float> layer_values;

uint waveform_level_offset(uint target_level, uint n0, out uint len, out uint actual_level) {
    uint off = 0u;
    len = max(n0, 1u);
    actual_level = 0u;
    for (uint l = 0u; l < target_level && len > 1u; l += 1u) {
        off += len;
        len = (len + 1u) >> 1u;
        actual_level += 1u;
    }
    return off;
}

float peak_at(uint off, uint len, int idx) {
    if (idx < 0 || idx >= int(len)) {
        return 0.0;
    }
    return layer_values[off + uint(idx)];
}

float peak_clamped(uint off, uint len, int idx) {
    return layer_values[off + uint(clamp(idx, 0, int(len) - 1))];
}

// O(1) subpixel-accurate max-envelope from the 1D mip pyramid with linear edge interpolation.
float sample_envelope(float bin, float span, uint n0) {
    uint target_level = span > 2.0 ? min(uint(floor(log2(span * 0.5))), 22u) : 0u;
    uint len = n0;
    uint actual_level = 0u;
    uint off = waveform_level_offset(target_level, n0, len, actual_level);
    float stride = float(1u << actual_level);
    float lo_f = (bin - 0.5 * span + 0.5) / stride - 0.5;
    float hi_f = (bin + 0.5 * span + 0.5) / stride - 0.5;
    int lo_i = int(floor(lo_f));
    int hi_i = int(floor(hi_f));
    float edge_lo = lerp(peak_at(off, len, lo_i), peak_at(off, len, lo_i + 1), lo_f - float(lo_i));
    float edge_hi = lerp(peak_at(off, len, hi_i), peak_at(off, len, hi_i + 1), hi_f - float(hi_i));
    float peak = max(edge_lo, edge_hi);
    int first = lo_i + 1;
    int last = min(hi_i, first + 7);
    for (int idx = first; idx <= last; idx += 1) {
        peak = max(peak, peak_at(off, len, idx));
    }
    return peak;
}

// Fritsch-Carlson monotone cubic Hermite spline (C1 continuous, overshoot-free) + analytic slope.
float sample_cubic(float bin, uint n0, out float dh_dbin) {
    if (bin < -0.5 || bin > float(n0) - 0.5) {
        dh_dbin = 0.0;
        return 0.0;
    }
    if (n0 <= 1u) {
        dh_dbin = 0.0;
        return peak_at(0u, n0, 0);
    }
    float clamped = clamp(bin, 0.0, float(n0 - 1u));
    int i = min(int(floor(clamped)), int(n0) - 2);
    float t = clamped - float(i);
    float p0 = peak_clamped(0u, n0, i - 1);
    float p1 = peak_clamped(0u, n0, i);
    float p2 = peak_clamped(0u, n0, i + 1);
    float p3 = peak_clamped(0u, n0, i + 2);
    float d0 = p1 - p0;
    float d1 = p2 - p1;
    float d2 = p3 - p2;
    float m1 = (d0 * d1 > 0.0) ? (2.0 * d0 * d1) / (d0 + d1) : 0.0;
    float m2 = (d1 * d2 > 0.0) ? (2.0 * d1 * d2) / (d1 + d2) : 0.0;
    float t2 = t * t;
    float t3 = t2 * t;
    float h = (2.0 * t3 - 3.0 * t2 + 1.0) * p1
            + (t3 - 2.0 * t2 + t) * m1
            + (-2.0 * t3 + 3.0 * t2) * p2
            + (t3 - t2) * m2;
    dh_dbin = (6.0 * t2 - 6.0 * t) * (p1 - p2)
            + (3.0 * t2 - 4.0 * t + 1.0) * m1
            + (3.0 * t2 - 2.0 * t) * m2;
    return saturate(h);
}

float apply_curve(float t, float curve) {
    float x = saturate(t);
    if (curve > 2.5) {
        return x * x * (3.0 - 2.0 * x);
    }
    if (curve > 1.5) {
        float inv = 1.0 - x;
        return 1.0 - inv * inv;
    }
    if (curve > 0.5) {
        return x * x;
    }
    return x;
}

float4 material(SurfaceInput input) {
    let p0 = param(0u);
    let p1 = param(1u);
    let p2 = param(2u);
    let p3 = param(3u);

    let centered = p2.w >= 0.5;
    let n0 = uint(max(p2.z, 1.0));
    let bin = lerp(p2.x, p2.y, input.uv.x);
    let px_x = max(abs(ddx(input.local.x)), 1e-4);
    let px_y = max(abs(ddy(input.local.y)), 1e-4);
    let du_dx = max(abs(ddx(input.uv.x)), 1e-6);
    let bins_per_px = max(abs(ddx(bin)), 1e-6);
    let bins_per_logical_x = bins_per_px / px_x;
    let zoom_blend = smoothstep(1.25, 0.35, bins_per_px);

    float env = sample_envelope(bin, bins_per_px, n0);
    float dh_dbin = 0.0;
    float cub = zoom_blend > 0.0 ? sample_cubic(bin, n0, dh_dbin) : env;
    float raw_peak = lerp(env, cub, zoom_blend);

    float gain = 1.0;
    if (!centered) {
        if (p1.y > p1.x) {
            gain *= apply_curve((input.uv.x - p1.x) / (p1.y - p1.x), p3.x);
        }
        if (p1.w > p1.z) {
            gain *= 1.0 - apply_curve((input.uv.x - p1.z) / (p1.w - p1.z), p3.y);
        }
    }
    float peak = raw_peak * gain;

    let size = max(input.bounds.zw - input.bounds.xy, float2(1.0));
    let local_y = input.local.y - input.bounds.y;

    float dist_y;
    float bot_mask;
    float wave_h;
    float dwave_dp;
    if (centered) {
        let max_h = max(size.y * 0.5 - 3.0, 1.0);
        dist_y = abs(local_y - size.y * 0.5);
        bot_mask = 1.0;
        wave_h = max(peak * max_h, 1.0);
        dwave_dp = max_h;
    } else {
        let max_h = max(size.y - 6.0, 1.0);
        dist_y = (size.y - 3.0) - local_y;
        bot_mask = saturate(0.5 + dist_y / px_y);
        wave_h = peak > 0.0002 ? max(sqrt(peak) * max_h, 1.0) : 0.0;
        dwave_dp = peak > 0.0002 ? (0.5 * max_h / sqrt(max(peak, 0.0004))) : 0.0;
    }

    let slope_cubic = abs(dh_dbin * gain * dwave_dp * bins_per_logical_x);
    let slope_env = abs(ddx(wave_h)) / px_x;
    let slope = min(lerp(slope_env, slope_cubic, zoom_blend), 6.0);
    let inv_grad = rsqrt(1.0 + slope * slope);
    let sd_px = (dist_y - wave_h) * inv_grad / px_y;

    let fill = saturate(0.5 - sd_px) * bot_mask;
    let half_stroke_px = 0.75 / px_y;
    let raw_stroke = saturate(0.5 + half_stroke_px - abs(sd_px)) * bot_mask;
    let stroke = (centered || wave_h > 0.0) ? raw_stroke : raw_stroke * 0.35;
    let coverage = max(fill * lerp(1.0, 0.38, zoom_blend), stroke * zoom_blend);

    float4 ink = p0;
    if (centered && p3.x < 1.5) {
        let split_t = saturate((input.uv.x - p3.x) / du_dx + 0.5);
        ink = lerp(p0, p1, split_t);
    }
    return float4(ink.rgb, ink.a * coverage);
}

#include "surface_entry.slang"
