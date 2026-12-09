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
};

[noinline]
float3 ika_mesh_vertex(float3 position, float3 normal) {
    return position + normal;
}

[noinline]
float4 ika_mesh_fragment(float3 position, float3 normal, bool front, float4 base) {
    return float4(base.xyz + position + normal, front ? base.a : 0.0);
}

[shader("vertex")]
MeshVaryings mesh_vertex(MeshInput input) {
    let paint = draws[input.draw];
    let object = ika_mesh_vertex(input.position, input.normal.xyz);
    let v = float4(object, 1.0);
    // These three rows contain the object-to-camera transform for mesh draws.
    let view = float4(dot(paint.radial[0], v), dot(paint.radial[1], v), dot(paint.depth, v), 1.0);
    let position = float4(dot(paint.projection[0], view), dot(paint.projection[1], view),
                           dot(paint.projection[2], view), dot(paint.projection[3], view));
    MeshVaryings result = {position, object, input.normal.xyz, input.draw};
    return result;
}

float4 mesh_color(MeshVaryings input, bool front) {
    let normal = dot(input.normal, input.normal) > 0.0 ? normalize(input.normal) : float3(0.0);
    let base = stops[draws[input.draw].stops.x].color;
    let color = saturate(ika_mesh_fragment(input.object_position, normal, front, base));
    let alpha = color.a * geometry_opacity(input.position.xy, input.draw);
    return float4(color.rgb * alpha, alpha);
}

[shader("fragment")]
float4 mesh_opaque(MeshVaryings input, bool front : SV_IsFrontFace) : SV_Target {
    let color = mesh_color(input, front);
    if (color.a < 1.0) {
        discard;
    }
    return color;
}

struct MeshTransparency {
    float4 accumulated : SV_Target0;
    float4 revealage : SV_Target1;
};

[shader("fragment")]
MeshTransparency mesh_translucent(MeshVaryings input, bool front : SV_IsFrontFace) {
    let color = mesh_color(input, front);
    if (color.a <= 0.0 || color.a >= 1.0) {
        discard;
    }
    let distance = 1.0 - input.position.z;
    let weight = 0.03 + 3.0 * distance * distance * distance;
    MeshTransparency result = {color * weight, float4(color.a)};
    return result;
}
