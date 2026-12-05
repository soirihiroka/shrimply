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
[[vk::binding(0, 1)]] Texture2D<float4> image;
[[vk::binding(1, 1)]] SamplerState image_sampler;

struct GeometryVertexInput {
    [[vk::location(0)]] float3 position : POSITION0;
    [[vk::location(1)]] float2 local : TEXCOORD1;
    [[vk::location(2)]] float2 uv : TEXCOORD2;
    [[vk::location(3)]] uint draw : TEXCOORD3;
    [[vk::location(4)]] float4 normal : TEXCOORD4;
};

[shader("vertex")]
Vertex vertex(GeometryVertexInput input) {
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
    let outer = max(offset, float2(0.0));
    float corner_length = 0.0;
    if (continuous) {
        let scale = max(outer.x, outer.y);
        if (scale > 0.0) {
            let unit = outer / scale;
            corner_length = scale * sqrt(length(unit * unit));
        }
    } else {
        corner_length = length(outer);
    }
    return min(max(offset.x, offset.y), 0.0) + corner_length - corner;
}

float geometry_opacity(Vertex input) {
    let draw = draws[input.draw];
    float opacity = draw.axis_opacity.w;
    for (uint i = draw.clips.x; i < draw.clips.y; i++) {
        let clip = clips[i];
        let device = float3(input.position.xy, 1.0);
        let local = float2(dot(clip.x_axis.xyz, device), dot(clip.y_axis.xyz, device));
        if (any(local < clip.bounds.xy) || any(local > clip.bounds.zw)) {
            discard;
        }
        let radius = clip.x_axis.w;
        if (radius > 0.0) {
            let edge = max(box_edge(local, clip.bounds, radius, clip.y_axis.w > 0.5), -radius);
            let local_per_pixel = max(length(clip.x_axis.xy), length(clip.y_axis.xy));
            opacity *= clamp(0.5 - edge / local_per_pixel, 0.0, 1.0);
            if (opacity <= 0.0) {
                discard;
            }
        }
    }
    return opacity;
}

float mitchell(float distance) {
    let x = abs(distance);
    if (x < 1.0) {
        return ((7.0 * x - 12.0) * x * x + 16.0 / 3.0) / 6.0;
    }
    if (x < 2.0) {
        return (((-7.0 / 3.0 * x + 12.0) * x - 20.0) * x + 32.0 / 3.0) / 6.0;
    }
    return 0.0;
}

float4 bicubic(float2 uv) {
    uint width, height;
    image.GetDimensions(width, height);
    let size = int2(width, height);
    let position = uv * float2(size) - float2(0.5);
    let first = int2(floor(position));
    let offset = frac(position);
    float4 result = float4(0.0);
    for (int y = -1; y <= 2; y += 1) {
        let weight_y = mitchell(float(y) - offset.y);
        for (int x = -1; x <= 2; x += 1) {
            let point = clamp(first + int2(x, y), int2(0), size - int2(1));
            let sample_color = image.Load(int3(point, 0));
            let weight = weight_y * mitchell(float(x) - offset.x);
            result += float4(sample_color.rgb * sample_color.a, sample_color.a) * weight;
        }
    }
    let alpha = clamp(result.a, 0.0, 1.0);
    return float4(clamp(result.rgb, float3(0.0), float3(alpha)), alpha);
}

float4 shade(Vertex input) {
    let uv_dx = ddx(input.uv);
    let uv_dy = ddy(input.uv);
    let draw = draws[input.draw];
    let opacity = geometry_opacity(input);

    if (draw.image.x == 5u) {
        return bicubic(input.uv) * opacity;
    }
    if (draw.image.x == 4u) {
        let sample_color = image.SampleGrad(image_sampler, input.uv, uv_dx, uv_dy);
        return float4(sample_color.rgb * sample_color.a, sample_color.a) * opacity;
    }
    if (draw.image.x == 1u || draw.image.x == 2u) {
        let sample_color = image.SampleLevel(image_sampler, input.uv, 0.0);
        float4 premul = sample_color;
        if (draw.image.x == 1u) {
            premul = float4(sample_color.rgb * sample_color.a, sample_color.a);
        }
        return premul * opacity;
    }

    let local = float3(input.local, 1.0);
    float t = dot(draw.axis_opacity.xyz, local);
    if (draw.image.z == 1u) {
        let focus = float2(draw.radial[0].w, draw.radial[1].w);
        let point = float2(dot(draw.radial[0].xyz, local), dot(draw.radial[1].xyz, local)) - focus;
        let b = dot(point, focus);
        let a = 1.0 - dot(focus, focus);
        t = (b + sqrt(b * b + a * dot(point, point))) / a;
    }
    if (draw.image.y == 1u) {
        t = 1.0 - abs(2.0 * frac(0.5 * t) - 1.0);
    } else if (draw.image.y == 2u) {
        t = frac(t);
    }
    uint lo = draw.stops.x;
    uint hi = draw.stops.y;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (stops[mid].offset <= t) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    let a = stops[max(lo, draw.stops.x + 1u) - 1u];
    let b = stops[min(lo, draw.stops.y - 1u)];
    float4 color = a.color;
    if (a.offset < b.offset) {
        color = lerp(a.color, b.color, clamp((t - a.offset) / (b.offset - a.offset), 0.0, 1.0));
    }
    let light = normalize(float3(-0.5, 0.65, 1.0));
    float3 normal = draw.normal.xyz;
    if (dot(input.normal, input.normal) > 0.000001) {
        normal = normalize(input.normal);
    }
    let diffuse = abs(dot(normal, light));
    let illumination = lerp(1.0, 0.45 + 0.55 * diffuse, draw.normal.w);
    color = float4(color.rgb * illumination, color.a * opacity);
    if (draw.image.x == 3u) {
        color.a *= image.SampleLevel(image_sampler, input.uv, 0.0).r;
    }
    return float4(color.rgb * color.a, color.a);
}

[shader("fragment")]
float4 fragment(Vertex input) : SV_Target {
    return shade(input);
}

[shader("fragment")]
float4 spatial_opaque(Vertex input) : SV_Target {
    let color = shade(input);
    if (color.a < 1.0) {
        discard;
    }
    return color;
}

struct Transparency {
    float4 accumulated : SV_Target0;
    float4 revealage : SV_Target1;
};

[shader("fragment")]
Transparency translucent(Vertex input) {
    let color = shade(input);
    if (color.a <= 0.0 || color.a >= 1.0) {
        discard;
    }
    let distance = 1.0 - input.position.z;
    let weight = 0.03 + 3.0 * distance * distance * distance;
    Transparency result = {color * weight, float4(color.a)};
    return result;
}
