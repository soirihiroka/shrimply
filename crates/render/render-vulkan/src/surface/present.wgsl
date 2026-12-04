struct Placement {
    rect: vec4f,
    viewport: vec2f,
    rotation: u32,
    premultiplied: u32,
}

var<immediate> placement: Placement;
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Vertex {
    let xy = vec2f(f32(index & 1u), f32(index >> 1u));
    let screen = (placement.rect.xy + placement.rect.zw * xy) / placement.viewport;
    var uv = xy;
    switch placement.rotation {
        case 1u: { uv = vec2f(xy.y, 1.0 - xy.x); }
        case 2u: { uv = 1.0 - xy; }
        case 3u: { uv = vec2f(1.0 - xy.y, xy.x); }
        default: {}
    }
    return Vertex(vec4f(2.0 * screen - 1.0, 0.0, 1.0), uv);
}

@fragment
fn fragment(input: Vertex) -> @location(0) vec4f {
    let pixel = textureSample(picture, picture_sampler, input.uv);
    if placement.premultiplied != 0u {
        return pixel;
    }
    return vec4f(pixel.rgb * pixel.a, pixel.a);
}
