struct StrokeVertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(linear) local: vec2f,
    @location(1) @interpolate(linear, sample) radial: vec2f,
    @location(2) @interpolate(flat) draw: u32,
}

fn stroke_project(world: vec3f, paint: Paint) -> vec3f {
    let point = vec4f(world, 1.0);
    return vec3f(dot(paint.projection[0], point), dot(paint.projection[1], point),
                 dot(paint.projection[2], point));
}

@vertex
fn stroke_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) start: vec3f,
    @location(1) end: vec3f,
) -> StrokeVertex {
    let draw = index / 12u;
    let paint = draws[draw];
    let corner = array<vec2f, 6>(
        vec2f(0., -1.), vec2f(1., -1.), vec2f(0., 1.),
        vec2f(0., 1.), vec2f(1., -1.), vec2f(1., 1.),
    )[index % 6u];
    let a = stroke_project(start, paint);
    let b = stroke_project(end, paint);
    let radius = paint.depth.w;
    var center = a;
    var radial = vec2f(0.);
    var offset: vec2f;
    if index % 12u < 6u {
        let edge = b.xy - a.xy;
        let direction = edge / max(length(edge), 1e-20);
        center = mix(a, b, corner.x);
        offset = vec2f(-direction.y, direction.x) * corner.y;
    } else {
        // One disk per node supplies round caps and joins. The two parts
        // share the same color and depth at the node in the opaque pass.
        radial = vec2f(2.0 * corner.x - 1.0, corner.y);
        offset = radial;
    }
    let local = center.xy + radius * offset;
    let xy = vec3f(local, 1.0);
    let position = vec4f(dot(paint.radial[0].xyz, xy), dot(paint.radial[1].xyz, xy),
                         clamp(center.z, 0.0, 1.0), 1.0);
    return StrokeVertex(position, local, radial, draw);
}

@fragment
fn stroke_fragment(in: StrokeVertex) -> @location(0) vec4f {
    if dot(in.radial, in.radial) > 1.0 {
        discard;
    }
    let paint = draws[in.draw];
    let vertex = Vertex(in.position, in.local, vec2f(0.), in.draw, vec3f(0.));
    if geometry_opacity(vertex) < 1.0 {
        discard;
    }
    return stops[paint.stops.x].color;
}
