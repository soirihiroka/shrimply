import scene_geometry;
import raster;
import color;
import ika_types;
#include "scene_vertex.slang"

float3 pixel_area_subpixel(float2 position, float2 range, float2 shift, bool vertical, bool even_odd) {
    let origin = floor(position);
    let base = uint(round(range.x));
    let end = base + uint(round(range.y));
    let init = load_edge(base);
    float3 winding = vertical ? init.xyz : float3(init[uint(origin.y) % 4u]);
    let o_r = origin - shift;
    let o_g = origin;
    let o_b = origin + shift;
    for (uint i = base + 1u; i <= end; ++i) {
        let edge = load_edge(i);
        winding.r += edge_area(edge.xy - o_r, edge.zw - o_r);
        winding.g += edge_area(edge.xy - o_g, edge.zw - o_g);
        winding.b += edge_area(edge.xy - o_b, edge.zw - o_b);
    }
    return even_odd
        ? float3(1.0) - abs(2.0 * frac(winding * 0.5) - 1.0)
        : saturate(abs(winding));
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

float4 bicubic(float2 uv, bool premultiplied) {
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
            result += (premultiplied ? sample_color : premultiply_rgba(sample_color)) * weight;
        }
    }
    let alpha = clamp(result.a, 0.0, 1.0);
    return float4(clamp(result.rgb, float3(0.0), float3(alpha)), alpha);
}

float4 shade_image(float4 pixel, Paint paint, float opacity) {
    let color = pixel * opacity;
    if (paint.image.w == 0u) {
        return color;
    }
    Mat3 matrix = {paint.projection[0].xyz, paint.projection[1].xyz, paint.projection[2].xyz};
    return float4(clamp(mat3_mul(matrix, color.rgb), float3(0.0), float3(color.a)), color.a) * paint.projection[3].x;
}

// System glyphs quantize ink coverage before the layer fades.
float glyph_alpha(float2 uv, float ink_alpha) {
    let coverage = image.SampleLevel(image_sampler, uv, 0.0).r;
    let mask = round(saturate(coverage) * 255.0);
    return ceil(mask * ink_alpha) / 255.0;
}

