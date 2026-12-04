struct SurfaceInput {
    uv: vec2f,
    local: vec2f,
    bounds: vec4f,
    pixel: vec2f,
}

struct SurfaceUniforms {
    parameters: array<vec4f, 6>,
    bounds: vec4f,
    viewport: vec4f,
}

@group(1) @binding(2) var<uniform> surface: SurfaceUniforms;
@group(1) @binding(3) var ika_surface_layer: texture_2d<f32>;

fn param(index: u32) -> vec4f {
    return surface.parameters[min(index, 3u)];
}

fn backdrop(pixel: vec2f) -> vec4f {
    if surface.viewport.z == 0.0 {
        return vec4f(0.0);
    }
    return textureSampleLevel(image, image_sampler, pixel * surface.viewport.xy, 0.0);
}

fn frosted_backdrop(pixel: vec2f) -> vec4f {
    if surface.viewport.w == 0.0 {
        return backdrop(pixel);
    }
    return textureSampleLevel(ika_surface_layer, image_sampler, pixel * surface.viewport.xy, 0.0);
}

// Integrate a centered periodic stripe across the pixel footprint.
fn ika_periodic_coverage(phase: f32, width: f32, footprint: f32) -> f32 {
    let center = fract(phase + 0.5 * width);
    let low = center - 0.5 * footprint;
    let high = center + 0.5 * footprint;
    let inside = (floor(high) - floor(low)) * width + min(fract(high), width) - min(fract(low), width);
    return clamp(inside / footprint, 0.0, 1.0);
}

fn ika_shade_surface(color: vec4f, tone: f32) -> vec4f {
    let range = select(color.rgb, vec3f(1.0) - color.rgb, tone > 0.0);
    return vec4f(color.rgb + tone * range, color.a);
}

fn material_color(in: Vertex) -> vec4f {
    let color = clamp(material(SurfaceInput(in.uv, in.local, surface.bounds, in.position.xy)), vec4f(0.), vec4f(1.));
    return vec4f(color.rgb * color.a, color.a);
}

@fragment
fn surface_overlay(in: Vertex) -> @location(0) vec4f {
    let color = material_color(in);
    return color * geometry_opacity(in);
}

@fragment
fn surface_backdrop(in: Vertex) -> @location(0) vec4f {
    let color = material_color(in);
    let opacity = geometry_opacity(in);
    let original = backdrop(in.position.xy);
    if opacity <= 0.0 || all(abs(color - original) < vec4f(1e-6)) {
        discard;
    }
    return mix(original, color, opacity);
}
