import material_noise;
import scene_geometry;
#include "surface_parameters.slang"

// Wave geometry and fade windows follow Android 17 QPR2's patterned ripple:
// https://android.googlesource.com/platform/frameworks/base/+/008444ab4b0b846a884dcbe6de97d8d5cd4e7451/graphics/java/android/graphics/drawable/RippleShader.java
float soft_disk(float distance, float radius) {
    return radius > 0.0 ? 1.0 - smoothstep(0.5, 1.5, distance / radius) : 0.0;
}

float ripple_sparkle(float2 local, float2 uv, float elapsed_ms, float progress) {
    let cell = int2(floor(local / 2.1));
    let noise = noise_hash(cell, 0u) + noise_hash(cell, 1u) - 1.0;
    // Derive the shimmer from the authored phase for repeatable seeking and export.
    let phase = elapsed_ms / 214000.0;
    float flecks = 0.0;
    for (int band = 0; band < 4; ++band) {
        let index = float(band);
        let value = noise + sin(3.14159265359 * (phase + 0.35 * index));
        let lower = 0.1 * index;
        flecks += step(lower, value) - step(lower + 0.05, value);
    }
    let drift = float2(0.19, -0.13) * progress;
    let density = saturate(0.45 + 0.7 * gradient_noise(5.0 * uv + drift, 2u, true));
    return saturate(flecks) * density;
}

float4 material(SurfaceInput input) {
    let tint = param(0u);
    let settings = param(1u);
    let progress = saturate(settings.z);
    let grain = saturate(settings.w);
    let extent = input.bounds.zw - input.bounds.xy;
    let center = lerp(saturate(settings.xy), float2(0.5), saturate(2.0 * progress));
    let distance = length((input.uv - center) * extent);
    let max_radius = 2.3 * length(0.5 * extent);
    let radius = max_radius * progress;
    let enter = saturate(progress / 0.13);
    let wave_fade = min(enter, saturate((1.0 - progress) / 0.6));
    let wave = soft_disk(distance, radius) * wave_fade;

    let sparkle_fade = min(enter, saturate((0.5 - progress) / 0.1));
    let effect_alpha = 141.0 / 255.0;
    float sparkle = 0.0;
    if (grain > 0.0 && sparkle_fade > 0.0) {
        let width = 0.05 * max_radius;
        let ring = saturate(soft_disk(distance, radius + width) - soft_disk(distance, radius - width));
        if (ring > 0.0) {
            let local = input.local - input.bounds.xy;
            let flecks = ripple_sparkle(local, input.uv, param(2u).x, progress);
            sparkle = grain * effect_alpha * sparkle_fade * ring * flecks;
        }
    }

    // Mix in premultiplied form, then return straight alpha to the surface pass.
    let wave_color = float4(tint.rgb * wave, wave);
    let color = lerp(wave_color, float4(effect_alpha), sparkle);
    return float4(color.rgb / max(color.a, 1e-6), color.a * tint.a);
}

#include "surface_entry.slang"
