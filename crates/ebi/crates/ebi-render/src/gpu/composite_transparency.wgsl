@group(0) @binding(0) var accumulated: texture_2d<f32>;
@group(0) @binding(1) var revealage: texture_2d<f32>;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let triangle = array(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
    return vec4f(triangle[index], 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2i(position.xy);
    let color = textureLoad(accumulated, pixel, 0);
    let alpha = 1.0 - textureLoad(revealage, pixel, 0).r;
    return vec4f(color.rgb * (alpha / max(color.a, 0.00001)), alpha);
}
