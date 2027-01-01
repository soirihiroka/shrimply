import mesh_material;
import color;
import material_noise;
import scene_geometry;

[[vk::binding(2, 1)]] SamplerState mesh_clamp_clamp;
[[vk::binding(3, 1)]] SamplerState mesh_repeat_x;
[[vk::binding(4, 1)]] SamplerState mesh_repeat_y;
[[vk::binding(5, 1)]] SamplerState mesh_repeat_xy;
[[vk::binding(6, 1)]] Texture2D<float4> mesh_texture0;
[[vk::binding(7, 1)]] Texture2D<float4> mesh_texture1;
[[vk::binding(8, 1)]] Texture2D<float4> mesh_texture2;
[[vk::binding(9, 1)]] Texture2D<float4> mesh_texture3;

float4 mesh_sample_tex(Texture2D<float4> texture, float2 uv, float2 duv_dx, float2 duv_dy, uint wrap) {
    switch (wrap & 3u) {
        case 1u: return texture.SampleGrad(mesh_repeat_x, uv, duv_dx, duv_dy);
        case 2u: return texture.SampleGrad(mesh_repeat_y, uv, duv_dx, duv_dy);
        case 3u: return texture.SampleGrad(mesh_repeat_xy, uv, duv_dx, duv_dy);
        default: return texture.SampleGrad(mesh_clamp_clamp, uv, duv_dx, duv_dy);
    }
}

[noinline]
float4 ika_mesh_sample(uint index, float2 uv, float2 duv_dx, float2 duv_dy, uint wrap, bool premul) {
    float4 c;
    switch (index) {
        case 0u: c = mesh_sample_tex(mesh_texture0, uv, duv_dx, duv_dy, wrap); break;
        case 1u: c = mesh_sample_tex(mesh_texture1, uv, duv_dx, duv_dy, wrap); break;
        case 2u: c = mesh_sample_tex(mesh_texture2, uv, duv_dx, duv_dy, wrap); break;
        case 3u: c = mesh_sample_tex(mesh_texture3, uv, duv_dx, duv_dy, wrap); break;
        default: return float4(0.0);
    }
    return premul ? unpremultiply_rgba(c) : c;
}

[noinline]
float ika_mesh_footprint(float3 position) {
    return max(length(ddx(position)), length(ddy(position)));
}

[noinline]
float3 ika_perlin_noise(float2 position) {
    return perlin_noise_sample(position);
}

[noinline]
float3 ika_simplex_noise(float2 position) {
    return simplex_noise_sample(position);
}

float3 cell_random(int2 cell) {
    return float3(noise_hash(cell, 0u), noise_hash(cell, 1u), noise_hash(cell, 2u));
}

float3 cell_impulse(float2 p, int2 offset) {
    int2 cell = int2(floor(p)) + offset;
    float3 seed = cell_random(cell);
    return float3(float2(cell) - p + seed.xy, seed.z);
}

[noinline]
float3 ika_white_noise(float2 position) {
    return cell_random(int2(floor(position)));
}

[noinline]
float3 ika_voronoi_noise(float2 p) {
    float3 f = float3(16., 16., 0.);
    for (int y = -2; y <= 2; ++y) {
        for (int x = -2; x <= 2; ++x) {
            float3 impulse = cell_impulse(p, int2(x, y));
            float2 delta = impulse.xy;
            float d = dot(delta, delta);
            if (d < f.x) {
                f = float3(d, f.x, impulse.z);
            } else {
                f.y = min(f.y, d);
            }
        }
    }
    return float3(sqrt(f.xy), f.z);
}

[noinline]
float3 ika_gabor_noise(float2 p) {
    float2 sum = float2(0.);
    for (int y = -2; y <= 2; ++y) {
        for (int x = -2; x <= 2; ++x) {
            float3 impulse = cell_impulse(p, int2(x, y));
            float2 delta = impulse.xy;
            float r = dot(delta, delta);
            if (r < 4.) {
                float phase = 6.28318530718 * (2. * delta.x + impulse.z);
                sum += float2(cos(phase), sin(phase)) * exp(-3.14159265359 * r);
            }
        }
    }
    return float3(sum, length(sum));
}

