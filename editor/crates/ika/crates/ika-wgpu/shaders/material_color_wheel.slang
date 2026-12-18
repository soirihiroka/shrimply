import scene_geometry;
#include "surface_parameters.slang"

// Calibrated RGB primary color wheel matching the grading tight-frame axes
// (Red 110 deg, Green -10 deg, Blue -130 deg in screen-up coordinates).
static const float2 U_R = float2(-0.34202014, -0.93969262);
static const float2 U_G = float2(0.98480775, 0.17364818);
static const float2 U_B = float2(-0.64278761, 0.76604444);

float3 wheel_hue(float2 dir) {
    let c = float3(dot(dir, U_R), dot(dir, U_G), dot(dir, U_B));
    let lo = min(c.x, min(c.y, c.z));
    let hi = max(c.x, max(c.y, c.z));
    return saturate((c - float3(lo)) / max(hi - lo, 1e-4));
}

float4 material(SurfaceInput input) {
    // param(0): surface neutral color (rgb, dark_flag)
    // param(1): border color (rgba)
    // param(2): (hover_amount, pressed_amount, disabled_flag, 0.0)
    let surface = param(0u);
    let border = param(1u);
    let state = param(2u);

    let center = 0.5 * (input.bounds.xy + input.bounds.zw);
    let extent = input.bounds.zw - input.bounds.xy;
    let radius = max(0.5 * min(extent.x, extent.y), 1.0);
    let local_px = max(max(length(ddx(input.local)), length(ddy(input.local))), 1e-4);
    let px = local_px / radius;
    let p = (input.local - center) / radius;
    let r = length(p);
    let outer_alpha = 1.0 - smoothstep(1.0 - px * 1.1, 1.0 + px * 0.4, r);
    if (outer_alpha <= 0.001) {
        return float4(0.0);
    }

    let dark = surface.a > 0.5;
    let dir = r > 1e-4 ? (p / r) : float2(1.0, 0.0);
    let hue = wheel_hue(dir);

    // Subtle interior chroma field + vivid outer hue reference ring.
    let ring_inner = 0.87;
    let ring_mask = smoothstep(ring_inner - px * 1.4, ring_inner + px * 1.4, r);
    let field_r = saturate(r / ring_inner);
    let chroma_curve = pow(field_r, 1.25);

    let center_bg = surface.rgb;
    let field_tint = lerp(hue, float3(0.5), dark ? 0.12 : 0.18);
    let field_strength = (dark ? 0.52 : 0.42) + state.x * 0.06 + state.y * 0.06;
    let field_rgb = lerp(center_bg, field_tint, chroma_curve * field_strength);

    // Outer hue ring stays saturated and luminous so color direction is clear.
    let ring_rgb = lerp(hue, float3(dark ? 0.16 : 0.92), dark ? 0.18 : 0.14);
    var rgb = lerp(field_rgb, ring_rgb, ring_mask);

    // Subtle concentric calibration rings (35% and 70% of control field) + crosshairs.
    let guide_ink = float3(dark ? 1.0 : 0.0);
    let guide_alpha = (dark ? 0.13 : 0.10) * (1.0 - ring_mask);
    let ring_w = max(px * 0.9, 0.008);
    let g1 = 1.0 - smoothstep(ring_w * 0.5, ring_w * 1.6, abs(field_r - 0.35));
    let g2 = 1.0 - smoothstep(ring_w * 0.5, ring_w * 1.6, abs(field_r - 0.70));
    let cross_x = 1.0 - smoothstep(ring_w * 0.5, ring_w * 1.5, abs(p.x));
    let cross_y = 1.0 - smoothstep(ring_w * 0.5, ring_w * 1.5, abs(p.y));
    let cross_fade = smoothstep(0.04, 0.14, field_r) * (1.0 - smoothstep(0.92, 1.0, field_r));
    let guides = max(max(g1, g2) * 0.85, max(cross_x, cross_y) * cross_fade * 0.75);
    rgb = lerp(rgb, guide_ink, guides * guide_alpha);

    // Subtle inner rim separator between field and hue ring.
    let inner_rim = 1.0 - smoothstep(ring_w * 0.5, ring_w * 1.6, abs(r - ring_inner));
    rgb = lerp(rgb, guide_ink, inner_rim * (dark ? 0.18 : 0.14));

    // Crisp outer border stroke.
    let border_w = max(px * 1.25, 0.012);
    let outer_rim = smoothstep(1.0 - border_w * 2.0, 1.0 - border_w * 0.4, r);
    rgb = lerp(rgb, border.rgb, outer_rim * border.a);

    if (state.z > 0.5) {
        let luma = dot(rgb, float3(0.2126, 0.7152, 0.0722));
        rgb = lerp(rgb, float3(luma), 0.65);
    }

    return float4(rgb, outer_alpha);
}

#include "surface_entry.slang"
