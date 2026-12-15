import scene_geometry;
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
float glass_falloff(float inset, float height) {
    let t = saturate(inset / max(height, 1e-5));
    return 1.0 - sqrt(t * (2.0 - t));
}

// The key and fill face opposite directions along the vertical axis.
// The normal turns the reflection around each corner. The narrow crest
// and its diffuse roll-off share the same angular response.
float3 glass_light(float3 color, float vertical, float inset, float appearance, bool alert, bool prominent) {
    // SDR angular cutoffs for 120°, 75° and 106° spreads.
    let cutoff = alert ? -0.5 : (appearance < 0.0 ? 0.258819 : -0.275637);
    let angular = saturate((vertical - cutoff) / (1.0 - cutoff)) * smoothstep(0.0, 0.5, vertical);
    let bias = alert ? -0.1875 : -0.25;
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

// The toolbar transitions continuously from the long edges to the
// round ends. Smooth the positive part of the capsule distance and use
// its derivative for the refracted ray, including through the join.
float3 interactive_geometry(float2 p, float2 half_size) {
    let radius = half_size.y;
    let run = max(half_size.x - radius, 0.0);
    let k = max(1e-5, min(run, 0.58 * radius));
    let q = abs(p.x) - run;
    let h = max(0.0, k - abs(q));
    let x = max(q, 0.0) + h * h / (4.0 * k);
    let dx = saturate(0.5 + q / (2.0 * k));
    return float3(x * dx * sign(p.x), p.y, length(float2(x, p.y)) - radius);
}

// Reconstruct the half-resolution focused texture. Each texel averages
// a 2x2 block before bilinear interpolation at the refracted coordinate.
float4 focused_backdrop(float2 pixel) {
    let uv = 0.5 * pixel - 0.5;
    let origin = floor(uv) * 2.0 + 1.0;
    let t = frac(uv);
    let a = lerp(backdrop(origin), backdrop(origin + float2(2.0, 0.0)), t.x);
    let b = lerp(backdrop(origin + float2(0.0, 2.0)), backdrop(origin + 2.0), t.x);
    return lerp(a, b, t.y);
}

float3 frosted_face(float4 focused, float4 diffuse, bool dark, float frost, out float4 sample, out float luma) {
    // The native fill pass mixes normal and lighten/darken contributions.
    // Frosting changes this blend, not the refraction distance.
    let fill_opacity = min(0.9, 0.675 + 0.45 * frost);
    sample = lerp(diffuse, focused, 0.54 * (1.0 - frost));
    let color = sample.rgb / max(sample.a, 1e-5);
    luma = dot(color, REC709_LUMA);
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
    let high = max(0.0, frost - 0.5);
    let amount = dark ? high : 0.4 * frost + 0.2 * high;
    let face = lerp(clear, float3(dark ? 0.25 * high : 1.0), amount);
    let shadow = dark ? luma * (0.391 * luma + 0.01) + 0.173 * (color - luma)
                      : 0.004 + 0.032 * luma * luma;
    let contrast = focused.rgb - diffuse.rgb;
    let fill = (dark ? -1.2 : 1.0) * abs(contrast) * 0.42 * fill_opacity * (1.0 - frost);
    return face + (fill - shadow) * (1.0 - amount);
}

// Toolbar glass combines the focused ray with a diffuse fill. Filtering
// both rays through the blur texture erases detail behind the glass.
float4 interactive_glass(SurfaceInput input, float2 p, float2 half_size, float4 tint) {
    let wide = half_size.x >= half_size.y;
    float3 sdf = wide ? interactive_geometry(p, half_size) : interactive_geometry(p.yx, half_size.yx).yxz;
    let gradient = float2(dot(sdf.xy, ddx(input.local)), dot(sdf.xy, ddy(input.local)));
    let normal = gradient / max(length(gradient), 1e-5);
    let pixel = max(length(ddx(input.local)), 1e-5);
    let inset = max(0.0, -sdf.z);
    let height = min(half_size.x, half_size.y);
    let bend = height * glass_falloff(inset, 0.5 * height);
    let lip = saturate(1.0 - inset);
    let inner = focused_backdrop(input.pixel - normal * (bend / pixel));
    let outside = input.pixel + normal * (16.0 * glass_falloff(inset, 16.0) / pixel);
    let focused = lip > 0.0 ? lerp(inner, focused_backdrop(outside), lip * 0.60009765625) : inner;
    let diffuse = frosted_backdrop(input.pixel);
    let dark = param(3u).x < 0.0;
    float4 sample;
    float luma;
    float3 body = frosted_face(focused, diffuse, dark, param(1u).x, sample, luma);
    let prominent = tint.a > 0.75;
    let vertical = abs(normal.y);
    float3 contour = 0.0;
    if (prominent) {
        // Native vibrant color matrices cross the accent at L = 0.15
        // in dark appearance and at L = 1 in light appearance.
        let value = dot(saturate(body), REC709_LUMA);
        let slope = dark ? (0.1225 - 0.145 * tint.rgb) / 0.6
                         : min(tint.rgb, 0.06 + 0.28 * tint.rgb) / 0.85;
        let density = saturate((1.0 - tint.a) / 0.16);
        body = tint.rgb + slope * (value - (dark ? 0.15 : 1.0)) * density;
        // In light appearance the outer stroke also receives the accent.
        contour = saturate(tint.rgb - slope * lerp(0.75, 0.6, vertical));
    }
    let lit = glass_light(body, vertical, inset, param(3u).x, false, prominent) + param(1u).w;
    // Measured backdrop-aware color matrices. Preserve extended values
    // until both glow layers have been composited.
    let glow = param(3u).w * 0.75;
    // Apply the active segment underneath the two glow filters. Applying
    // its black or white tint after them would lose the local illumination.
    let segment = param(3u).yz;
    let position = p + half_size;
    float3 base = lit;
    if (prominent) {
        // This layer drops immediately on release. The two lights below fade.
        if (segment.y > segment.x) base += dark ? 0.08 : -0.08;
        base = saturate(base);
    } else if (segment.y > segment.x) {
        let box = float4(segment.x, 4.0, segment.y, 2.0 * half_size.y - 4.0);
        let d = box_edge(position, box, max(0.0, height - 4.0), false);
        let mask = segment.x == 0.0 ? 1.0 : saturate(0.5 - d / pixel);
        let opacity = (25.0 / 255.0) * mask * smoothstep(0.0, 0.3, param(3u).w);
        base = lerp(lit, float3(dark ? 1.0 : 0.0), opacity);
    }
    let chroma = base - dot(base, REC709_LUMA);
    let broad = base + glow * (0.05 + 0.2 * chroma);
    let distance = length(position - param(2u).yz);
    // The contact light expands to four times its diameter as it fades.
    let spread = param(1u).z;
    let r = distance / max(1.67 * height * spread, 1.0);
    let falloff = 0.40 * exp(-0.5 * r * r);
    let local = max(0.0, (dark ? 4.0 : 5.0 / 3.0) * (broad + 0.5 * chroma));
    let illumination = lerp(broad, local, glow * 0.35 * falloff);
    let result = saturate(prominent ? illumination : illumination - (lit - body) * glow * 0.4);
    // Integrate the outside contour separately from the face. It darkens
    // the unfiltered backdrop most at the two ends, tapering into the crest.
    let coverage = saturate(0.5 - sdf.z / pixel);
    let ring = saturate(0.5 - (sdf.z - 0.5) / pixel) - coverage;
    let original = backdrop(input.pixel);
    let background = original.rgb / max(original.a, 1e-5);
    let end_shade = 0.71 - 0.46 * background + (dark ? 0.29 : 0.0) * saturate(2.0 * luma - 1.0);
    let shade = lerp(end_shade, float3(dark ? 0.0 : 0.08), vertical);
    let alpha = sample.a + tint.a * (1.0 - sample.a);
    let stroke = prominent && !dark ? float4(contour, 1.0)
                                    : original - float4(original.rgb * shade, 0.0);
    let mixed = lerp(original, float4(result * alpha, alpha), coverage) + (stroke - original) * ring;
    return float4(mixed.rgb / max(mixed.a, 1e-5), mixed.a);
}

float4 material(SurfaceInput input) {
    let tint = clamp(param(0u), float4(0.), float4(1.));
    let options = param(1u);
    let blur = clamp(options.x, 0.0, 128.0);
    let refraction = clamp(options.y, -128.0, 128.0);
    let abs_refraction = abs(refraction);
    let size = input.bounds.zw - input.bounds.xy;
    let flags = param(2u);
    let strength = clamp(flags.z, 0.0, 1.0);

    let half_size = 0.5 * size;
    let p = input.local - 0.5 * (input.bounds.xy + input.bounds.zw);

    if (flags.x < 0.0) {
        let padding = -flags.x;
        return interactive_glass(input, p, half_size - padding, tint);
    }

    // macOS NSScrollPocket mode (flags.w = +1 top edge, -1 bottom edge):
    // smooth vertical mask blending sharp backdrop -> Gaussian blur + soft veil.
    if (abs(flags.w) > 0.5) {
        let h = max(size.y, 1e-5);
        let raw_t = flags.w > 0.0
            ? (input.bounds.w - input.local.y) / h
            : (input.local.y - input.bounds.y) / h;
        let t = saturate(raw_t);
        // Soft pockets already vary sigma in both Gaussian passes. The
        // separate background replay starts half a point inside the mask.
        let soft = flags.y > 0.0;
        let blur_fade = soft ? 1.0 : smoothstep(0.0, 0.78, t) * strength;
        let veil_fade = (soft ? saturate((t * h - 0.5) / flags.y) : smoothstep(0.0, 1.0, t)) * strength;
        let sharp = backdrop(input.pixel);
        let blurred = blur > 0.0 ? frosted_backdrop(input.pixel) : sharp;
        let mixed = lerp(sharp, blurred, blur_fade);
        let veil_a = tint.a * veil_fade;
        let result = float4(tint.rgb * veil_a, veil_a) + mixed * (1.0 - veil_a);
        return float4(result.rgb / max(result.a, 1e-5), result.a);
    }

    let continuous = options.w > 0.5;
    let menu = flags.x == 3.0;
    let capsule = flags.x > 0.5 && !menu;
    let pointer = param(3u).zw;
    float4 bounds = input.bounds;
    bounds.y -= min(pointer.y, 0.0);
    bounds.w -= max(pointer.y, 0.0);
    let extent = 0.5 * (bounds.zw - bounds.xy);
    let half_extent = min(extent.x, extent.y);
    let shape = pointer.y != 0.0
        ? popover_edge(input.local, bounds, options.z, pointer)
        : float3(0.0, 0.0, box_edge(input.local, bounds, options.z, continuous));
    let edge = shape.z;
    let local_n = any(shape.xy != 0.0) ? shape.xy : analytic_box_normal(
        input.local - (bounds.xy + extent),
        extent,
        capsule ? half_extent : options.z,
        !capsule && continuous,
    );
    let derivative = float2(dot(local_n, ddx(input.local)), dot(local_n, ddy(input.local)));
    let magnitude = max(length(derivative), 1e-5);
    let normal = derivative / magnitude;
    let inset = max(-edge, 0.0);
    let pixels_inside = inset / magnitude;
    if (menu) {
        let appearance = param(3u).x;
        let frost = param(3u).y;
        let radius = min(half_extent, 60.0);
        let inner = radius * glass_falloff(inset, min(0.5 * radius, 20.0));
        let outer = 0.5 * radius * glass_falloff(inset, 0.4 * radius);
        let inside = input.pixel - normal * (inner / magnitude);
        let outside = input.pixel + normal * (outer / magnitude);
        let lip = saturate(1.0 - inset);
        let ray = focused_backdrop(inside);
        let focus = lip > 0.0 ? lerp(ray, focused_backdrop(outside), lip * 0.6) : ray;
        let interior = lerp(0.1708333, 0.3416667, saturate((inset - 1.0) / max(radius - 1.0, 1.0)));
        let blur_mix = lerp(interior, 0.5, lip);
        let focused = lerp(focus, frosted_backdrop(inside), blur_mix);
        float4 sample;
        float luma;
        let face = frosted_face(focused, frosted_backdrop(input.pixel), appearance < 0.0, frost, sample, luma);
        // Dark menu glass lowers its SDR luminance ceiling from 0.45 to
        // 0.35 over the first half of the slider. Fit its shadow response
        // relative to the toolbar's 0.60 ceiling.
        let ceiling = max(0.35, 0.45 - 0.2 * frost);
        let shade = appearance < 0.0 ? (0.60 - ceiling) * 0.28 * luma : 0.0;
        let color = lerp(tint.rgb, face - shade, sample.a);
        let lit = glass_light(saturate(color), abs(normal.y), inset, appearance, false, false);
        float4 result = float4(lit, 1.0);
        if (pointer.y != 0.0 && flags.y == 0.0) {
            result = lerp(backdrop(input.pixel), result, saturate(0.5 - edge / max(fwidth(edge), 1e-5)));
        }
        return float4(result.rgb / max(result.a, 1e-5), result.a);
    }
    // A lifted handle is clear through its center. The switch compresses
    // the track across the whole face, the slider only flares at the lip.
    if (capsule) {
        let radial = saturate(1.0 - inset / max(half_extent, 1e-5));
        let profile = refraction < 0.0 ? radial : glass_falloff(inset, 0.36 * half_extent);
        let sample_at = input.pixel - normal * (refraction * profile);
        let dispersion = clamp(flags.y, 0.0, 1.0) * strength;
        let band = smoothstep(0.55, 0.94, radial);
        // The backdrop copy includes 1.15 times the nominal displacement.
        let shift = normal * (abs_refraction * min(dispersion * band, 1.15 - profile));
        let refracted = dispersion * band > 0.0
            ? dispersed_backdrop(sample_at - shift, sample_at, sample_at + shift)
            : frosted_backdrop(sample_at);
        // Crossfade the refracted image, keeping the inner track outline
        // in place even while the white resting thumb is still visible.
        float4 bg = strength < 1.0 ? lerp(backdrop(input.pixel), refracted, strength) : refracted;
        if (flags.x > 1.5) {
            bg = float4(bg.rgb + tint.rgb * (1.0 - bg.a), 1.0);
        }
        let alpha = tint.a + bg.a * (1.0 - tint.a);
        float3 rgb = (tint.rgb * tint.a + bg.rgb * (1.0 - tint.a)) / max(alpha, 1e-5);
        let light = smoothstep(0.1, 0.85, dot(rgb, REC709_LUMA));
        let vertical = abs(normal.y);
        // Warm/cool glints are confined to opposite shoulders of the rim.
        let phase = normal.x * normal.y * 2.0;
        let fringe = dispersion * band * phase * phase * light * 0.62;
        rgb *= 1.0 - fringe * (phase > 0.0 ? float3(0.0, 0.12, 0.65) : float3(0.7, 0.08, 0.0));
        let shoulder = (radial - 0.34) * 3.7;
        let shadow = exp(-shoulder * shoulder) * (1.0 - saturate(normal.y));
        rgb *= 1.0 - strength * 0.05 * shadow;
        // One logical point of dark contour, with a narrow inner reflection.
        let rim = 1.0 - smoothstep(0.6, 1.4, inset);
        let reflection = exp(-max(inset - 1.0, 0.0) * 1.5) * vertical;
        let glint = strength * (1.0 - rim) * reflection * (1.0 - light) * 0.32;
        let contour = strength * rim * lerp(0.64, 0.36 - 0.16 * vertical, light);
        let reflected = lerp(float4(rgb * alpha, alpha), float4(1.0), glint);
        let lens = lerp(reflected, float4(0.0, 0.0, 0.0, 1.0), contour);
        return float4(lens.rgb / max(lens.a, 1e-5), lens.a);
    }

    // Both a regular glass surface and a floating action pick up color
    // beyond the silhouette. The first point looks outward, then the
    // shoulder bends inward. Blur support extends past both sample sites.
    let action = param(3u).x;
    let alert = param(3u).z;
    float4 sample_color;
    float nz;
    if (action != 0.0 || alert != 0.0) {
        let inner = min(half_extent, 60.0);
        let height = min(0.5 * inner, 20.0);
        let inward = min(inner / magnitude, abs_refraction) * glass_falloff(inset, height);
        let face = frosted_backdrop(input.pixel - normal * inward);
        if (alert != 0.0) {
            // The alert filter has zero outer-ray opacity. Its wide blur
            // still includes colors outside the rounded outline.
            sample_color = lerp(face, frosted_backdrop(input.pixel), 0.641667);
            let color = sample_color.a > 0.0 ? sample_color.rgb / sample_color.a : tint.rgb;
            let luma = dot(color, REC709_LUMA);
            let vibrant = color + (color - luma) * (alert > 0.0 ? 0.81 : 0.72);
            // In dark mode the dimmed parent still lifts the midtones.
            let lift = alert < 0.0 ? 0.025 * smoothstep(0.11, 0.22, luma) : 0.0;
            let body = lerp(vibrant, tint.rgb, tint.a) + lift;
            let shade = (alert > 0.0 ? 0.02 : 0.004) * exp(-inset * 0.13);
            return float4(glass_light(saturate(body - shade), abs(normal.y), inset, alert, true, false), 1.0);
        }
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
        let lit = glass_light(rgb, vertical_lobe, inset, action, false, prominent);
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