float4 shade(Vertex input) {
    // WebGPU requires derivatives before per-fragment branches and clip discards.
    let uv_dx = ddx(input.uv);
    let uv_dy = ddy(input.uv);
    let draw = load_paint(input.draw);
    let opacity = geometry_opacity_paint(input.position.xy, draw);
    let mode = draw.image.x & 0xffu;
    let premultiplied = (draw.image.x & 0x100u) != 0u;

    // DISC_MODE, indexed quads with one shared paint for a run of circles.
    if (mode == 17u) {
        let radius = input.local.x;
        let pixels = 1.0 / max(length(float2(uv_dx.x, uv_dy.x)), length(float2(uv_dx.y, uv_dy.y)));
        let bounds = float4(-radius, -radius, radius, radius);
        let distance = box_distance_pixels(input.uv, bounds, radius, false, uv_dx, uv_dy, pixels);
        let alpha = input.local.y * saturate(0.5 - distance) * opacity;
        return float4(input.normal, 1.0) * alpha;
    }
    if (mode >= 13u && mode <= 16u) {
        let ink = load_stop(draw.stops.x).color;
        let alpha = glyph_alpha(input.uv, ink.a);
        // Captured glass label matrices act on the backdrop before clamping.
        // In light neutral glass the bias is -1 with identity gain.
        if (mode == 14u) return float4(alpha * opacity); // reverse subtract
        if (mode == 15u) {
            // Prominent glass retains 5/16 of the backdrop and adds 15/16.
            return float4(float3(0.9375), 1.0 - 0.3125) * (alpha * opacity);
        }
        if (mode == 16u && alpha > 0.0) {
            // A solid backdrop lets us reproduce a half-float compositor
            // without a second render target. Preserve coverage for clipping.
            let rgb = float3((draw.image.x >> uint3(8u, 16u, 24u)) & 255u) / 255.0;
            let a = half_channels(float3(alpha));
            let dst = half_channels(rgb);
            let composed = half_channels(half_channels(ink.rgb * a) + dst * half_channels(1.0 - a));
            return float4(composed - rgb * (1.0 - alpha), alpha) * opacity;
        }
        return float4(ink.rgb, 1.0) * (alpha * opacity);
    }
    if (mode == 7u) {
        uint width, height;
        image.GetDimensions(width, height);
        let texel = 1.0 / float2(width, height);
        // Four bilinear taps average the sixteen texels covered by one output pixel.
        // A fractional mask translation otherwise changes the bilinear
        // weights, down to just four contributing samples at half a texel.
        // Snap the footprint to the mask grid, preserving quarter-pixel
        // positioning and equal weight for all sixteen coverage samples.
        let uv = floor(input.uv * float2(width, height) + 0.5) * texel;
        let color = (
            image.SampleLevel(image_sampler, uv + texel * float2(-1.0, -1.0), 0.0)
            + image.SampleLevel(image_sampler, uv + texel * float2(1.0, -1.0), 0.0)
            + image.SampleLevel(image_sampler, uv + texel * float2(-1.0, 1.0), 0.0)
            + image.SampleLevel(image_sampler, uv + texel * float2(1.0, 1.0), 0.0)
        ) * 0.25;
        return premultiply_rgba(load_stop(draw.stops.x).color) * color.a * opacity;
    }
    if (mode == 5u) {
        return shade_image(bicubic(input.uv, premultiplied), draw, opacity);
    }
    if (mode == 4u) {
        // TRANSPARENT_BORDER keeps extrapolated mesh UVs from smearing edge texels.
        if ((draw.image.x & 0x200u) != 0u && any(input.uv != saturate(input.uv))) {
            return float4(0.0);
        }
        let sample_color = image.SampleGrad(image_sampler, input.uv, uv_dx, uv_dy);
        return shade_image(premultiplied ? sample_color : premultiply_rgba(sample_color), draw, opacity);
    }
    if (mode == 1u || mode == 2u) {
        let sample_color = image.SampleLevel(image_sampler, input.uv, 0.0);
        float4 premul = sample_color;
        if (mode == 1u && !premultiplied) {
            premul = premultiply_rgba(sample_color);
        }
        return shade_image(premul, draw, opacity);
    }

    float4 color;
    if (draw.stops.y <= draw.stops.x + 1u) {
        color = load_stop(draw.stops.x).color;
    } else {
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
            if (load_stop(mid).offset <= t) {
                lo = mid + 1u;
            } else {
                hi = mid;
            }
        }
        let a = load_stop(max(lo, draw.stops.x + 1u) - 1u);
        let b = load_stop(min(lo, draw.stops.y - 1u));
        color = a.color;
        if (a.offset < b.offset) {
            color = lerp(a.color, b.color, clamp((t - a.offset) / (b.offset - a.offset), 0.0, 1.0));
        }
    }
    if (draw.normal.w > 0.0) {
        let light = normalize(float3(-0.5, 0.65, 1.0));
        float3 normal = draw.normal.xyz;
        if (dot(input.normal, input.normal) > 0.000001) {
            normal = normalize(input.normal);
        }
        let diffuse = abs(dot(normal, light));
        let illumination = lerp(1.0, 0.45 + 0.55 * diffuse, draw.normal.w);
        color = float4(color.rgb * illumination, color.a * opacity);
    } else {
        color.a *= opacity;
    }
    if (mode == 11u || mode == 12u) {
        let cov = pixel_area_subpixel(
            input.position.xy,
            area_range(input),
            draw.projection[1].xy,
            draw.projection[1].z != 0.0,
            mode == 12u
        ) * color.a;
        let a = max(cov.r, max(cov.g, cov.b));
        let bg = draw.projection[0].rgb;
        return float4(bg * (a - cov) + color.rgb * cov, a);
    }
    if (mode == 9u || mode == 10u) {
        color.a *= pixel_area(input.position.xy, area_range(input), draw.projection[2].xyz, mode == 10u);
    } else if (draw.image.x == 3u) {
        color.a *= image.SampleLevel(image_sampler, input.uv, 0.0).r;
    } else if (mode == 8u) {
        color.a *= image.SampleLevel(image_sampler, input.uv, 0.0).a;
    }
    return float4(color.rgb * color.a, color.a);
}

[shader("fragment")]
float4 fragment(Vertex input) : SV_Target {
    return shade(input);
}

[shader("fragment")]
float4 spatial_opaque(Vertex input) : SV_Target {
    return spatial_opaque_color(shade(input));
}

[shader("fragment")]
#ifdef IKA_WEBGL
float4 translucent(Vertex input) : SV_Target {
    let color = shade(input);
    if (color.a >= 1.0) discard;
    return color;
}
#else
Transparency translucent(Vertex input) {
    return spatial_translucent_color(shade(input), input.position.z);
}
#endif

// The paint is constant across each UI quad. Fetch it per vertex so the
// fragment shader only reads storage for pixels that actually need clipping.
struct FlatVertex {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] nointerpolation float4 color : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint2 clip_range : TEXCOORD2;
    [[vk::location(3)]] nointerpolation float opacity : TEXCOORD3;
    [[vk::location(4)]] nointerpolation uint mode : TEXCOORD4;
};

[shader("vertex")]
FlatVertex flat_vertex(GeometryVertexInput input) {
    let draw = load_paint(input.draw);
    let mode = draw.image.x;
    float4 color = float4(1.0);
    if ((mode & 0x100u) == 0u) color = load_stop(draw.stops.x).color;
    FlatVertex result = {project_vertex(input, draw).position, input.uv, color, draw.clips, draw.axis_opacity.w, mode};
    return result;
}

[shader("fragment")]
float4 flat_fragment(FlatVertex input) : SV_Target {
    let opacity = clip_opacity(input.position.xy, input.clip_range, input.opacity);
    if ((input.mode & 0x100u) != 0u) {
        return image.SampleLevel(image_sampler, input.uv, 0.0) * opacity;
    }
    float alpha = input.color.a;
    if (input.mode == 8u) {
        alpha *= image.SampleLevel(image_sampler, input.uv, 0.0).a;
    } else if (input.mode == 13u) {
        alpha = glyph_alpha(input.uv, alpha);
    }
    let a = alpha * opacity;
    return float4(input.color.rgb * a, a);
}
