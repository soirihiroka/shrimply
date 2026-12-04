struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(linear) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) draw: u32,
    @location(3) normal: vec3<f32>,
}

struct Paint {
    axis_opacity: vec4<f32>,
    radial: array<vec4<f32>, 2>,
    depth: vec4<f32>,
    normal: vec4<f32>,
    projection: array<vec4<f32>, 4>,
    stops: vec2<u32>,
    clips: vec2<u32>,
    image: vec4<u32>,
}

struct Stop {
    color: vec4<f32>,
    offset: f32,
    padding: array<f32, 3>,
}

struct Clip {
    bounds: vec4<f32>,
    x_axis: vec4<f32>,
    y_axis: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> draws: array<Paint>;
@group(0) @binding(1) var<storage, read> stops: array<Stop>;
@group(0) @binding(2) var<storage, read> clips: array<Clip>;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) local: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) draw: u32,
    @location(4) normal: vec4<f32>,
) -> Vertex {
    let paint = draws[draw];
    let depth = clamp(dot(paint.depth.xyz, vec3<f32>(local, 1.0)), 0.0, 1.0);
    var clip_position = vec4<f32>(position.xy, depth, 1.0);
    if paint.projection[3].w != 0.0 {
        let pos = vec4<f32>(position, 1.0);
        let w = dot(paint.projection[3], pos);
        let z = clamp(dot(paint.projection[2], pos), 0.0, w);
        clip_position = vec4<f32>(dot(paint.projection[0], pos), dot(paint.projection[1], pos), z, w);
    }
    return Vertex(clip_position, local, uv, draw, normal.xyz);
}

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

fn box_edge(local: vec2f, bounds: vec4f, radius: f32, continuous: bool) -> f32 {
    let half_size = (bounds.zw - bounds.xy) * 0.5;
    let corner = clamp(radius, 0.0, max(0.0, min(half_size.x, half_size.y)));
    let inset = vec2f(corner);
    let offset = max(bounds.xy + inset - local, local - (bounds.zw - inset));
    let outer = max(offset, vec2f(0.0));
    var corner_length = 0.0;
    if continuous {
        let scale = max(outer.x, outer.y);
        if scale > 0.0 {
            let unit = outer / scale;
            corner_length = scale * sqrt(length(unit * unit));
        }
    } else {
        corner_length = length(outer);
    }
    return min(max(offset.x, offset.y), 0.0) + corner_length - corner;
}

fn geometry_opacity(in: Vertex) -> f32 {
    let draw = draws[in.draw];
    var opacity = draw.axis_opacity.w;
    for (var i = draw.clips.x; i < draw.clips.y; i++) {
        let clip = clips[i];
        let device = vec3<f32>(in.position.xy, 1.0);
        let local = vec2<f32>(dot(clip.x_axis.xyz, device), dot(clip.y_axis.xyz, device));
        if any(local < clip.bounds.xy) || any(local > clip.bounds.zw) {
            discard;
        }
        let radius = clip.x_axis.w;
        if radius > 0.0 {
            let edge = max(box_edge(local, clip.bounds, radius, clip.y_axis.w > 0.5), -radius);
            let local_per_pixel = max(length(clip.x_axis.xy), length(clip.y_axis.xy));
            opacity *= clamp(0.5 - edge / local_per_pixel, 0.0, 1.0);
            if opacity <= 0.0 {
                discard;
            }
        }
    }
    return opacity;
}

fn mitchell(distance: f32) -> f32 {
    let x = abs(distance);
    if x < 1.0 {
        return ((7.0 * x - 12.0) * x * x + 16.0 / 3.0) / 6.0;
    }
    if x < 2.0 {
        return (((-7.0 / 3.0 * x + 12.0) * x - 20.0) * x + 32.0 / 3.0) / 6.0;
    }
    return 0.0;
}

