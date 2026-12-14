import material_noise;
import scene_geometry;
#include "surface_parameters.slang"

float lens_bend(float inset, float half_extent, bool capsule) {
    float2 incoming;
    if (capsule) {
        // The slider thumb is cylindrical along its axis with spherical end caps.
        // Distance from the capsule medial axis gives the incident sine.
        // A spherical segment with height r/2 and base radius r has sphere
        // radius 5r/4. A full hemisphere would fold the image back at the rim.
        let radial = 0.8 * saturate(1.0 - inset / max(half_extent, 1e-5));
        incoming = float2(sqrt(max(0.0, 1.0 - radial * radial)), radial);
    } else {
        // A fourth-power bevel gives the lens a flat center and a steep rim.
        // Apply Snell's law to the slope as the ray enters glass (IOR 1.5).
        let x = 1.0 - clamp(inset / max(0.6 * half_extent, 1e-5), 0.0, 1.0);
        let x2 = x * x;
        let height = sqrt(sqrt(max(1.0 - x2 * x2, 1e-6)));
        incoming = normalize(float2(height * height * height, x2 * x));
    }
    let refracted_sine = incoming.y / 1.5;
    let refracted = float2(sqrt(1.0 - refracted_sine * refracted_sine), refracted_sine);
    let tangent = (incoming.y * refracted.x - incoming.x * refracted.y) / dot(incoming, refracted);
    return clamp(tangent / sqrt(1.5 * 1.5 - 1.0), 0.0, 1.0);
}

float4 material(SurfaceInput input) {
    let tint = clamp(param(0u), float4(0.), float4(1.));
    let options = param(1u);
    let blur = clamp(options.x, 0.0, 128.0);
    let refraction = clamp(options.y, 0.0, 128.0);
    let edge = box_edge(input.local, input.bounds, options.z, options.w > 0.5);
    let size = input.bounds.zw - input.bounds.xy;
    let half_extent = 0.5 * min(size.x, size.y);
    let capsule = param(2u).x > 0.5;
    // Pixel differences of distance quantize a small lens into 2x2 blocks.
    // Differentiate the affine coordinates instead and project the exact
    // normal from the nearest point on the capsule's medial segment.
    float2 delta = float2(0.0);
    float2 derivative;
    if (capsule) {
        let axis = max(0.5 * size - half_extent, float2(0.0));
        let p = input.local - 0.5 * (input.bounds.xy + input.bounds.zw);
        delta = p - clamp(p, -axis, axis);
        let unit = delta / max(length(delta), 1e-5);
        derivative = float2(dot(unit, ddx(input.local)), dot(unit, ddy(input.local)));
    } else {
        derivative = float2(ddx(edge), ddy(edge));
    }
    let magnitude = max(length(derivative), 1e-5);
    let normal = derivative / magnitude;
    let pixels_inside = -edge / magnitude;
    let refracted = refraction > 0.0
        ? input.pixel - normal * (refraction * lens_bend(-edge, half_extent, capsule))
        : input.pixel;
    let sample_color = frosted_backdrop(refracted);
    let background = param(2u).y > 0.5
        ? float4(sample_color.rgb / max(sample_color.a, 1e-5), 1.0) : sample_color;
    float4 result = float4(tint.rgb * tint.a, tint.a) + background * (1.0 - tint.a);

    let optics = min(max(blur, refraction), 1.0);
    let facing_light = -normal.y;
    let luminance = dot(result.rgb, float3(0.2126, 0.7152, 0.0722)) / max(result.a, 1e-5);
    let bright = smoothstep(0.25, 0.8, luminance);
    // A rounded cap also reflects the light field across its face, even
    // over a uniform backing where refraction alone has no visible effect.
    if (capsule) {
        let slope = 0.8 * saturate(length(delta) / max(half_extent, 1e-5));
        let z = sqrt(1.0 - slope * slope);
        let reflection = 2.0 * z * slope * facing_light;
        let rim = smoothstep(0.45, 0.8, slope);
        let shade = optics * (0.018 * max(-reflection, 0.) + 0.028 * rim) * bright;
        let highlight = optics * (0.22 * smoothstep(0.65, 1., reflection) + 0.13 * rim);
        result = float4(result.rgb * (1.0 - shade), result.a);
        result = float4(float3(highlight), highlight) + result * (1.0 - highlight);
    }
    let bevel = 1.0 - smoothstep(0.35, 3.5, pixels_inside);
    let edge_shade = capsule ? 0.09 * (1.0 - smoothstep(0.0, 1.25, pixels_inside)) * bright : 0.;
    let shade = optics * (edge_shade + bevel * max(0.0, -facing_light) * lerp(0.06, capsule ? 0.04 : 0.19, bright));
    result = float4(result.rgb * (1.0 - shade), result.a);
    let glint = 1.0 - smoothstep(0.15, 1.85, pixels_inside);
    let glow = 1.0 - smoothstep(0.1, 6.0, pixels_inside);
    let light = optics * (glint + 0.15 * glow * glow)
        * (0.23 + 0.47 * max(0.0, facing_light)) * lerp(1.0, 0.62, bright);
    result = float4(float3(light), light) + result * (1.0 - light);
    return float4(result.rgb / max(result.a, 1e-5), result.a);
}

#include "surface_entry.slang"
