// Round normalized channels to the binary16 significand without requiring
// optional shader-f16 support. Nonzero UNORM8 inputs are normal in binary16.
float3 half_channels(float3 value) {
    let bits = asuint(value);
    return asfloat((bits + 0xfffu + ((bits >> 13u) & 1u)) & 0xffffe000u);
}

float half_value(float value) {
    return half_channels(float3(value)).x;
}

float4 half_rgba(float4 color) {
    return float4(half_channels(color.rgb), half_value(color.a));
}

struct Vertex {
    float4 position : SV_Position;
    [[vk::location(0)]]
#ifndef IKA_WEBGL
    noperspective
#endif
    float2 local : TEXCOORD0;
    [[vk::location(1)]] float2 uv : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint draw : TEXCOORD2;
    [[vk::location(3)]] float3 normal : TEXCOORD3;
#ifdef IKA_WEBGL
    // Area tiles use the same range at every corner. Split the 21-bit
    // indices into integers that survive half-precision interpolation.
    [[vk::location(4)]] float4 edge_range : TEXCOORD4;
#endif
};

#ifdef IKA_WEBGL
static const float EDGE_RADIX = 2048.0;
#endif

[ForceInline]
float2 area_range(Vertex input) {
#ifdef IKA_WEBGL
    return round(input.edge_range.xy) + round(input.edge_range.zw) * EDGE_RADIX;
#else
    return input.uv;
#endif
}

struct Paint {
    float4 axis_opacity;
    float4 radial[2];
    float4 depth;
    float4 normal;
    float4 projection[4];
    uint2 stops;
    uint2 clips;
    uint4 image;
};

struct Stop {
    float4 color;
    float offset;
    float padding[3];
};

struct Clip {
    float4 bounds;
    float4 x_axis;
    float4 y_axis;
};

#ifdef IKA_WEBGL
[[vk::binding(0, 0)]] Texture2D<uint4> draws;
[[vk::binding(1, 0)]] Texture2D<uint4> stops;
[[vk::binding(2, 0)]] Texture2D<uint4> clips;
[[vk::binding(3, 0)]] Texture2D<uint4> edges;

uint4 words(Texture2D<uint4> table, uint index) {
    uint width, height;
    table.GetDimensions(width, height);
    return table.Load(int3(index % width, index / width, 0));
}

// Read the original reflected records in 16-byte texels, preserving integer bits.
Paint load_paint(uint index) {
    uint start = index * 11u;
    Paint p;
    p.axis_opacity = asfloat(words(draws, start));
    p.radial[0] = asfloat(words(draws, start + 1u));
    p.radial[1] = asfloat(words(draws, start + 2u));
    p.depth = asfloat(words(draws, start + 3u));
    p.normal = asfloat(words(draws, start + 4u));
    [unroll] for (uint i = 0u; i < 4u; ++i) {
        p.projection[i] = asfloat(words(draws, start + 5u + i));
    }
    let ranges = words(draws, start + 9u);
    p.stops = ranges.xy;
    p.clips = ranges.zw;
    p.image = words(draws, start + 10u);
    return p;
}

Stop load_stop(uint index) {
    Stop s = {};
    s.color = asfloat(words(stops, index * 2u));
    s.offset = asfloat(words(stops, index * 2u + 1u).x);
    return s;
}

Clip load_clip(uint index) {
    uint start = index * 3u;
    Clip c = {asfloat(words(clips, start)), asfloat(words(clips, start + 1u)), asfloat(words(clips, start + 2u))};
    return c;
}

float4 load_edge(uint index) { return asfloat(words(edges, index)); }
#else
[[vk::binding(0, 0)]] StructuredBuffer<Paint> draws;
[[vk::binding(1, 0)]] StructuredBuffer<Stop> stops;
[[vk::binding(2, 0)]] StructuredBuffer<Clip> clips;
[[vk::binding(3, 0)]] StructuredBuffer<float4> edges;
[ForceInline]
Paint load_paint(uint index) { return draws[index]; }
[ForceInline]
Stop load_stop(uint index) { return stops[index]; }
[ForceInline]
Clip load_clip(uint index) { return clips[index]; }
[ForceInline]
float4 load_edge(uint index) { return edges[index]; }
#endif
[[vk::binding(0, 1)]] Texture2D<float4> image;
[[vk::binding(1, 1)]] SamplerState image_sampler;