// Floating remainder may lower to a reciprocal multiply, returning the
// divisor at exact row boundaries. Keep mesh index arithmetic integral.
[noinline]
float ika_mesh_remainder(float a, float b) {
    if (a >= 0.0 && b >= 1.0 && a <= 16777216.0 && b <= 16777216.0
        && trunc(a) == a && trunc(b) == b)
        return float(uint(a) % uint(b));
    return fmod(a,b);
}

float3 all_noise(float2 p) {
    return ika_mesh_remainder(p.x,p.y) + ika_perlin_noise(p) + ika_simplex_noise(p) + ika_gabor_noise(p) + ika_voronoi_noise(p) + ika_white_noise(p);
}

struct MeshInput {
    [[vk::location(0)]] float3 position : POSITION0;
    [[vk::location(1)]] float2 color_pairs : TEXCOORD1;
    [[vk::location(2)]] float2 uv : TEXCOORD2;
    [[vk::location(3)]] uint draw : TEXCOORD3;
    [[vk::location(4)]] float4 normal : TEXCOORD4;
};

struct MeshVaryings {
    float4 position : SV_Position;
    [[vk::location(0)]] float3 object_position : TEXCOORD0;
    [[vk::location(1)]] float3 normal : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint draw : TEXCOORD2;
    [[vk::location(3)]] float4 smooth0 : TEXCOORD3;
    [[vk::location(4)]] float4 smooth1 : TEXCOORD4;
    [[vk::location(5)]] nointerpolation uint4 flat0 : TEXCOORD5;
    [[vk::location(6)]] nointerpolation uint4 flat1 : TEXCOORD6;
};

struct IkaMeshOutput {
    float3 position;
    float4 smooth0;
    float4 smooth1;
    uint4 flat0;
    uint4 flat1;
};

[noinline]
IkaMeshOutput ika_mesh_vertex(float3 position, float3 normal) {
    IkaMeshOutput output = {position + normal, float4(0.0), float4(0.0), uint4(0), uint4(0)};
    return output;
}

[noinline]
float4 ika_mesh_fragment(float3 position, float3 normal, bool front, float4 base,
    float4 smooth0, float4 smooth1, uint4 flat0, uint4 flat1, bool lit) {
    // Keep the sampling ABI and its resources in the generated adapter.
    return float4(base.xyz + position + normal, front || lit ? base.a : 0.0)
        + smooth0 + smooth1 + float4(flat0 + flat1)
        + ika_mesh_sample(flat0.x, position.xy, float2(0.0), float2(0.0), flat0.y, front)
        + ika_mesh_footprint(position)
        + float4(all_noise(position.xy), 0.0);
}

// Standalone export of the same Slang noise functions for procedural generators.
[shader("fragment")]
float4 mesh_noise(float2 p : TEXCOORD0) : SV_Target {
    return float4(all_noise(p), 1.0);
}

[shader("vertex")]
MeshVaryings mesh_vertex(MeshInput input, uint instance : SV_InstanceID) {
    let draw = input.draw + instance;
    let paint = draws[draw];
    IkaMeshOutput output = ika_mesh_vertex(input.position, input.normal.xyz);
    let v = float4(output.position, 1.0);
    // These three rows contain the object-to-camera transform for mesh draws.
    let view = float4(dot(paint.radial[0], v), dot(paint.radial[1], v), dot(paint.depth, v), 1.0);
    let position = float4(dot(paint.projection[0], view), dot(paint.projection[1], view),
                           dot(paint.projection[2], view), dot(paint.projection[3], view));
    if ((paint.image.x & 1u) != 0u) {
        let pairs = uint2(input.color_pairs);
        output.smooth0 = float4(pairs.x & 255u, pairs.x >> 8u, pairs.y & 255u, pairs.y >> 8u) / 255.0;
        output.smooth1.xy = input.uv;
    }
    MeshVaryings result = {position, output.position, input.normal.xyz, draw, output.smooth0, output.smooth1, output.flat0, output.flat1};
    return result;
}

