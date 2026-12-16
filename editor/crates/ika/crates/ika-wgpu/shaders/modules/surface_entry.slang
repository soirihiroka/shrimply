#include "scene_vertex.slang"

float4 material_color(Vertex input, bool is_area) {
    let uv = is_area
        ? (input.local - surface.bounds.xy) / max(surface.bounds.zw - surface.bounds.xy, float2(1e-6))
        : input.uv;
    SurfaceInput surface_input = {uv, input.local, surface.bounds, input.position.xy};
    let color = clamp(material(surface_input), float4(0.), float4(1.));
    return float4(color.rgb * color.a, color.a);
}

float surface_opacity(Vertex input, uint mode) {
    let opacity = geometry_opacity(input.position.xy, input.draw);
    if (mode == 9u || mode == 10u) {
        return opacity * pixel_area(input.position.xy, area_range(input), load_paint(input.draw).projection[2].xyz, mode == 10u);
    }
    return opacity;
}

[shader("fragment")]
float4 surface_overlay(Vertex input) : SV_Target {
    let mode = load_paint(input.draw).image.x & 0xffu;
    let color = material_color(input, mode == 9u || mode == 10u);
    return color * surface_opacity(input, mode);
}

[shader("fragment")]
float4 surface_backdrop(Vertex input) : SV_Target {
#ifdef IKA_SHADOW
    return capsule_color(input, geometry_opacity(input.position.xy, input.draw));
#else
    let mode = load_paint(input.draw).image.x & 0xffu;
    let color = material_color(input, mode == 9u || mode == 10u);
    let opacity = surface_opacity(input, mode);
    let original = backdrop(input.position.xy);
    if (opacity <= 0.0 || all(abs(color - original) < float4(1e-6))) {
        discard;
    }
    return lerp(original, color, opacity);
#endif
}
