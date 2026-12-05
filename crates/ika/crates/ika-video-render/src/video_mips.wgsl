struct Varying {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex fn vertex(@builtin(vertex_index) index: u32) -> Varying {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Varying(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

@group(0) @binding(0) var pixels: texture_2d<f32>;
@group(0) @binding(1) var linear_filter: sampler;

@fragment fn fragment(input: Varying) -> @location(0) vec4f {
    return textureSample(pixels, linear_filter, input.uv);
}
