fn straight(color: vec4f) -> vec4f {
    if color.a == 0.0 { return vec4f(0.0); }
    return vec4f(color.rgb / color.a, color.a);
}

fn svg_linear(rgb: vec3f) -> vec3f {
    return select(
        pow((rgb + 0.055) / 1.055, vec3f(2.4)),
        rgb / 12.92,
        rgb <= vec3f(0.04045),
    );
}

fn svg_srgb(rgb: vec3f) -> vec3f {
    return select(
        1.055 * pow(rgb, vec3f(1.0 / 2.4)) - 0.055,
        rgb * 12.92,
        rgb <= vec3f(0.0031308),
    );
}

fn gaussian_axis(
    source: texture_2d<f32>, source_sampler: sampler, uv: vec2f, sigma: f32,
    axis: vec2f, linear: bool, extend_edges: bool,
) -> vec4f {
    if sigma <= 0.0 {
        return textureSampleLevel(source, source_sampler, uv, 0.0);
    }
    let dimension = vec2f(textureDimensions(source));
    let direction = axis / dimension;
    let radius = ceil(3.0 * sigma);
    // Wide shadows sample proportionally farther apart while retaining a
    // bounded pair of passes. Ordinary radii sample every covered pixel.
    let step = max(radius / 24.0, 1.0);
    let taps = i32(ceil(radius / step));
    var total = vec4f(0.0);
    var weight_sum = 0.0;
    for (var i = -taps; i <= taps; i++) {
        let offset = f32(i) * step;
        let normalized = offset / sigma;
        let weight = exp(-0.5 * normalized * normalized);
        let sample_uv = uv + direction * offset;
        weight_sum += weight;
        if extend_edges || (all(sample_uv >= vec2f(0.0)) && all(sample_uv < vec2f(1.0))) {
            var premul = textureSampleLevel(source, source_sampler, sample_uv, 0.0);
            if linear {
                let color = straight(premul);
                premul = vec4f(svg_linear(clamp(color.rgb, vec3f(0.), vec3f(1.))) * color.a, color.a);
            }
            total += premul * weight;
        }
    }
    let premul = total / weight_sum;
    if linear {
        let color = straight(premul);
        return vec4f(svg_srgb(clamp(color.rgb, vec3f(0.), vec3f(1.))) * color.a, color.a);
    }
    return premul;
}