struct GeometryVertexInput {
    [[vk::location(0)]] float3 position : POSITION0;
    [[vk::location(1)]] float2 local : TEXCOORD1;
    [[vk::location(2)]] float2 uv : TEXCOORD2;
    [[vk::location(3)]] uint draw : TEXCOORD3;
    [[vk::location(4)]] float4 normal : TEXCOORD4;
};

Vertex project_vertex(GeometryVertexInput input, Paint paint) {
    let depth = clamp(dot(paint.depth.xyz, float3(input.local, 1.0)), 0.0, 1.0);
    float4 clip_position = float4(input.position.xy, depth, 1.0);
    if (paint.projection[3].w != 0.0) {
        let pos = float4(input.position, 1.0);
        let w = dot(paint.projection[3], pos);
        let z = clamp(dot(paint.projection[2], pos), 0.0, w);
        clip_position = float4(dot(paint.projection[0], pos), dot(paint.projection[1], pos), z, w);
    }
    Vertex result = {clip_position, input.local, input.uv, input.draw, input.normal.xyz};
#ifdef IKA_WEBGL
    let high = floor(input.uv / EDGE_RADIX);
    result.edge_range = float4(input.uv - high * EDGE_RADIX, high);
#endif
    return result;
}

// Local gradient in xy, signed implicit edge in z. The gradient of the
// L4 norm is (q / norm)^3. It is generally shorter than a unit normal.
float3 box_profile(float2 p, float2 extent, float radius, bool continuous) {
    let corner = clamp(radius, 0.0, max(0.0, min(extent.x, extent.y)));
    let q = abs(p) - (extent - corner);
    let direction = float2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    if (min(q.x, q.y) <= 0.0) {
        let axis = q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0);
        return float3(direction * axis, max(q.x, q.y) - corner);
    }
    if (continuous) {
        // Scale before raising to the fourth power to avoid overflow.
        let scale = max(q.x, q.y);
        let unit = q / scale;
        let norm = sqrt(length(unit * unit));
        let v = unit / norm;
        return float3(direction * v * v * v, scale * norm - corner);
    }
    let norm = length(q);
    return float3(direction * (q / norm), norm - corner);
}

float3 box_field(float2 local, float4 bounds, float radius, bool continuous) {
    let extent = (bounds.zw - bounds.xy) * 0.5;
    return box_profile(local - (bounds.xy + extent), extent, radius, continuous);
}

float shadow_coverage(float z) {
    return 1.0 / (1.0 + exp(clamp(z * (1.5976 + 0.07056 * z * z), -20.0, 20.0)));
}

// Difference of the two integrated edges of a blurred ring.
float ring_coverage(float edge, float width, float sigma) {
    return shadow_coverage(edge / sigma) - shadow_coverage((edge + width) / sigma);
}

static const float CORNER_SPAN = 1.528665;

float corner_profile(float t) {
    return (((-0.926054 * t + 3.15601) * t - 3.64122) * t + 1.26803) * t + 0.268531;
}

float capsule_radius(float t) {
    return 1.0 / (1.0 - t * t * corner_profile(t));
}

// Core Animation uses an image coverage pass for solid capsule fills.
// Its normalized distance is rounded before taking screen derivatives.
float capsule_coverage(float2 uv, float2 mix) {
    let u = abs(uv);
    let t = min(u.x, u.y) / max(max(u.x, u.y), 1e-5);
    let profile = length(u) + 1.0 - capsule_radius(t);
    // Both constants are rounded independently to float, before subtraction.
    let circular = length(max(u * CORNER_SPAN - 0.528665, 0.0)) / CORNER_SPAN
                   + (1.0 - 1.0 / CORNER_SPAN);
    let normalized = lerp(profile, circular, u.y > u.x ? mix.x : mix.y);
    let d = half_value(normalized - 1.0);
    let aa = fwidth(1.0 + d);
    let alpha = saturate(0.5 - d / max(aa, 1e-4));
    return half_value(alpha);
}

