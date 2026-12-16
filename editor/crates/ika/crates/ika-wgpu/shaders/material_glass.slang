import scene_geometry;
import material_support;
#include "surface_parameters.slang"

static const float3 REC709_LUMA = float3(0.2126, 0.7152, 0.0722);

// Exact analytic outward 2D unit normal of a rounded / continuous (L4) rectangle
// in local coordinates, avoiding 2x2 quad quantization from ddx(edge)/ddy(edge).
float2 analytic_box_normal(float2 p, float2 half_size, float radius, bool continuous) {
    let r = min(radius, min(half_size.x, half_size.y));
    let inner = max(half_size - r, float2(0.0));
    let q = abs(p) - inner;
    float2 dir;
    if (q.x > 0.0 || q.y > 0.0) {
        let out_v = max(q, float2(0.0));
        let grad = continuous ? (out_v * out_v * out_v) : out_v;
        dir = grad / max(length(grad), 1e-6);
    } else if (q.x > q.y) {
        dir = float2(1.0, 0.0);
    } else {
        dir = float2(0.0, 1.0);
    }
    return dir * float2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
}

// 2D Snell refraction helper along the radial/height cross-section plane:
// incoming ray (vx, vz) hitting interface normal (nx, nz) with ratio eta = n1 / n2.
float2 refract_plane(float2 v, float2 n, float eta) {
    let cosi = -dot(v, n);
    let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
    if (k <= 1e-5) {
        // Grazing total internal reflection: clamp to maximum shallow exit ray.
        return normalize(float2(v.x < 0.0 ? -0.96 : 0.96, -0.28));
    }
    return eta * v + (eta * cosi - sqrt(k)) * n;
}

// Two-surface 3D glass pill ray-trace for a single wavelength (IOR = n):
// 1. Entry (air -> glass, eta = 1/n) at the curved top superellipse surface N = (nx, nz),
//    propagating through local pill thickness `z_local`.
// 2. Exit  (glass -> air, eta = n) at the bottom surface, propagating across `air_gap`.
// Returns normalized inward radial displacement (positive = toward center, along -normal2d).
float pill_two_surface_shift(float nx, float nz, float z_local, float air_gap, float n) {
    let r1 = refract_plane(float2(0.0, -1.0), float2(nx, nz), 1.0 / n);
    let d1 = (-r1.x / max(-r1.y, 0.15)) * z_local;
    let r2 = refract_plane(r1, float2(0.0, 1.0), n);
    let d2 = (-r2.x / max(-r2.y, 0.22)) * air_gap;
    return clamp(d1 + d2, 0.0, 1.15);
}

// Recombine straight color channels with the center sample's coverage.
float4 dispersed_backdrop(float2 red, float2 green, float2 blue) {
    let r = frosted_backdrop(red);
    let g = frosted_backdrop(green);
    let b = frosted_backdrop(blue);
    let rgb = float3(
        r.r / max(r.a, 1e-5),
        g.g / max(g.a, 1e-5),
        b.b / max(b.a, 1e-5),
    );
    return float4(rgb * g.a, g.a);
}

// Sample the backdrop through the 3D pill with separate physical Cauchy IORs
// for Red (1.48), Green (1.52), and Blue (1.56).
float4 sample_pill_dispersed(
    float2 pixel,
    float2 normal,
    float nx,
    float nz,
    float z_local,
    float air_gap,
    float scale_px,
    float sign_dir,
    float chroma_gain,
) {
    let g_shift = pill_two_surface_shift(nx, nz, z_local, air_gap, 1.52);
    if (chroma_gain <= 0.001) {
        return frosted_backdrop(pixel - normal * (sign_dir * scale_px * g_shift));
    }
    let r_raw = pill_two_surface_shift(nx, nz, z_local, air_gap, 1.48);
    let b_raw = pill_two_surface_shift(nx, nz, z_local, air_gap, 1.56);
    let r_shift = clamp(g_shift + (r_raw - g_shift) * chroma_gain, 0.0, 1.15);
    let b_shift = clamp(g_shift + (b_raw - g_shift) * chroma_gain, 0.0, 1.15);
    let delta = normal * (sign_dir * scale_px);
    return dispersed_backdrop(pixel - delta * r_shift, pixel - delta * g_shift, pixel - delta * b_shift);
}

// Circular section of the bevel. The tangent reaches zero at its inner edge.
float glass_falloff(float inset, float height, bool round_arc = false) {
    let h = max(height, 1e-5);
    let t = round_arc ? half_value(saturate(half_value(inset) * half_value(1.0 / h))) : saturate(inset / h);
    let arc = round_arc ? half_value(t * half_value(2.0 - t)) : t * (2.0 - t);
    let root = sqrt(arc);
    return 1.0 - (round_arc ? half_value(root) : root);
}

// The key and fill face opposite directions along the vertical axis.
// The normal turns the reflection around each corner. The narrow crest
// and its diffuse roll-off share the same angular response.
float3 glass_light(float3 color, float vertical, float inset, float appearance, bool prominent) {
    // SDR angular cutoffs for 75° and 106° spreads.
    let cutoff = appearance < 0.0 ? 0.258819 : -0.275637;
    let angular = saturate((vertical - cutoff) / (1.0 - cutoff)) * smoothstep(0.0, 0.5, vertical);
    let bias = -0.25;
    let gain = angular / (1.0 + bias * (1.0 - angular));
    let crest = saturate(1.25 - inset);
    let reflection = 0.13 * crest + 0.077 * exp(-inset * 0.56);
    let headroom = saturate(5.0 * (1.0 - color));
    if (prominent) {
        // Fit the reflected color against the tinted face, before the press
        // filters. Saturated channels can exceed SDR until compositing.
        let response = 1.15 + 1.37 * color - 2.05 * dot(color, REC709_LUMA);
        return color + response * headroom * gain * reflection;
    }
    let tint = saturate(0.28 + 3.5 * color);
    return min(float3(1.0), color + tint * headroom * gain * reflection);
}

