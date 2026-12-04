struct BlurInput {
    parameters_and_bounds: array<vec4f, 7>,
    viewport: vec4f,
}

struct BlurVertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) axis: u32,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@group(0) @binding(2) var<uniform> input: BlurInput;

@vertex
fn vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) axis: u32) -> BlurVertex {
    let corners = array<vec2f, 3>(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
    return BlurVertex(vec4f(corners[index], 0., 1.), axis);
}

@fragment
fn fragment(pixel: BlurVertex) -> @location(0) vec4f {
    let uv = pixel.position.xy / vec2f(textureDimensions(source));
    let axis = select(vec2f(1., 0.), vec2f(0., 1.), pixel.axis == 1u);
    return gaussian_axis(source, source_sampler, uv, input.viewport.w, axis, false, true);
}
