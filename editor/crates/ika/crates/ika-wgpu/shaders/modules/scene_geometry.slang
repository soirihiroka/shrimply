struct Vertex {
    float4 position : SV_Position;
    [[vk::location(0)]] noperspective float2 local : TEXCOORD0;
    [[vk::location(1)]] float2 uv : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint draw : TEXCOORD2;
    [[vk::location(3)]] float3 normal : TEXCOORD3;
};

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

[[vk::binding(0, 0)]] StructuredBuffer<Paint> draws;
[[vk::binding(1, 0)]] StructuredBuffer<Stop> stops;
[[vk::binding(2, 0)]] StructuredBuffer<Clip> clips;
[[vk::binding(3, 0)]] StructuredBuffer<float4> edges;
[[vk::binding(0, 1)]] Texture2D<float4> image;
[[vk::binding(1, 1)]] SamplerState image_sampler;

struct GeometryVertexInput {
    [[vk::location(0)]] float3 position : POSITION0;
    [[vk::location(1)]] float2 local : TEXCOORD1;
    [[vk::location(2)]] float2 uv : TEXCOORD2;
    [[vk::location(3)]] uint draw : TEXCOORD3;
    [[vk::location(4)]] float4 normal : TEXCOORD4;
};

Vertex project_vertex(GeometryVertexInput input) {
    let paint = draws[input.draw];
    let depth = clamp(dot(paint.depth.xyz, float3(input.local, 1.0)), 0.0, 1.0);
    float4 clip_position = float4(input.position.xy, depth, 1.0);
    if (paint.projection[3].w != 0.0) {
        let pos = float4(input.position, 1.0);
        let w = dot(paint.projection[3], pos);
        let z = clamp(dot(paint.projection[2], pos), 0.0, w);
        clip_position = float4(dot(paint.projection[0], pos), dot(paint.projection[1], pos), z, w);
    }
    Vertex result = {clip_position, input.local, input.uv, input.draw, input.normal.xyz};
    return result;
}

float box_edge(float2 local, float4 bounds, float radius, bool continuous) {
    let half_size = (bounds.zw - bounds.xy) * 0.5;
    let corner = clamp(radius, 0.0, max(0.0, min(half_size.x, half_size.y)));
    let inset = float2(corner);
    let offset = max(bounds.xy + inset - local, local - (bounds.zw - inset));
    if (min(offset.x, offset.y) <= 0.0) {
        return max(offset.x, offset.y) - corner;
    }
    float corner_length = 0.0;
    if (continuous) {
        let scale = max(offset.x, offset.y);
        let unit = offset / scale;
        corner_length = scale * sqrt(length(unit * unit));
    } else {
        corner_length = length(offset);
    }
    return corner_length - corner;
}

// A rounded pointer joins the panel with two concave shoulders. The
// straight flank is tangent to both circles. Return local normal and
// signed distance so the lens, mask, stroke and shadows share one edge.
float3 popover_edge(float2 local, float4 bounds, float radius, float2 pointer) {
    let direction = sign(pointer.y);
    let y = direction > 0.0 ? bounds.w : bounds.y;
    let dx = local.x - pointer.x;
    let p = float2(abs(dx), (local.y - y) * direction);
    let edge = box_edge(local, bounds, radius, false);
    let panel = float3(0.0, 0.0, edge);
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
    if (p.x >= 14.0 && shape.z >= edge) return panel;
    return float3(shape.xy * float2(sign(dx), direction), shape.z);
}

float geometry_opacity_paint(float2 position, Paint draw) {
    float opacity = draw.axis_opacity.w;
    if (draw.clips.x == draw.clips.y) {
        return opacity;
    }
    let device = float3(position, 1.0);
    for (uint i = draw.clips.x; i < draw.clips.y; i++) {
        let clip = clips[i];
        let local = float2(dot(clip.x_axis.xyz, device), dot(clip.y_axis.xyz, device));
        // Negative radii subtract the inner rounded box of an outline.
        let exclude = clip.x_axis.w < 0.0;
        let radius = abs(clip.x_axis.w);
        if (radius > 0.0) {
            let pixels_per_local = clip.y_axis.w;
            let continuous = pixels_per_local < 0.0;
            let edge = box_edge(local, clip.bounds, radius, continuous);
            let dx = float2(clip.x_axis.x, clip.y_axis.x);
            let dy = float2(clip.x_axis.y, clip.y_axis.y);
            let x2 = dot(dx, dx);
            let y2 = dot(dy, dy);
            let isotropic = abs(x2 - y2) + abs(dot(dx, dy)) < max(x2, y2) * 1e-3;
            float coverage_scale = abs(pixels_per_local);
            if (!isotropic && abs(edge) * coverage_scale < 1.0) {
                // Finite differences measure the edge in device pixels without
                // derivatives across fragments from different clip chains.
                let ex = box_edge(local + dx * 0.25, clip.bounds, radius, continuous) - edge;
                let ey = box_edge(local + dy * 0.25, clip.bounds, radius, continuous) - edge;
                coverage_scale = 0.25 / max(length(float2(ex, ey)), 1e-5);
            }
            opacity *= saturate(0.5 - (exclude ? -edge : edge) * coverage_scale);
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

float geometry_opacity(float2 position, uint draw_index) {
    return geometry_opacity_paint(position, draws[draw_index]);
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
    float winding = edges[base][uint(int(pixel.y) - int(shift_row.z)) & 3u];
    if (count > 0u) {
        let origin = pixel - shift_row.xy;
        let end = base + count;
        for (uint i = base + 1u; i <= end; ++i) {
            let edge = edges[i];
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
