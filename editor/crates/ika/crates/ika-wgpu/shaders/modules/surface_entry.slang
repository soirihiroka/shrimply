#include "scene_vertex.slang"

float4 material_color(Vertex input) {
    SurfaceInput surface_input = {input.uv, input.local, surface.bounds, input.position.xy};
    let color = clamp(material(surface_input), float4(0.), float4(1.));
    return float4(color.rgb * color.a, color.a);
}

[shader("fragment")]
float4 surface_overlay(Vertex input) : SV_Target {
    let color = material_color(input);
    return color * geometry_opacity(input.position.xy, input.draw);
}

[shader("fragment")]
float4 surface_backdrop(Vertex input) : SV_Target {
    let color = material_color(input);
    let opacity = geometry_opacity(input.position.xy, input.draw);
    let original = backdrop(input.position.xy);
    if (opacity <= 0.0 || all(abs(color - original) < float4(1e-6))) {
        discard;
    }
    return lerp(original, color, opacity);
}