// The inner shadow is a four-point ring with a five-point Gaussian blur.
float ring_transmission(float shifted_edge) {
    let shadow = ring_coverage(shifted_edge, 4.0, 5.0);
    return 1.0 - 0.06 * shadow;
}

// The neutral face leaves more headroom for reflections on dark colors.
// The same two vertical lights illuminate both the crest and its roll-off.
float3 surface_light(float3 color, float vertical, float inset, float chroma = 0.0) {
    let gain = vertical / (1.0 + 10.0 * (1.0 - vertical));
    let crest = 0.65 * saturate(1.25 - inset) + 0.4 * exp(-inset * 0.56);
    let response = 0.225 - 0.14 * color + chroma * (color - dot(color, REC709_LUMA));
    return saturate(color + response * gain * crest);
}

// Blur radii below two texels interpolate from the focused base level.
float glass_lod(float radius) {
    return log2(max(radius, 1.0 + 0.5 * radius));
}

float4 glass_sample(float2 pixel, float lod) {
    if (surface.viewport.w == 0.0) return backdrop(pixel);
    let uv = pixel * 0.5 / float2(texture_size(ika_surface_layer));
    return ika_surface_layer.SampleLevel(image_sampler, uv, lod);
}

// Lighten/darken in straight color before applying the user-selected
// frosting. The outside ray crosses the rim after both operations.
float4 glass_fill(float4 ray, float2 pixel, float2 outside, float scale, float lip, bool dark, float frost) {
    let lod = glass_lod(6.4 * scale);
    let offset = 0.5 * lod;
    let diffuse = 0.5 * (glass_sample(pixel + offset, lod) + glass_sample(pixel - offset, lod));
    let color = ray.rgb / max(ray.a, 1e-5);
    let fill = diffuse.rgb / max(diffuse.a, 1e-5);
    let opacity = min(0.9, 0.675 + 0.45 * frost);
    let blend = lerp(color, dark ? min(color, fill) : max(color, fill), opacity * diffuse.a);
    let alpha = lerp(ray.a, diffuse.a, frost);
    let filled = float4(lerp(blend * ray.a, diffuse.rgb, frost), alpha);
    return lip > 0.0 ? lerp(filled, glass_sample(outside, glass_lod(4.0 * scale)), lip * 0.60009765625) : filled;
}

float3 glass_compress(float3 rgb, float ceiling, out float luma) {
    luma = dot(rgb, REC709_LUMA);
    let compression = saturate(luma * (1.0 - ceiling));
    return (1.0 - compression) * (rgb + 0.3 * compression * (rgb - luma));
}

float3 frosted_face(float4 sample, bool dark, float frost, float ceiling, bool alert, out float luma) {
    let color = glass_compress(sample.rgb / max(sample.a, 1e-5), ceiling, luma);
    // Clear SDR face_cm from the Metal glass background pass. The native
    // fill color and opacity change slope halfway through the range.
    let rgba = float4(color, 1.0);
    let clear = dark ? float3(
        dot(rgba, float4(1.2363281, -0.2145996, -0.0215607, 0.125)),
        dot(rgba, float4(-0.0637817, 1.0859375, -0.0216827, 0.125)),
        dot(rgba, float4(-0.0638428, -0.2144775, 1.2783203, 0.125))
    ) : float3(
        dot(rgba, float4(1.0791016, -0.4077148, -0.0410767, 0.3999023)),
        dot(rgba, float4(-0.1211548, 0.7924805, -0.0411682, 0.3999023)),
        dot(rgba, float4(-0.1212158, -0.4077148, 1.1591797, 0.3999023))
    );
    // The alert uses the same chroma transform. The clear white
    // point drops from 1.03 to 0.96, or black from 0.125 to 0.08.
    let y = dot(color, REC709_LUMA);
    let face = alert ? clear - (dark ? 0.045 * (1.0 - y) : 0.07 * y) : clear;
    let high = max(0.0, frost - 0.5);
    let amount = dark ? high : 0.4 * frost + 0.2 * high;
    return lerp(face, float3(dark ? 0.25 * high : 1.0), amount);
}

float3 glass_rim(float3 background, float vertical, bool dark, float luma) {
    let end_shade = 0.71 - 0.46 * background + (dark ? 0.29 : 0.0) * saturate(2.0 * luma - 1.0);
    return lerp(end_shade, dark ? float3(0.0) : 0.23 - 0.15 * background, vertical);
}

