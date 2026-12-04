struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(linear) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) draw: u32,
}

struct Paint {
    axis_opacity: vec4<f32>,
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
    return Vertex(clip_position, local, uv, draw);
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

fn shade(in: Vertex) -> vec4<f32> {
    let draw = draws[in.draw];
    let opacity = geometry_opacity(in);

    if draw.image.x == 1u || draw.image.x == 2u {
        let sample_color = textureSampleLevel(image, image_sampler, in.uv, 0.0);
        var premul = sample_color;
        if draw.image.x == 1u {
            premul = vec4<f32>(sample_color.rgb * sample_color.a, sample_color.a);
        }
        return premul * opacity;
    }

    let t = dot(draw.axis_opacity.xyz, vec3<f32>(in.local, 1.0));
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
    let diffuse = abs(dot(draw.normal.xyz, light));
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
