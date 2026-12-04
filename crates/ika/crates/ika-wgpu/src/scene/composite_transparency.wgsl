@group(0) @binding(0) var accumulated: texture_multisampled_2d<f32>;
@group(0) @binding(1) var revealage: texture_multisampled_2d<f32>;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let triangle = array(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
    return vec4f(triangle[index], 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>, @builtin(sample_index) sample_index: u32) -> @location(0) vec4<f32> {
    let pixel = vec2i(position.xy);
    let color = textureLoad(accumulated, pixel, i32(sample_index));
    let alpha = 1.0 - textureLoad(revealage, pixel, i32(sample_index)).r;
    return vec4f(color.rgb * (alpha / max(color.a, 0.00001)), alpha);
}
