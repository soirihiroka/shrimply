import scene_geometry;

struct StrokeVertex {
    float4 position : SV_Position;
    [[vk::location(0)]]
#ifndef IKA_WEBGL
    sample
#endif
    float2 radial : TEXCOORD0;
    [[vk::location(1)]] nointerpolation uint draw : TEXCOORD1;
};

float3 stroke_project(float3 world, Paint paint) {
    let point = float4(world, 1.0);
    return float3(dot(paint.projection[0], point), dot(paint.projection[1], point),
                  dot(paint.projection[2], point));
}

[shader("vertex")]
StrokeVertex stroke_vertex(
    uint index : SV_VertexID,
    [[vk::location(0)]] float3 start : POSITION0,
    [[vk::location(1)]] float3 end : POSITION1
) {
    let draw = index / 12u;
    let paint = load_paint(draw);
    static const float2 corners[6] = {float2(0., -1.), float2(1., -1.), float2(0., 1.),
                   float2(0., 1.), float2(1., -1.), float2(1., 1.)};
    let corner = corners[index % 6u];
    let a = stroke_project(start, paint);
    let b = stroke_project(end, paint);
    let radius = paint.depth.w;
    float3 center = a;
    float2 radial = 0.;
    float2 offset;
    if (index % 12u < 6u) {
        let edge = b.xy - a.xy;
        let direction = edge / max(length(edge), 1e-20);
        center = lerp(a, b, corner.x);
        offset = float2(-direction.y, direction.x) * corner.y;
    } else {
        // A disk at each node supplies round caps and joins.
        radial = float2(2.0 * corner.x - 1.0, corner.y);
        offset = radial;
    }
    let local = center.xy + radius * offset;
    let xy = float3(local, 1.0);
    let position = float4(dot(paint.radial[0].xyz, xy), dot(paint.radial[1].xyz, xy),
                           clamp(center.z + dot(paint.depth.xy, radius * offset), 0.0, 1.0), 1.0);
    StrokeVertex result = {position, radial, draw};
    return result;
}

[shader("fragment")]
float4 stroke_fragment(StrokeVertex input) : SV_Target {
    if (dot(input.radial, input.radial) > 1.0) {
        discard;
    }
    if (geometry_opacity(input.position.xy, input.draw) < 1.0) {
        discard;
    }
    let paint = load_paint(input.draw);
    return load_stop(paint.stops.x).color;
}
