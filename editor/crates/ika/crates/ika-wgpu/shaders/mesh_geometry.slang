import mesh_material;
import material_noise;
import scene_geometry;

[[vk::binding(2, 1)]] SamplerState mesh_linear;
[[vk::binding(3, 1)]] SamplerState mesh_repeat_x;
[[vk::binding(4, 1)]] Texture2D<float4> mesh_texture0;
[[vk::binding(5, 1)]] Texture2D<float4> mesh_texture1;
[[vk::binding(6, 1)]] Texture2D<float4> mesh_texture2;
[[vk::binding(7, 1)]] Texture2D<float4> mesh_texture3;

float4 mesh_sample(Texture2D<float4> texture, float2 uv, bool repeat_x) {
    if (repeat_x) {
        return texture.SampleLevel(mesh_repeat_x, uv, 0.0);
    }
    return texture.SampleLevel(mesh_linear, uv, 0.0);
}

[noinline]
float4 ika_mesh_sample(uint index, float2 uv, bool repeat_x) {
    switch (index) {
        case 0: return mesh_sample(mesh_texture0, uv, repeat_x);
        case 1: return mesh_sample(mesh_texture1, uv, repeat_x);
        case 2: return mesh_sample(mesh_texture2, uv, repeat_x);
        case 3: return mesh_sample(mesh_texture3, uv, repeat_x);
        default: return float4(0.0);
    }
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
        + ika_mesh_sample(flat0.x, position.xy, front) + ika_mesh_footprint(position)
        + float4(ika_perlin_noise(position.xy) + ika_simplex_noise(position.xy), 0.0);
}

[shader("vertex")]
MeshVaryings mesh_vertex(MeshInput input) {
    let paint = draws[input.draw];
    IkaMeshOutput output = ika_mesh_vertex(input.position, input.normal.xyz);
    let v = float4(output.position, 1.0);
    // These three rows contain the object-to-camera transform for mesh draws.
    let view = float4(dot(paint.radial[0], v), dot(paint.radial[1], v), dot(paint.depth, v), 1.0);
    let position = float4(dot(paint.projection[0], view), dot(paint.projection[1], view),
                           dot(paint.projection[2], view), dot(paint.projection[3], view));
    if (paint.image.x != 0u) {
        let pairs = uint2(input.color_pairs);
        output.smooth0 = float4(pairs.x & 255u, pairs.x >> 8u, pairs.y & 255u, pairs.y >> 8u) / 255.0;
        output.smooth1.xy = input.uv;
    }
    MeshVaryings result = {position, output.position, input.normal.xyz, input.draw, output.smooth0, output.smooth1, output.flat0, output.flat1};
    return result;
}

float4 mesh_color(MeshVaryings input, bool front) {
    let normal = dot(input.normal, input.normal) > 0.0 ? normalize(input.normal) : float3(0.0);
    let paint = draws[input.draw];
    if (paint.image.x != 0u) {
        float4 surface = input.smooth0;
        if (paint.image.y != 0u) {
            let uv = float2(wrap_texture_coordinate(input.smooth1.x, paint.image.z),
                            wrap_texture_coordinate(input.smooth1.y, paint.image.w));
            let atlas_uv = paint.normal.xy + uv * paint.normal.zw;
            if (paint.image.y == 2u) {
                uint width, height;
                mesh_texture0.GetDimensions(width, height);
                let size = int2(width, height);
                surface *= mesh_texture0.Load(int3(clamp(int2(atlas_uv * float2(size)), int2(0), size - 1), 0));
            } else {
                surface *= ika_mesh_sample(0u, atlas_uv, false);
            }
        }
        if (paint.axis_opacity.x >= 0.0)
            surface.a = step(paint.axis_opacity.x, surface.a);
        let alpha = surface.a * geometry_opacity(input.position.xy, input.draw);
        return float4(linear_to_srgb_rgb(saturate(surface.rgb)) * alpha, alpha);
    }
    let base = stops[paint.stops.x].color;
    let color = saturate(ika_mesh_fragment(input.object_position, normal, front, base, input.smooth0, input.smooth1, input.flat0, input.flat1, paint.normal.w != 0.0));
    let alpha = color.a * geometry_opacity(input.position.xy, input.draw);
    return float4(color.rgb * alpha, alpha);
}

[shader("fragment")]
float4 mesh_opaque(MeshVaryings input, bool front : SV_IsFrontFace) : SV_Target {
    return spatial_opaque_color(mesh_color(input, front));
}

[shader("fragment")]
Transparency mesh_translucent(MeshVaryings input, bool front : SV_IsFrontFace) {
    return spatial_translucent_color(mesh_color(input, front), input.position.z);
}