// Toolbar glass combines the focused ray with a diffuse fill. Filtering
// both rays through the blur texture erases detail behind the glass.
float4 interactive_glass(SurfaceInput input, float2 p, float2 half_size, float4 tint) {
    let height = min(half_size.x, half_size.y);
    let sdf = glass_profile(p, half_size, height, true);
    let aa = max(fwidth(sdf.z), 1e-5);
    let coverage = saturate(0.5 - sdf.z / aa);
    if (param(3u).x == 0.0) {
        let options = param(1u);
        // The two vibrant filters see the complete button, including its ink.
        let source = backdrop(input.pixel);
        let base = source.rgb / max(source.a, 1e-5);
        let glow = 0.75 * options.x;
        // Metal's captured half uniforms expanded to float, so backends
        // without shader-f16 get the same per-channel color transforms.
        let area = float3x3(
               1.1572266,   -0.1430664, -0.0143966675,
            -0.042510986,    1.0566406, -0.014503479,
             -0.04260254,  -0.14294434,    1.1855469);
        let spot = options.z > 0.0
            ? float3x3(
                   5.5742188,   -1.4306641,  -0.14404297,
                 -0.42529297,    4.5703125,  -0.14440918,
                  -0.4255371,   -1.4296875,    5.8554688)
            : float3x3(
                   2.3222656,   -0.5961914,  -0.05999756,
                 -0.17712402,    1.9042969, -0.060180664,
                 -0.17736816,   -0.5957031,    2.4394531);
        let broad = lerp(base, mul(area, base) + 0.049987793, glow);
        let local = max(0.0, mul(spot, broad));
        // LittleGlow is a white disk with a shadow sigma equal to its
        // radius (3/4 of the control height). Integrate the Gaussian over
        // that disk, with coefficients P(k + 1, 1/2) / k! for k = 0..5.
        let r = (p - param(2u).yz) / max(1.5 * height * options.y, 1e-5);
        let z = 0.5 * dot(r, r);
        let falloff = exp(-z) * (0.39346934 + z * (0.09020401 + z * (0.007193839
            + z * (0.000291937 + z * (7.171485e-6 + z * 1.180411e-7)))));
        let lit = saturate(lerp(broad, local, glow * 0.35 * falloff));
        return float4(lerp(base, lit, coverage), source.a);
    }

    let gradient = float2(dot(sdf.xy, ddx(input.local)), dot(sdf.xy, ddy(input.local)));
    let normal = gradient / max(length(gradient), 1e-5);
    let pixel = max(length(ddx(input.local)), 1e-5);
    let inset = max(0.0, -sdf.z);
    let radius = param(1u).z;
    let bend = radius * glass_falloff(inset, 0.5 * radius);
    let lip = saturate(1.0 - inset);
    let inner = glass_sample(input.pixel - normal * (bend / pixel), 0.0);
    let outside = input.pixel + normal * (16.0 * glass_falloff(inset, 16.0) / pixel);
    let dark = param(3u).x < 0.0;
    let frost = param(1u).x;
    let sample = glass_fill(inner, input.pixel, outside, 1.0 / pixel, lip, dark, frost);
    float luma;
    float3 body = frosted_face(sample, dark, frost, dark ? 0.60 : 0.94, false, luma);
    let prominent = tint.a > 0.75;
    let vertical = abs(normal.y);
    float3 contour = 0.0;
    if (prominent) {
        // Native vibrant color matrices cross the accent at L = 0.15
        // in dark appearance and at L = 1 in light appearance.
        let value = dot(saturate(body), REC709_LUMA);
        let slope = dark ? (0.1225 - 0.145 * tint.rgb) / 0.6
                         : min(tint.rgb, 0.06 + 0.28 * tint.rgb) / 0.85;
        body = tint.rgb + slope * (value - (dark ? 0.15 : 1.0));
        // In light appearance the outer stroke also receives the accent.
        contour = saturate(tint.rgb - slope * lerp(0.75, 0.6, vertical));
    }
    let offset = p - float2(0.0, 8.0);
    let shifted = glass_profile(offset, half_size, height, true);
    let lit = (prominent ? glass_light(body, vertical, inset, param(3u).x, true)
                          : surface_light(body * ring_transmission(shifted.z), vertical, inset)) + param(1u).w;
    let result = saturate(lit);
    // Integrate the outside contour separately from the face. It darkens
    // the unfiltered backdrop most at the two ends, tapering into the crest.
    let ring = saturate(0.5 - (sdf.z - 0.5) / aa) - coverage;
    let original = backdrop(input.pixel);
    let background = original.rgb / max(original.a, 1e-5);
    let shade = glass_rim(background, vertical, dark, luma);
    let alpha = sample.a + tint.a * (1.0 - sample.a);
    let stroke = prominent && !dark ? float4(contour, 1.0)
                                    : original - float4(original.rgb * shade, 0.0);
    let mixed = lerp(original, float4(result * alpha, alpha), coverage) + (stroke - original) * ring;
    return float4(mixed.rgb / max(mixed.a, 1e-5), mixed.a);
}

// Evaluate the background displacement before sampling the spectrum.
// The switch prewarps the track, while the slider has a flat center.
struct HandleLens {
    float2 extent;
    float rim;
    float radius;
    float refraction;
    float2 dx;
    float2 dy;
};

// The shadow is the difference between two integrated contours.
float handle_penumbra(float z) {
    let t = clamp(z * 0.707032, -2.0, 2.0);
    let t2 = t * t;
    return (((0.00295448 * t2 - 0.0344543) * t2 + 0.168213) * t2 - 0.560546) * t + 0.5;
}