float4 mesh_color(MeshVaryings input, bool front) {
    // WebGPU requires derivatives in uniform control flow before per-draw branches.
    let surface_uv_dx = ddx(input.smooth1.xy);
    let surface_uv_dy = ddy(input.smooth1.xy);
    let normal = dot(input.normal, input.normal) > 0.0 ? normalize(input.normal) : float3(0.0);
    let paint = draws[input.draw];
    let packed_tint = uint(paint.axis_opacity.y);
    let tint = float3(packed_tint & 255u, (packed_tint >> 8u) & 255u, packed_tint >> 16u) / 255.0;
    let base = stops[paint.stops.x].color;
    // Evaluate the programmable fragment hook unconditionally so its dpdx/dpdy calls remain uniform.
    let frag_color = saturate(ika_mesh_fragment(
        input.object_position,
        normal,
        front,
        base,
        input.smooth0,
        input.smooth1,
        input.flat0,
        input.flat1,
        paint.normal.w != 0.0
    ));
    if ((paint.image.x & 1u) != 0u) {
        let lit = (paint.image.x & 2u) != 0u;
        let premul = (paint.image.x & 4u) != 0u;
        float4 surface = input.smooth0;
        if (paint.image.y != 0u) {
            let full_rect = all(paint.normal.xy == float2(0.0)) && all(paint.normal.zw == float2(1.0));
            if (paint.image.y == 2u) {
                let uv = float2(wrap_texture_coordinate(input.smooth1.x, paint.image.z),
                                wrap_texture_coordinate(input.smooth1.y, paint.image.w));
                let atlas_uv = paint.normal.xy + uv * paint.normal.zw;
                uint width, height;
                mesh_texture0.GetDimensions(width, height);
                let size = int2(width, height);
                let texel = mesh_texture0.Load(int3(clamp(int2(atlas_uv * float2(size)), int2(0), size - 1), 0));
                surface *= premul ? unpremultiply_rgba(texel) : texel;
            } else if (full_rect && paint.image.z != 1u && paint.image.w != 1u) {
                let wrap = (paint.image.z == 2u ? 1u : 0u) | (paint.image.w == 2u ? 2u : 0u);
                surface *= ika_mesh_sample(0u, input.smooth1.xy, surface_uv_dx, surface_uv_dy, wrap, premul);
            } else {
                let uv = float2(wrap_texture_coordinate(input.smooth1.x, paint.image.z),
                                wrap_texture_coordinate(input.smooth1.y, paint.image.w));
                let atlas_uv = paint.normal.xy + uv * paint.normal.zw;
                // Packed sub-rect atlases have no gutters; clamp to mip 0 to prevent tile bleeding.
                let dx = full_rect ? surface_uv_dx : float2(0.0);
                let dy = full_rect ? surface_uv_dy : float2(0.0);
                surface *= ika_mesh_sample(0u, atlas_uv, dx, dy, 0u, premul);
            }
        }
        if (paint.axis_opacity.x >= 0.0)
            surface.a = step(paint.axis_opacity.x, surface.a);
        var rgb = linear_to_srgb_rgb(saturate(surface.rgb * tint));
        if (lit) {
            let r0 = paint.radial[0].xyz;
            let r1 = paint.radial[1].xyz;
            let r2 = paint.depth.xyz;
            // Cofactor matrix equals det(M) * inv(transpose(M)), preserving normals under non-uniform scale.
            let c0 = cross(r1, r2);
            let c1 = cross(r2, r0);
            let c2 = cross(r0, r1);
            let cam_n = float3(
                dot(c0, input.normal),
                dot(c1, input.normal),
                dot(c2, input.normal)
            );
            let n = dot(cam_n, cam_n) > 0.0 ? normalize(cam_n) : normal;
            let light = normalize(float3(-0.5, 0.65, 1.0));
            rgb *= 0.45 + 0.55 * abs(dot(n, light));
        }
        let alpha = surface.a * geometry_opacity(input.position.xy, input.draw);
        return float4(rgb * alpha, alpha);
    }
    let alpha = frag_color.a * geometry_opacity(input.position.xy, input.draw);
    if (packed_tint == 0xffffffu)
        return float4(frag_color.rgb * alpha, alpha);
    let linear = float3(srgb_to_linear_channel(frag_color.r), srgb_to_linear_channel(frag_color.g), srgb_to_linear_channel(frag_color.b));
    return float4(linear_to_srgb_rgb(linear * tint) * alpha, alpha);
}

[shader("fragment")]
float4 mesh_opaque(MeshVaryings input, bool front : SV_IsFrontFace) : SV_Target {
    return spatial_opaque_color(mesh_color(input, front));
}

[shader("fragment")]
Transparency mesh_translucent(MeshVaryings input, bool front : SV_IsFrontFace) {
    return spatial_translucent_color(mesh_color(input, front), input.position.z);
}