// Continuous corners turn before the nominal circular arc. Long controls
// transition back to a circular end while retaining the capsule ray normal.
float3 glass_profile(float2 p, float2 extent, float radius, bool capsule) {
    let arc = abs(p) - extent + radius;
    let corner = max(1e-5, CORNER_SPAN * radius);
    let q = arc + (corner - radius);
    let u = max(q, 0.0) / corner;
    let major = max(max(u.x, u.y), 1e-5);
    let t = min(u.x, u.y) / major;
    let profile = corner_profile(t);
    let r = length(u);
    let edge = min(max(q.x, q.y), 0.0) + corner * (r - 1.0 / (1.0 - t * t * saturate(r) * profile));
    if (capsule) {
        let v = max(arc, 0.0);
        let axis = extent.x > extent.y ? u.x - u.y : u.y - u.x;
        let blend = extent.x == extent.y ? 1.0 : saturate(0.5 + axis / major);
        return float3(v * sign(p), lerp(edge, length(v) - radius, blend));
    }
    // Menus bisect the normal with the panel's normalized radial direction.
    let side = q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0);
    let normal = (r > 0.0 ? u / r : side) * sign(p);
    let radial = p / max(extent, 1e-5);
    let n = normal + radial / max(length(radial), 1e-5);
    return float3(n / max(length(n), 1e-5), edge);
}

// Continuous rails and thumbs become circular as their aspect ratio
// approaches one. Full corner curvature starts once the long axis spans both corners.
float capsule_edge(float2 p, float2 extent) {
    let r = max(min(extent.x, extent.y), 1e-5);
    let blend = saturate((max(extent.x, extent.y) - r) / ((CORNER_SPAN - 1.0) * r));
    let sdf = glass_profile(p, extent, r, true);
    let span = CORNER_SPAN * r;
    let normalized = lerp(length(sdf.xy) - r, sdf.z, blend) / span;
    return half_value(normalized) * span;
}

// A rounded pointer joins the panel with two concave shoulders. The
// straight flank is tangent to both circles. Return local normal and
// signed distance so the lens, mask, stroke and shadows share one edge.
float3 popover_edge(float2 local, float4 bounds, float radius, float2 pointer) {
    let direction = sign(pointer.y);
    let y = direction > 0.0 ? bounds.w : bounds.y;
    let dx = local.x - pointer.x;
    let p = float2(abs(dx), (local.y - y) * direction);
    let extent = (bounds.zw - bounds.xy) * 0.5;
    let panel = glass_profile(local - (bounds.xy + extent), extent, min(radius, min(extent.x, extent.y) / CORNER_SPAN), false);
    if (pointer.y == 0.0) return panel;
    if ((p.x >= 14.0 && p.y <= 7.25) || p.y < -0.5 * (bounds.w - bounds.y)) {
        return panel;
    }
    let n = float2(0.7667639, 0.6419292);
    let tangent = float2(n.y, -n.x);
    let tip = p - float2(0.0, 4.5);
    let shoulder = p - float2(14.0, 7.25);
    float3 shape = float3(n, dot(tip, n) - 5.25);
    if (dot(tip, tangent) < 0.0) {
        shape = float3(normalize(tip), length(tip) - 5.25);
    } else if (dot(shoulder, tangent) > 0.0) {
        if (p.x >= 14.0) return panel;
        shape = float3(-normalize(shoulder), 7.25 - length(shoulder));
    }
    shape.xy *= float2(sign(dx), direction);
    // Outside the shoulder, shadows follow the nearer of the two edges.
    if (p.y > 7.25) return shape.z < panel.z ? shape : panel;
    // Carry the panel's radial normal through the concave shoulder.
    // The shoulder narrows to a point at the outer circle's center.
    let width = n.x * clamp(-shoulder.y, 1e-5, 7.25);
    let join = smoothstep(14.0 - width, 14.0, p.x);
    let edge = lerp(shape, panel, join);
    return float3(edge.xy / max(length(edge.xy), 1e-5), edge.z);
}