float handle_shadow(HandleLens lens, float2 p) {
    let point = max(param(3u).x, 1e-5);
    let shifted = capsule_edge(p - float2(0.0, 8.0 * point), lens.extent - lens.rim) / point;
    let shadow = handle_penumbra(shifted / 3.0) - handle_penumbra((shifted + 4.0) / 3.0);
    return 1.0 - param(3u).y * saturate(shadow);
}

float2 handle_normal(HandleLens lens, float2 p) {
    let n = analytic_box_normal(p, lens.extent, lens.radius + lens.rim, false);
    return float2(dot(n, lens.dx), dot(n, lens.dy));
}

// Sample displacement and refraction on their own pixel grids. Combining
// the two offsets before filtering loses detail across sharp color changes.
float handle_tap(HandleLens lens, float2 offset, int index, out float2 delta, out float2 local) {
    delta = floor(offset) + float2(index & 1, index >> 1);
    local = lens.dx * delta.x + lens.dy * delta.y;
    let weight = 1.0 - abs(offset - delta);
    return weight.x * weight.y;
}

// The displacement and spectral passes rasterize just the inner face.
// Their texture coordinates have opposite vertical orientation to the canvas.
bool handle_contains(HandleLens lens, float2 p) {
    let e = lens.extent - lens.rim;
    return p.x >= -e.x && p.x < e.x && p.y > -e.y && p.y <= e.y;
}

float4 handle_warp(HandleLens lens, float2 pixel, float2 p) {
    let d = -capsule_edge(p, lens.extent - lens.rim);
    if (d < 0.0) return frosted_backdrop(pixel);
    let grad = handle_normal(lens, p);
    let warp = 0.5 * lens.radius * glass_falloff(d, 2.0 * lens.radius);
    return frosted_backdrop(pixel + grad * (warp / max(dot(grad, grad), 1e-10)));
}

float4 handle_ray(HandleLens lens, float2 pixel, float2 p, float2 grad, float d, float aa) {
    let toggle = lens.refraction < 0.0;
    let unit = max(length(grad), 1e-5);
    let inner = saturate(0.5 + d / aa);
    let outer = saturate(0.5 + (d + lens.rim) / aa);
    float4 source = frosted_backdrop(pixel);
    if (inner > 0.0) {
        let height = toggle ? 0.2 * lens.radius : 0.36 * (param(1u).z > 0.0 ? param(1u).z : lens.radius);
        // Match the half-precision significand at each step of the slider arc.
        let bend = abs(lens.refraction) * glass_falloff(d, height, !toggle);
        let offset = -grad * (bend / unit);
        if (inner < 1.0 && (toggle || d < 0.0) && handle_contains(lens, p)) {
            let falloff = toggle ? glass_falloff(d, 2.0 * lens.radius) : 1.0 - inner;
            let warp = 0.5 * lens.radius * falloff;
            source = lerp(source, frosted_backdrop(pixel + grad * (warp / (unit * unit))), inner);
        }
        float4 ray;
        if (!toggle) {
            ray = bend == 0.0 ? source : frosted_backdrop(pixel + offset);
            let face = ray.rgb / max(ray.a, 1e-5);
            // Half-precision face color matrix from the slider background pass.
            ray.rgb = (float3(dot(face, float3(0.978515625, -0.07159424, -0.007144928)),
                              dot(face, float3(-0.021255493, 0.92871094, -0.0072402954)),
                              dot(face, float3(-0.021316528, -0.07147217, 0.99267578))) + 0.099975586) * ray.a;
        } else if (bend == 0.0) {
            ray = handle_warp(lens, pixel, p);
        } else {
            ray = 0.0;
            [loop] for (int i = 0; i < 4; ++i) {
                float2 delta, local;
                let weight = handle_tap(lens, offset, i, delta, local);
                if (weight > 0.0) ray += weight * handle_warp(lens, pixel + delta, p + local);
            }
        }
        source = lerp(source, ray, inner);
    }
    // The background pass stores the mixed face in half precision.
    // Defer output rounding until the rim lighting is applied.
    source.rgb = half_channels(source.rgb) * handle_shadow(lens, p);
    // Two opposed horizontal lights share a flat plateau near the crest.
    let bias = (0.300048828125 / 1.5) * max(1.0, 0.5 + abs(grad.x) / unit);
    source.rgb *= 1.0 - bias * outer * (1.0 - inner) * (3.0 - 2.0 * source.rgb / max(source.a, 1e-5));
    return source;
}

// Seven taps form three overlapping triangular filters with unit weight
// per channel. The foreground rotates the ray in texture coordinates.
float4 handle_sample(HandleLens lens, float2 pixel, float2 p, float2 axis, float4 center, float opacity) {
    float3 sum = float3(0.0);
    float4 total = float4(0.0);
    float3 coverage = float3(0.0);
    [loop] for (int i = -3; i <= 3; ++i) {
        let t = float(i) / 3.0;
        float4 tap = center;
        if (i != 0) {
            let offset = -axis * t;
            tap = 0.0;
            [loop] for (int j = 0; j < 4; ++j) {
                float2 delta, local;
                let weight = handle_tap(lens, offset, j, delta, local);
                if (weight == 0.0) continue;
                if (all(delta == 0.0)) {
                    tap += weight * center;
                    continue;
                }
                let q = p + local;
                let d = -capsule_edge(q, lens.extent - lens.rim);
                let grad = handle_normal(lens, q);
                tap += weight * handle_ray(lens, pixel + delta, q, grad, d, max(abs(grad.x) + abs(grad.y), 1e-4));
            }
        }
        let weights = float3(max(t, 0.0) * 0.5, (1.0 - abs(t)) / 3.0, max(-t, 0.0) * 0.5);
        sum += weights * tap.rgb;
        coverage += weights * tap.a;
        total += tap;
    }
    // A spectral band can land entirely outside a translucent layer.
    // Use the surviving color rather than introducing a black fringe.
    let mean = total.rgb / max(total.a, 1e-5);
    let rgb = select(coverage > 0.0, sum / max(coverage, float3(1e-5)), mean);
    return lerp(center, float4(rgb, 1.0) * (total.a / 7.0), opacity);
}

