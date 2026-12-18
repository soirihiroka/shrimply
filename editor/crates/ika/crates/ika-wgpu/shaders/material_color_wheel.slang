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
    // param(1): border / rim color (rgba)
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

    // Final Cut Pro style outer-rim halo: keep the center cleanly matched to the
    // card surface so fine adjustments stay crisp and luminous, fading color in near the rim.
    let edge = smoothstep(0.56, 1.0, r);
    let bloom = edge * edge * saturate((dark ? 0.92 : 0.86) + state.x * 0.04 + state.y * 0.04);
    var rgb = lerp(surface.rgb, hue, bloom);

    // Delicate faded center crosshair hairlines.
    let guide_ink = float3(dark ? 1.0 : 0.0);
    let line_w = max(px * 0.9, 0.007);
    let cx = 1.0 - smoothstep(line_w * 0.4, line_w * 1.5, abs(p.x));
    let cy = 1.0 - smoothstep(line_w * 0.4, line_w * 1.5, abs(p.y));
    let cross_fade = smoothstep(0.14, 0.34, r) * (1.0 - smoothstep(0.72, 0.94, r));
    rgb = lerp(rgb, guide_ink, max(cx, cy) * cross_fade * (dark ? 0.18 : 0.13));

    // Crisp outer rim stroke (transparent on Adwaita unless focused).
    let border_w = max(px * 1.25, 0.011);
    let rim = smoothstep(1.0 - border_w * 1.9, 1.0 - border_w * 0.35, r);
    rgb = lerp(rgb, border.rgb, rim * border.a);

    if (state.z > 0.5) {
        let luma = dot(rgb, float3(0.2126, 0.7152, 0.0722));
        rgb = lerp(rgb, float3(luma), 0.72);
    }

    return float4(rgb, outer_alpha);
}

#include "surface_entry.slang"
