import scene_geometry;
#include "surface_parameters.slang"

static const float ARC_HALF_SPAN = 0.80;

float arc_segment_sdf(float2 q, float angle, float mid_r, float half_w, float a0, float a1) {
    let clamped = clamp(angle, a0, a1);
    let nearest = float2(cos(clamped), sin(clamped)) * mid_r;
    return length(q - nearest) - half_w;
}

float4 material(SurfaceInput input) {
    // param(0): (side (-1 left / +1 right), mid_ratio, half_thick_ratio, value_fraction)
    // param(1): low / inactive_track color (rgba, opaque)
    // param(2): high / active_highlight color (rgba, opaque)
    // param(3): (gap_half_angle, stop_radius_ratio, disabled, has_gap_flag)
    let cfg = param(0u);
    let low_col = param(1u);
    let high_col = param(2u);
    let extra = param(3u);

    let side = cfg.x >= 0.0 ? 1.0 : -1.0;
    let mid_r = clamp(cfg.y, 0.35, 0.96);
    let half_w = clamp(cfg.z, 0.015, 0.22);
    let val = saturate(cfg.w);
    let gap_a = max(extra.x, 0.0);
    let stop_r = max(extra.y, 0.0);
    let disabled = extra.z > 0.5;
    let use_gap = extra.w > 0.5;

    let center = 0.5 * (input.bounds.xy + input.bounds.zw);
    let extent = input.bounds.zw - input.bounds.xy;
    let radius = max(0.5 * min(extent.x, extent.y), 1.0);
    let local_px = max(max(length(ddx(input.local)), length(ddy(input.local))), 1e-4);
    let px = local_px / radius;
    let p = (input.local - center) / radius;

    let q = float2(side * p.x, -p.y);
    let angle = atan2(q.y, q.x);
    let clamped = clamp(angle, -ARC_HALF_SPAN, ARC_HALF_SPAN);
    let t = saturate((clamped + ARC_HALF_SPAN) / (2.0 * ARC_HALF_SPAN));

    var sdf = 1e6;
    var active_part = false;
    var show_stop = false;
    let val_angle = lerp(-ARC_HALF_SPAN, ARC_HALF_SPAN, val);

    if (use_gap) {
        // Pull segment endpoints back by the semicircular cap radius so the true gap
        // between the two rounded caps equals `2 * gap_a` (exact Material 3 Expressive spacing).
        let cap_a = half_w / mid_r;
        let lo_end = val_angle - gap_a - cap_a;
        let hi_start = val_angle + gap_a + cap_a;
        var d_lo = 1e6;
        var d_hi = 1e6;
        if (lo_end >= -ARC_HALF_SPAN) {
            d_lo = arc_segment_sdf(q, angle, mid_r, half_w, -ARC_HALF_SPAN, lo_end);
        }
        if (hi_start <= ARC_HALF_SPAN) {
            d_hi = arc_segment_sdf(q, angle, mid_r, half_w, hi_start, ARC_HALF_SPAN);
            show_stop = (ARC_HALF_SPAN - hi_start) * mid_r > stop_r;
        }
        active_part = d_lo < d_hi;
        sdf = min(d_lo, d_hi);
    } else {
        sdf = arc_segment_sdf(q, angle, mid_r, half_w, -ARC_HALF_SPAN, ARC_HALF_SPAN);
    }

    let alpha = 1.0 - smoothstep(-px * 0.75, px * 0.75, sdf);
    if (alpha <= 0.001) {
        return float4(0.0);
    }

    var rgb = lerp(low_col.rgb, high_col.rgb, pow(t, 0.9));

    if (use_gap && !active_part && show_stop) {
        // Material Expressive stop dot at the top end of the upper track segment.
        let top_end = float2(cos(ARC_HALF_SPAN), sin(ARC_HALF_SPAN)) * mid_r;
        let stop_dot = 1.0 - smoothstep(stop_r - px * 0.7, stop_r + px * 0.7, length(q - top_end));
        let top_luma = dot(high_col.rgb, float3(0.2126, 0.7152, 0.0722));
        let stop_ink = top_luma > 0.55 ? float3(0.08) : float3(0.96);
        rgb = lerp(rgb, stop_ink, stop_dot * 0.45);
    }

    // Subtle neutral center tick at t = 0.5.
    let tick_pt = float2(mid_r, 0.0);
    let tick_r = min(half_w * 0.36, 0.022);
    let tick = 1.0 - smoothstep(tick_r - px * 0.6, tick_r + px * 0.6, length(q - tick_pt));
    let luma = dot(rgb, float3(0.2126, 0.7152, 0.0722));
    let tick_ink = luma > 0.52 ? float3(0.0) : float3(1.0);
    rgb = lerp(rgb, tick_ink, tick * 0.30);

    if (disabled) {
        let g = dot(rgb, float3(0.2126, 0.7152, 0.0722));
        rgb = lerp(rgb, float3(g), 0.75);
    }

    return float4(rgb, alpha);
}

#include "surface_entry.slang"