// The one-point contour surrounds the refractive face. The switch
// compresses the track before refraction, the slider has a flat center.
float4 lifted_handle(SurfaceInput input, float2 p, float2 extent, float4 tint, float4 flags) {
    let point = max(param(3u).x, 1e-5);
    let rim = min(point, min(extent.x, extent.y)) * flags.z;
    let radius = max(min(extent.x, extent.y) - rim, 1e-5);
    let refraction = clamp(param(1u).y, -128.0, 128.0);

    let inside = -capsule_edge(p, extent - rim);
    let d = max(0.0, inside);
    let aa = max(fwidth(inside), 1e-4);
    let inner = saturate(0.5 + inside / aa);
    let outer = saturate(0.5 + (inside + rim) / aa);
    let n = analytic_box_normal(p, extent, radius + rim, false);
    let dx = ddx(input.local);
    let dy = ddy(input.local);
    let derivative = float2(dot(n, dx), dot(n, dy));
    HandleLens lens_info = {extent, rim, radius, refraction, dx, dy};
    let center = handle_ray(lens_info, input.pixel, p, derivative, inside, aa);
    float4 sample = center;
    let opacity = saturate(1.0 - d / (0.4 * radius));
    if (flags.y > 0.0 && opacity > 0.0 && inner > 0.0 && handle_contains(lens_info, p)) {
        // The aspect ratio of the 64 px tiles scales the two reflected
        // components. Use the inverse transform, independent of the normal.
        let scale = sqrt(dx.yx * dx.yx + dy.yx * dy.yx) / max(abs(dx.x * dy.y - dx.y * dy.x), 1e-8);
        let half_px = (extent - rim) * scale;
        // The inferred guard grows with a fractional face boundary.
        let guard = (2.5 + abs(half_px - round(half_px))) * point * scale;
        let tiles = max(ceil(round(2.0 * (half_px + guard)) / 64.0), float2(1.0));
        let normal = derivative / max(length(derivative), 1e-5);
        let axis = float2(0.965926 * normal.y - 0.258819 * normal.x,
                          0.965926 * normal.x + 0.258819 * normal.y);
        let delta = axis * (tiles / tiles.yx) * (flags.y * radius * scale);
        sample = handle_sample(lens_info, input.pixel, p, delta, sample, opacity * inner);
    }
    float3 face = sample.rgb / max(sample.a, 1e-5);
    // Captured key and fill lights share a vertical axis, with separate
    // angular spreads for the narrow crest and its diffuse roll-off.
    let v = abs(n.y);
    let crest = saturate((v - 0.173706) / 0.826294) * saturate(0.5 + (point - d) / aa)
                * (d < point ? 1.0 - 0.75 * d / point : 0.0) * inner;
    let diffuse = saturate((v - 0.615723) / 0.384277) * saturate(1.0 - d / (8.0 * point)) * inner;
    let light = crest + diffuse / (1.0 + 11.33594 * (1.0 - diffuse));
    face = lerp(face, saturate(1.17647 * face - 0.2647 * dot(face, REC709_LUMA) + 0.1471), light);

    let original = backdrop(input.pixel);
    float4 lens = float4(face * sample.a, sample.a);
    if (flags.x > 1.5) lens += float4(tint.rgb, 1.0) * (1.0 - lens.a) * outer;
    let resting = lerp(original, float4(tint.rgb, 1.0), tint.a * outer);
    let result = lerp(resting, lens, flags.z);
    return float4(result.rgb / max(result.a, 1e-5), result.a);
}

// A broad ray gathers color from beyond the silhouette. The native
// contribution falls off with the fourth power of face luminance.
float3 glass_bleed(float3 face, float2 pixel, float2 normal, float inset, float reach, float magnitude, bool dark, bool sidebar) {
    let at = pixel + normal * (reach * glass_falloff(inset, reach) / magnitude);
    let bleed = glass_sample(at, glass_lod(0.4 * reach / magnitude));
    let rgb = bleed.rgb / max(bleed.a, 1e-5);
    let y = dot(rgb, REC709_LUMA);
    let tint = sidebar
        ? 1.5 * rgb + (dark ? 0.1 - 1.1 * y : 0.75 - 1.35 * y)
        : dark ? rgb - 0.625 * y + 0.125 : 1.2 * rgb - 1.1 * y + 0.9;
    let value = saturate(dot(face, REC709_LUMA));
    let weight = dark ? 1.0 - value : value;
    let opacity = sidebar ? (dark ? 0.7998047 : 0.5) : (dark ? 0.34155273 : 0.21350098);
    // A bounded sidebar pyramid is cleared outside its capture footprint.
    // Normalise those taps, which encode coverage rather than translucency.
    let alpha = sidebar ? float(bleed.a > 0.0) : bleed.a;
    return lerp(face, tint, opacity * pow(weight, 4.0) * alpha);
}

