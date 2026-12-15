import scene_geometry;
#include "surface_parameters.slang"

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
    let r = frosted_backdrop(pixel - normal * (sign_dir * scale_px * r_shift));
    let g = frosted_backdrop(pixel - normal * (sign_dir * scale_px * g_shift));
    let b = frosted_backdrop(pixel - normal * (sign_dir * scale_px * b_shift));
    let rgb = float3(
        r.r / max(r.a, 1e-5),
        g.g / max(g.a, 1e-5),
        b.b / max(b.a, 1e-5),
    );
    return float4(rgb * g.a, g.a);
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

    // macOS NSScrollPocket mode (flags.w = +1 top edge, -1 bottom edge):
    // smooth vertical mask blending sharp backdrop -> Gaussian blur + soft veil.
    if (abs(flags.w) > 0.5) {
        let h = max(size.y, 1e-5);
        let raw_t = flags.w > 0.0
            ? (input.bounds.w - input.local.y) / h
            : (input.local.y - input.bounds.y) / h;
        let t = saturate(raw_t);
        let blur_fade = smoothstep(0.0, 0.78, t) * strength;
        let veil_fade = smoothstep(0.0, 1.0, t) * strength;
        let sharp = backdrop(input.pixel);
        let blurred = blur > 0.0 ? frosted_backdrop(input.pixel) : sharp;
        let mixed = lerp(sharp, blurred, blur_fade);
        let veil_a = tint.a * veil_fade;
        let result = float4(tint.rgb * veil_a, veil_a) + mixed * (1.0 - veil_a);
        return float4(result.rgb / max(result.a, 1e-5), result.a);
    }

    let continuous = options.w > 0.5;
    let edge = box_edge(input.local, input.bounds, options.z, continuous);
    let half_size = 0.5 * size;
    let half_extent = min(half_size.x, half_size.y);
    let capsule = flags.x > 0.5;
    let p = input.local - 0.5 * (input.bounds.xy + input.bounds.zw);

    // Analytic rounded-box / capsule 2D normal projected into screen space.
    let local_n = analytic_box_normal(
        p,
        half_size,
        capsule ? half_extent : options.z,
        !capsule && continuous,
    );
    let derivative = float2(dot(local_n, ddx(input.local)), dot(local_n, ddy(input.local)));
    let magnitude = max(length(derivative), 1e-5);
    let normal = derivative / magnitude;
    let inset = max(-edge, 0.0);
    let pixels_inside = inset / magnitude;
    let inward_ring = capsule && refraction < 0.0;

    // 3D superellipse pill profile z(u) = (1 - u^p)^(1/p):
    // - Flat, distortion-free 1:1 optical center
    // - Smoothly curving 3D rounded shoulders with true analytic slope dz/du
    let bevel_w = capsule ? half_extent : min(0.72 * half_extent, max(options.z * 0.92, 14.0));
    let u = clamp(1.0 - inset / max(bevel_w, 1e-5), 0.0, 0.985);
    let p_exp = capsule ? (inward_ring ? 3.4 : 4.2) : 3.2;
    let u_pow = pow(max(u, 1e-4), p_exp);
    let z_norm = pow(max(1.0 - u_pow, 1e-4), 1.0 / p_exp);
    // Analytic surface slope |dz/du| = u^(p-1) * (1 - u^p)^(1/p - 1)
    let slope_mag = pow(max(u, 1e-4), p_exp - 1.0) * pow(max(1.0 - u_pow, 1e-4), 1.0 / p_exp - 1.0);
    let dome_scale = capsule ? 0.72 : 0.65;
    let slope_scaled = slope_mag * dome_scale;
    let inv_len = rsqrt(1.0 + slope_scaled * slope_scaled);
    let nx = slope_scaled * inv_len;
    let nz = inv_len;
    let N3 = float3(normal * nx, nz);

    // Two-surface (IN + OUT) physical Snell refraction with Cauchy R/G/B dispersion.
    let sign_dir = refraction < 0.0 ? -1.0 : 1.0;
    let chroma_gain = capsule ? (clamp(flags.y, 0.0, 1.0) * 5.0 * strength) : (1.15 * strength);
    let z_local = z_norm * (capsule ? 0.75 : 0.80);
    let air_gap = capsule ? 0.55 : 0.45;
    let sample_color = abs_refraction > 0.0
        ? sample_pill_dispersed(
            input.pixel, normal, nx, nz, z_local, air_gap, abs_refraction, sign_dir, chroma_gain
          )
        : frosted_backdrop(input.pixel);
    var background = (!capsule && flags.y > 0.5)
        ? float4(sample_color.rgb / max(sample_color.a, 1e-5), 1.0) : sample_color;

    // Apple NSGlassEffectView vibrant face saturation boost (1.2x).
    if (!capsule && background.a > 1e-4) {
        let straight = background.rgb / background.a;
        let luma = dot(straight, float3(0.2126, 0.7152, 0.0722));
        let boosted = clamp(lerp(float3(luma), straight, 1.2), float3(0.0), float3(1.0));
        background = float4(boosted * background.a, background.a);
    }

    float4 result = float4(tint.rgb * tint.a, tint.a) + background * (1.0 - tint.a);

    let optics = strength * min(max(blur, abs_refraction), 1.0);
    let luminance = dot(result.rgb, float3(0.2126, 0.7152, 0.0722)) / max(result.a, 1e-5);
    let bright = smoothstep(0.28, 0.78, luminance);

    let fresnel = pow(saturate(1.0 - N3.z), 2.2);
    let vertical_lobe = abs(normal.y);

    if (capsule) {
        let view_dir = float3(0.0, 0.0, 1.0);
        let light_top = normalize(float3(0.0, -0.76, 0.65));
        let light_bot = normalize(float3(0.0, 0.76, 0.65));
        let spec_top = pow(max(0.0, dot(N3, normalize(light_top + view_dir))), 12.0);
        let spec_bot = pow(max(0.0, dot(N3, normalize(light_bot + view_dir))), 16.0);

        // Apple LiftLayer glassForeground spectral rim dispersion (inputEdgeStart=-5..0,
        // inputAberrationAngle=-15deg): disperses ambient skylight along the 3D pill rim
        // into cyan/amber rainbow fringes even over uniform white or dark backgrounds.
        if (flags.y > 0.01) {
            let rim_band = smoothstep(5.0, 1.0, inset) * smoothstep(0.0, 1.0, pixels_inside);
            let a = -0.2618;
            let ca = cos(a);
            let sa = sin(a);
            let rn = float2(normal.x * ca - normal.y * sa, normal.x * sa + normal.y * ca);
            let phase = clamp(rn.x * rn.y * 2.0 - 0.35 * rn.x, -1.0, 1.0);
            let prism = optics * rim_band * clamp(flags.y, 0.0, 1.0) * 1.45;
            let cool = max(0.0, -phase);
            let warm = max(0.0, phase);
            let tint_mult = float3(
                1.0 - 0.38 * cool * prism + 0.10 * warm * prism,
                1.0 - 0.03 * cool * prism - 0.02 * warm * prism,
                1.0 + 0.08 * cool * prism - 0.42 * warm * prism,
            );
            let dark_glow = (1.0 - bright) * prism * 0.28
                * (cool * float3(0.22, 0.80, 1.0) + warm * float3(1.0, 0.74, 0.26));
            result = float4(
                clamp(result.rgb * tint_mult + dark_glow * result.a, float3(0.0), float3(result.a)),
                result.a,
            );
        }

        // Convex 3D pill body dome sheen + crisp Fresnel outer glass edge.
        let dome_spec = optics * (0.30 * spec_top + 0.20 * spec_bot) * fresnel * lerp(0.85, 0.48, bright);
        let rim_catch = optics * smoothstep(0.8, 1.8, pixels_inside) * (1.0 - smoothstep(1.8, 3.2, pixels_inside))
            * (0.14 + 0.36 * vertical_lobe) * lerp(0.62, 0.32, bright);
        let glint = saturate(dome_spec + rim_catch);
        result = float4(float3(glint), glint) + result * (1.0 - glint);

        let outer_rim = 1.0 - smoothstep(0.0, 1.35, pixels_inside);
        let light_rim = lerp(0.30, 0.19, vertical_lobe);
        let rim_darken = optics * outer_rim * lerp(0.45, light_rim, bright);
        result = float4(result.rgb * (1.0 - rim_darken), result.a);
    } else {
        // Apple NSGlassEffectView 3D curved glass lighting:
        // 1. Continuous 3D dome & curved-cheek shading from superellipse N3
        //    (gives true 3D glass volume on white/light/colored/dark surfaces, never flat).
        // 2. Single monotonic skylight rim glint (top/bottom) — no double layers or dark valley.
        // 3. Delicate grazing Fresnel edge on light neutral glass only (zero dark border on
        //    tinted/prominent blue or dark glass).
        let vy = saturate((input.local.y - input.bounds.y) / max(size.y, 1e-5));
        let upper_dome = exp(-pow((vy - 0.30) * 3.4, 2.0));
        let cheek_curve = fresnel * (1.0 - vertical_lobe);
        let body_shade = optics * (
            0.009
            + 0.016 * upper_dome
            + 0.028 * cheek_curve
        ) * lerp(0.45, 1.0, bright);
        result = float4(result.rgb * (1.0 - body_shade), result.a);

        // Single monotonic specular lip along top & bottom curved shoulders.
        let rim = exp(-pixels_inside * 0.55);
        let directional = 0.05
            + 0.36 * pow(max(0.0, -normal.y), 1.5)
            + 0.28 * pow(max(0.0, normal.y), 1.5);
        let rim_spec = optics * rim * directional * lerp(0.48, 0.36, bright);
        result = float4(float3(rim_spec), rim_spec) + result * (1.0 - rim_spec);

        // Subtle optical grazing rim on very bright light-mode glass (matches macOS 27
        // Spotlight/Finder white-on-white pill: ~216 sides, ~238 top/bottom; 0 on colored/dark).
        let light_neutral = smoothstep(0.70, 0.96, luminance);
        let graze = exp(-pixels_inside * 1.35);
        let graze_darken = optics * light_neutral * graze * lerp(0.15, 0.06, vertical_lobe);
        result = float4(result.rgb * (1.0 - graze_darken), result.a);
    }

    return float4(result.rgb / max(result.a, 1e-5), result.a);
}

#include "surface_entry.slang"
