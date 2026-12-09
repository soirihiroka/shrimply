import scene_geometry;

struct MeshInput {
    [[vk::location(0)]] float3 position : POSITION0;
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
    return float4(base.xyz + position + normal, front || lit ? base.a : 0.0)
        + smooth0 + smooth1 + float4(flat0 + flat1);
}

[shader("vertex")]
MeshVaryings mesh_vertex(MeshInput input) {
    let paint = draws[input.draw];
    let output = ika_mesh_vertex(input.position, input.normal.xyz);
    let v = float4(output.position, 1.0);
    // These three rows contain the object-to-camera transform for mesh draws.
    let view = float4(dot(paint.radial[0], v), dot(paint.radial[1], v), dot(paint.depth, v), 1.0);
    let position = float4(dot(paint.projection[0], view), dot(paint.projection[1], view),
                           dot(paint.projection[2], view), dot(paint.projection[3], view));
    MeshVaryings result = {position, output.position, input.normal.xyz, input.draw, output.smooth0, output.smooth1, output.flat0, output.flat1};
    return result;
}

float4 mesh_color(MeshVaryings input, bool front) {
    let normal = dot(input.normal, input.normal) > 0.0 ? normalize(input.normal) : float3(0.0);
    let paint = draws[input.draw];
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