// In motion the three dimmer layers share a half-float transparency
// group. Once settled, each pass writes directly to the UNORM8 window.
float4 scrim_layer(float4 dst, float4 ink, bool grouped) {
    let alpha = floor(ink.a * 255.0 + 0.5) / 255.0;
    if (alpha <= 0.0) return dst;
    if (grouped) {
        let src = half_rgba(float4(ink.rgb, alpha));
        return half_rgba(float4(half_channels(src.rgb * src.a), src.a)
                       + dst * half_value(1.0 - src.a));
    }
    let rgb = half_channels(ink.rgb * alpha + half_channels(dst.rgb) * half_value(1.0 - alpha));
    return round(float4(rgb, alpha + dst.a * (1.0 - alpha)) * 255.0) / 255.0;
}

float4 material(SurfaceInput input) {
    let tint = clamp(param(0u), float4(0.), float4(1.));
    let options = param(1u);
    let blur = clamp(options.x, 0.0, 128.0);
    let refraction = clamp(options.y, -128.0, 128.0);
    let abs_refraction = abs(refraction);
    let size = input.bounds.zw - input.bounds.xy;
    let flags = param(2u);
    let strength = saturate(flags.z);
    // Positive for the top edge, negative for the bottom. Fixed bars stay
    // frosted all the way to the divider.
    if (abs(flags.w) > 0.5) {
        let h = max(size.y, 1e-5);
        let raw_t = flags.w > 0.0
            ? (input.bounds.w - input.local.y) / h
            : (input.local.y - input.bounds.y) / h;
        let t = saturate(raw_t);
        // Soft pockets already vary sigma in both Gaussian passes. The
        // separate background replay starts half a point inside the mask.
        let soft = flags.y > 0.0;
        let hard = abs(flags.w) > 1.5;
        let blur_fade = hard ? strength : soft ? 1.0 : smoothstep(0.0, 0.78, t) * strength;
        let veil_fade = hard ? strength
            : (soft ? saturate((t * h - 0.5) / flags.y) : smoothstep(0.0, 1.0, t)) * strength;
        let sharp = backdrop(input.pixel);
        let blurred = blur > 0.0 ? frosted_backdrop(input.pixel) : sharp;
        let mixed = lerp(sharp, blurred, blur_fade);
        let veil_a = tint.a * veil_fade;
        let result = float4(tint.rgb * veil_a, veil_a) + mixed * (1.0 - veil_a);
        return float4(result.rgb / max(result.a, 1e-5), result.a);
    }

    if (flags.x == 5.0) {
        let original = backdrop(input.pixel);
        let grouped = flags.y < 1.0;
        let base = scrim_layer(grouped ? float4(0.0) : original, tint, grouped);
        let adapted = scrim_layer(base, options, grouped);
        float4 dimmed = scrim_layer(adapted, param(3u), grouped);
        if (grouped) {
            let opacity = half_value(round(flags.y * 255.0) / 255.0);
            let src = half_rgba(dimmed * opacity);
            dimmed = half_rgba(src + half_rgba(original) * half_value(1.0 - src.a));
        }
        return float4(dimmed.rgb / max(dimmed.a, 1e-5), dimmed.a);
    }

    let half_size = 0.5 * size;
    let p = input.local - 0.5 * (input.bounds.xy + input.bounds.zw);

    if (flags.x < 0.0) {
        let padding = -flags.x;
        return interactive_glass(input, p, half_size - padding, tint);
    }

    let continuous = options.w > 0.5;
    let menu = flags.x == 3.0;
    let alert = flags.x == 4.0;
    if (flags.x > 0.5 && flags.x < 2.5) return lifted_handle(input, p, half_size - param(3u).z, tint, flags);
    let pointer = param(3u).zw;
    float4 bounds = input.bounds;
    if (menu || alert) bounds += float4(flags.z, flags.z, -flags.z, -flags.z);
    bounds.y -= min(pointer.y, 0.0);
    bounds.w -= max(pointer.y, 0.0);
    let extent = 0.5 * (bounds.zw - bounds.xy);
    let half_extent = min(extent.x, extent.y);
    let shape = menu || alert || pointer.y != 0.0
        ? popover_edge(input.local, bounds, options.z, pointer)
        : float3(0.0, 0.0, box_edge(input.local, bounds, options.z, continuous));
    let edge = shape.z;
    let local_n = any(shape.xy != 0.0) ? shape.xy : analytic_box_normal(
        input.local - (bounds.xy + extent), extent, options.z, continuous);
    let derivative = float2(dot(local_n, ddx(input.local)), dot(local_n, ddy(input.local)));
    let magnitude = max(length(derivative), 1e-5);
    let normal = derivative / magnitude;
    let inset = max(-edge, 0.0);
    let pixels_inside = inset / magnitude;
    let sidebar = flags.x == 6.0;
    if (menu || alert || sidebar) {
        let dark = sidebar ? flags.y > 0.5 : param(3u).x < 0.0;
        let frost = sidebar ? options.y : param(3u).y;
        let radius = min(half_extent, 60.0);
        let inner = radius * glass_falloff(inset, min(0.5 * radius, 20.0));
        let outer = 0.5 * radius * glass_falloff(inset, 0.4 * radius);
        let inside = input.pixel - normal * (inner / magnitude);
        let outside = input.pixel + normal * (outer / magnitude);
        let active = !alert || flags.y > 0.5;
        // The split-view filter has no outer reflection overlay. Its inner
        // ray still moves the focus across the last 20pt of the pane.
        let lip = active && !sidebar ? saturate(1.0 - inset) : 0.0;
        let depth = saturate((inset + inner - 1.0) / max((sidebar ? half_extent : radius) - 1.0, 1.0));
        let focus = sidebar ? lerp(0.4, 0.8, depth)
                  : alert ? 0.64160156 : lerp(0.17077637, 0.34155273, depth);
        let focused = glass_sample(inside, glass_lod(4.0 * focus / magnitude));
        let sample = glass_fill(focused, input.pixel, outside, 1.0 / magnitude, lip, dark, frost);
        if (sidebar) {
            let rgb = sample.rgb + tint.rgb * (1.0 - sample.a);
            float luma;
            let color = glass_compress(rgb, dark ? 1.0 : 0.85, luma);
            let y = dot(color, REC709_LUMA);
            let face = dark ? 0.6 * color - 0.2 * y + 0.1
                            : 0.96 * color - 0.456 * y + 0.52;
            let lit = saturate(glass_bleed(face, input.pixel, normal, inset, options.x, magnitude, dark, true));
            // The neutral window's color-blend layer attenuates chroma.
            return float4(half_channels(lerp(lit, float3(dot(lit, REC709_LUMA)), dark ? 0.10 : 0.05)), 1.0);
        }
        let ceiling = dark ? max(0.35, 0.45 - 0.2 * frost) : 0.94;
        float luma;
        let face = frosted_face(sample, dark, frost, ceiling, alert, luma);
        let aa = max(fwidth(edge), 1e-5);
        let cover = saturate(0.5 - edge / aa);
        let outer_cover = saturate(0.5 - (edge - 0.5) / aa);
        let original = backdrop(input.pixel);
        let bg = original.rgb / max(original.a, 1e-5);
        let shifted = popover_edge(input.local - float2(0.0, 8.0), bounds, options.z, pointer).z;
        // Active alerts share the menu's narrow outer ray. The reflection
        // retains more of its chroma, even over a bright background.
        if (alert) {
            // The window composite changes luminance and chroma again
            // after filtering. Fit against complete SwiftUI window captures.
            let y = dot(face, REC709_LUMA);
            let composite = dark ? 0.93 * face + 0.0425
                                 : 1.06 * y + 0.915 * (face - y);
            let vertical = abs(normal.y);
            // The alert resigns key status at the start of dismissal.
            // Its filtered backdrop remains, without the active lighting.
            let body = lerp(tint.rgb, active ? composite : face, sample.a);
            let lit = active ? surface_light(body * ring_transmission(shifted), vertical, inset, 0.4) : body;
            let stroke = original * float4(1.0 - glass_rim(bg, vertical, dark, luma), 1.0);
            let mixed = lerp(original, stroke, outer_cover) + cover * (float4(lit, 1.0) - stroke);
            return float4(mixed.rgb / max(mixed.a, 1e-5), mixed.a);
        }
        let color = lerp(tint.rgb, glass_bleed(face, input.pixel, normal, inset, 0.7 * radius, magnitude, dark, false), sample.a);
        let lit = surface_light(color * ring_transmission(shifted), abs(normal.y), inset);
        let spread = dark ? 0.258789 : -0.275637;
        let key = saturate((abs(normal.x) - spread) / (1.0 - spread));
        let gain = key / (1.0 + 0.5 * (1.0 - key));
        let film = lerp(bg, min(bg, frosted_face(original, dark, frost, ceiling, false, luma)), gain);
        let stroke = film * (1.0 - 0.25 * gain * (3.0 - 2.0 * film));
        // The separate popup is masked after filtering the parent snapshot.
        let ink = lerp(stroke, lit, cover / max(outer_cover, 1e-5));
        let result = lerp(original, float4(ink, 1.0), flags.y > 0.0 ? 1.0 : outer_cover);
        return float4(result.rgb / max(result.a, 1e-5), result.a);
    }
    // Both a regular glass surface and a floating action pick up color
    // beyond the silhouette. The first point looks outward, then the
    // shoulder bends inward. Blur support extends past both sample sites.
    let action = param(3u).x;
    float4 sample_color;
    float nz;
    if (action != 0.0) {
        let inner = min(half_extent, 60.0);
        let height = min(0.5 * inner, 20.0);
        let inward = min(inner / magnitude, abs_refraction) * glass_falloff(inset, height);
        let face = frosted_backdrop(input.pixel - normal * inward);
        let outer = min(max(16.0, 0.5 * inner) / magnitude, abs_refraction);
        let outward = outer * glass_falloff(inset, 16.0);
        let lip = saturate(1.0 - inset);
        let edge_mix = 0.60 * lip;
        let refracted = edge_mix > 0.0
            ? lerp(face, frosted_backdrop(input.pixel + normal * outward), edge_mix)
            : face;
        // Regular glass combines the refracted image with a diffuse
        // fill. Keep the same blur footprint across different radii.
        let fill_shift = min(10.0 / magnitude, abs_refraction) * exp(-inset * 0.075);
        let fill = frosted_backdrop(input.pixel - normal * fill_shift);
        sample_color = lerp(refracted, fill, 0.75 * (1.0 - lip));
        nz = 1.0 - lip;
    } else {
        // 3D superellipse pill profile z(u) = (1 - u^p)^(1/p):
        // - Flat, distortion-free 1:1 optical center
        // - Smoothly curving 3D rounded shoulders with true analytic slope dz/du
        let bevel_w = min(0.72 * half_extent, max(options.z * 0.92, 14.0));
        let u = clamp(1.0 - inset / max(bevel_w, 1e-5), 0.0, 0.985);
        let p_exp = 3.2;
        let u_pow = pow(max(u, 1e-4), p_exp);
        let z_norm = pow(max(1.0 - u_pow, 1e-4), 1.0 / p_exp);
        // Analytic surface slope |dz/du| = u^(p-1) * (1 - u^p)^(1/p - 1)
        let slope_mag = pow(max(u, 1e-4), p_exp - 1.0) * pow(max(1.0 - u_pow, 1e-4), 1.0 / p_exp - 1.0);
        let dome_scale = 0.65;
        let slope_scaled = slope_mag * dome_scale;
        let inv_len = rsqrt(1.0 + slope_scaled * slope_scaled);
        let nx = slope_scaled * inv_len;
        nz = inv_len;

        // Two-surface (IN + OUT) physical Snell refraction with Cauchy R/G/B dispersion.
        let sign_dir = refraction < 0.0 ? -1.0 : 1.0;
        let chroma_gain = 1.15 * strength;
        let z_local = z_norm * 0.80;
        let air_gap = 0.45;
        sample_color = abs_refraction > 0.0
            ? sample_pill_dispersed(
                input.pixel, normal, nx, nz, z_local, air_gap, abs_refraction, sign_dir, chroma_gain
              )
            : frosted_backdrop(input.pixel);
    }
    float4 background = sample_color;
    if (flags.y > 0.5) {
        background = float4(sample_color.a > 0.0 ? sample_color.rgb / sample_color.a : tint.rgb, 1.0);
    }

    // Prominent actions have an opaque color base. Let backdrop brightness
    // modulate it without leaking the backdrop hue through the accent.
    let prominent = action != 0.0 && tint.a > 0.75;
    if (action != 0.0) {
        let color = background.rgb / max(background.a, 1e-5);
        let luma = dot(color, REC709_LUMA);
        if (prominent) {
            let low = action > 0.0 ? float3(0.0) : tint.rgb;
            let high = action > 0.0 ? tint.rgb : float3(1.0);
            background = float4(lerp(low, high, luma), 1.0);
        } else {
            // Neutral glass lifts shadows in light appearance and
            // compresses bright colors in dark appearance. Retain chroma
            // through the tint, even when the input is nearly neutral.
            let chroma = color - luma;
            let vibrant = action > 0.0
                ? 0.47 + 0.53 * luma + 1.22 * chroma
                : (color + 0.42 * chroma) * (1.06 - 0.40 * luma);
            background.rgb = vibrant * background.a;
        }
    }
    float4 result = float4(tint.rgb * tint.a, tint.a) + background * (1.0 - tint.a);
    if (action != 0.0) result.rgb = clamp(result.rgb, 0.0, result.a);

    let optics = strength * min(max(blur, abs_refraction), 1.0);
    let luminance = dot(result.rgb, REC709_LUMA) / max(result.a, 1e-5);
    let bright = smoothstep(0.28, 0.78, luminance);

    let fresnel = pow(saturate(1.0 - nz), 2.2);
    let vertical_lobe = abs(normal.y);

    // Blend a broad upper reflection with the steeper falloff along the sides.
    let vy = saturate((input.local.y - input.bounds.y) / max(size.y, 1e-5));
    let upper_dome = exp(-pow((vy - 0.30) * 3.4, 2.0));
    let cheek_curve = fresnel * (1.0 - vertical_lobe);
    let tinted_body = smoothstep(0.0, 0.12, tint.a);
    let body_shade = optics * (
        (0.009 + 0.016 * upper_dome) * tinted_body
        + 0.028 * cheek_curve
    ) * (prominent ? 0.35 : lerp(0.45, 1.0, bright));
    result = float4(result.rgb * (1.0 - body_shade), result.a);

    if (action != 0.0) {
        let rgb = result.rgb / max(result.a, 1e-5);
        let lit = glass_light(rgb, vertical_lobe, inset, action, prominent);
        let contour = (1.0 - vertical_lobe) * (1.0 - smoothstep(0.0, 1.5, pixels_inside));
        result.rgb = lit * result.a * (1.0 - contour * (action < 0.0 && !prominent ? 1.0 : 0.22));
    } else {
        let rim = exp(-pixels_inside * 0.55);
        let directional = 0.05
            + 0.36 * pow(max(0.0, -normal.y), 1.5)
            + 0.28 * pow(max(0.0, normal.y), 1.5);
        let rim_spec = optics * rim * directional * lerp(0.48, 0.36, bright);
        result = float4(float3(rim_spec), rim_spec) + result * (1.0 - rim_spec);
        let light_neutral = smoothstep(0.70, 0.96, luminance);
        let graze = exp(-pixels_inside * 1.35);
        let shade = optics * light_neutral * graze * lerp(0.15, 0.06, vertical_lobe);
        result.rgb *= 1.0 - shade;
    }

    if (action != 0.0 && param(3u).y < 1.0) {
        result = lerp(backdrop(input.pixel), result, param(3u).y);
    }
    return float4(result.rgb / max(result.a, 1e-5), result.a);
}

#include "surface_entry.slang"
