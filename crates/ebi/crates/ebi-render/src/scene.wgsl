struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) draw: u32,
}

struct Paint {
    axis_opacity: vec4<f32>,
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
    @location(0) position: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) draw: u32,
) -> Vertex {
    return Vertex(vec4<f32>(position, 0.0, 1.0), local, uv, draw);
}

@fragment
fn fragment(in: Vertex) -> @location(0) vec4<f32> {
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
            let inset = vec2f(radius);
            let nearest = clamp(local, clip.bounds.xy + inset, clip.bounds.zw - inset);
            let local_per_pixel = max(length(clip.x_axis.xy), length(clip.y_axis.xy));
            opacity *= clamp(0.5 + (radius - distance(local, nearest)) / local_per_pixel, 0.0, 1.0);
            if opacity <= 0.0 {
                discard;
            }
        }
    }

    if draw.image.x != 0u {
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
    color.a *= opacity;
    return vec4<f32>(color.rgb * color.a, color.a);
}