fn bicubic(uv: vec2f) -> vec4f {
    let size = vec2i(textureDimensions(image, 0));
    let position = uv * vec2f(size) - vec2f(0.5);
    let first = vec2i(floor(position));
    let offset = fract(position);
    var result = vec4f(0.0);
    for (var y = -1; y <= 2; y += 1) {
        let weight_y = mitchell(f32(y) - offset.y);
        for (var x = -1; x <= 2; x += 1) {
            let point = clamp(first + vec2i(x, y), vec2i(0), size - vec2i(1));
            let sample_color = textureLoad(image, point, 0);
            let weight = weight_y * mitchell(f32(x) - offset.x);
            result += vec4f(sample_color.rgb * sample_color.a, sample_color.a) * weight;
        }
    }
    let alpha = clamp(result.a, 0.0, 1.0);
    return vec4f(clamp(result.rgb, vec3f(0.0), vec3f(alpha)), alpha);
}

fn shade(in: Vertex) -> vec4<f32> {
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    let draw = draws[in.draw];
    let opacity = geometry_opacity(in);

    if draw.image.x == 5u {
        return bicubic(in.uv) * opacity;
    }
    if draw.image.x == 4u {
        let sample_color = textureSampleGrad(image, image_sampler, in.uv, uv_dx, uv_dy);
        return vec4f(sample_color.rgb * sample_color.a, sample_color.a) * opacity;
    }
    if draw.image.x == 1u || draw.image.x == 2u {
        let sample_color = textureSampleLevel(image, image_sampler, in.uv, 0.0);
        var premul = sample_color;
        if draw.image.x == 1u {
            premul = vec4<f32>(sample_color.rgb * sample_color.a, sample_color.a);
        }
        return premul * opacity;
    }

    let local = vec3<f32>(in.local, 1.0);
    var t = dot(draw.axis_opacity.xyz, local);
    if draw.image.z == 1u {
        let focus = vec2f(draw.radial[0].w, draw.radial[1].w);
        let point = vec2f(dot(draw.radial[0].xyz, local), dot(draw.radial[1].xyz, local)) - focus;
        let b = dot(point, focus);
        let a = 1.0 - dot(focus, focus);
        t = (b + sqrt(b * b + a * dot(point, point))) / a;
    }
    if draw.image.y == 1u {
        t = 1.0 - abs(2.0 * fract(0.5 * t) - 1.0);
    } else if draw.image.y == 2u {
        t = fract(t);
    }
    var lo = draw.stops.x;
    var hi = draw.stops.y;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if stops[mid].offset <= t {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    let a = stops[max(lo, draw.stops.x + 1u) - 1u];
    let b = stops[min(lo, draw.stops.y - 1u)];
    var color = a.color;
    if a.offset < b.offset {
        color = mix(a.color, b.color, clamp((t - a.offset) / (b.offset - a.offset), 0.0, 1.0));
    }
    let light = normalize(vec3f(-0.5, 0.65, 1.0));
    var normal = draw.normal.xyz;
    if dot(in.normal, in.normal) > 0.000001 {
        normal = normalize(in.normal);
    }
    let diffuse = abs(dot(normal, light));
    let illumination = mix(1.0, 0.45 + 0.55 * diffuse, draw.normal.w);
    color = vec4f(color.rgb * illumination, color.a * opacity);
    if draw.image.x == 3u {
        color.a *= textureSampleLevel(image, image_sampler, in.uv, 0.0).r;
    }
    return vec4<f32>(color.rgb * color.a, color.a);
}

@fragment
fn fragment(in: Vertex) -> @location(0) vec4<f32> {
    return shade(in);
}

@fragment
fn spatial_opaque(in: Vertex) -> @location(0) vec4<f32> {
    let color = shade(in);
    if color.a < 1.0 {
        discard;
    }
    return color;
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

struct Transparency {
    @location(0) accumulated: vec4<f32>,
    @location(1) revealage: vec4<f32>,
}

@fragment
fn translucent(in: Vertex) -> Transparency {
    let color = shade(in);
    if color.a <= 0.0 || color.a >= 1.0 {
        discard;
    }
    let distance = 1.0 - in.position.z;
    let weight = 0.03 + 3.0 * distance * distance * distance;
    return Transparency(color * weight, vec4<f32>(color.a));
}