float box_distance_pixels(float2 local, float4 bounds, float radius, bool continuous, float2 dx, float2 dy, float pixels_per_local) {
    let field = box_field(local, bounds, radius, continuous);
    let x2 = dot(dx, dx);
    let y2 = dot(dy, dy);
    let isotropic = abs(x2 - y2) + abs(dot(dx, dy)) < max(x2, y2) * 1e-3;
    float coverage_scale = abs(pixels_per_local);
    if ((continuous || !isotropic) && abs(field.z) * coverage_scale < 1.0) {
        // Transform the analytic gradient to device space at the clip edge.
        let slope = float2(dot(field.xy, dx), dot(field.xy, dy));
        coverage_scale = 1.0 / max(length(slope), 1e-5);
    }
    return field.z * coverage_scale;
}

float clip_opacity(float2 position, uint2 range, float opacity) {
    let device = float3(position, 1.0);
    for (uint i = range.x; i < range.y; i++) {
        let clip = load_clip(i);
        let local = float2(dot(clip.x_axis.xyz, device), dot(clip.y_axis.xyz, device));
        // Negative radii subtract the inner rounded box of an outline.
        let exclude = clip.x_axis.w < 0.0;
        let radius = abs(clip.x_axis.w);
        if (radius > 0.0) {
            let pixels_per_local = clip.y_axis.w;
            let continuous = pixels_per_local < 0.0;
            let dx = float2(clip.x_axis.x, clip.y_axis.x);
            let dy = float2(clip.x_axis.y, clip.y_axis.y);
            let distance = box_distance_pixels(local, clip.bounds, radius, continuous, dx, dy, pixels_per_local);
            opacity *= saturate(0.5 - (exclude ? -distance : distance));
            if (opacity <= 0.0) {
                discard;
            }
        } else if (any(clip.bounds.xy >= clip.bounds.zw) ||
                   any(local < clip.bounds.xy) || any(local > clip.bounds.zw)) {
            discard;
        }
    }
    return opacity;
}

float geometry_opacity_paint(float2 position, Paint draw) {
    return clip_opacity(position, draw.clips, draw.axis_opacity.w);
}

float geometry_opacity(float2 position, uint draw_index) {
    return geometry_opacity_paint(position, load_paint(draw_index));
}

// Integral of clamp(x, 0, 1) dy over the part of a directed edge in
// the unit pixel's vertical span. Split at the two vertical sides so
// even a sliver crossing a corner contributes its exact trapezoid area.
float edge_area(float2 a, float2 b) {
    let y = saturate(float2(a.y, b.y));
    let height = y.y - y.x;
    if (height == 0.0) return 0.0;
    if (max(a.x, b.x) <= 0.0) return 0.0;
    if (min(a.x, b.x) >= 1.0) return height;
    let slope = (b.x - a.x) / (b.y - a.y);
    let x = float2(a.x, b.x) + (y - float2(a.y, b.y)) * slope;
    let lo = min(x.x, x.y);
    let hi = max(x.x, x.y);
    if (hi <= 0.0) return 0.0;
    if (lo >= 1.0) return height;
    if (lo >= 0.0 && hi <= 1.0) return height * (lo + hi) * 0.5;
    let left = saturate(lo);
    let right = saturate(hi);
    return height * ((right - left) * (left + right) * 0.5 + max(hi - 1.0, 0.0)) / (hi - lo);
}

float pixel_area(float2 position, float2 range, float3 shift_row, bool even_odd) {
    let pixel = floor(position);
    let base = uint(round(range.x));
    let count = uint(round(range.y));
    float winding = load_edge(base)[uint(int(pixel.y) - int(shift_row.z)) & 3u];
    if (count > 0u) {
        let origin = pixel - shift_row.xy;
        let end = base + count;
        for (uint i = base + 1u; i <= end; ++i) {
            let edge = load_edge(i);
            winding += edge_area(edge.xy - origin, edge.zw - origin);
        }
    }
    return even_odd ? 1.0 - abs(2.0 * frac(winding * 0.5) - 1.0) : saturate(abs(winding));
}

struct Transparency {
    float4 accumulated : SV_Target0;
    float4 revealage : SV_Target1;
};

float4 spatial_opaque_color(float4 color) {
    if (color.a < 1.0) {
        discard;
    }
    return color;
}

Transparency spatial_translucent_color(float4 color, float depth) {
    if (color.a <= 0.0 || color.a >= 1.0) {
        discard;
    }
    let distance = 1.0 - depth;
    let weight = 0.03 + 3.0 * distance * distance * distance;
    Transparency result = {color * weight, float4(color.a)};
    return result;
}
