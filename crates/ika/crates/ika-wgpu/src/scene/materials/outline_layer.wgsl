// Draw the original controls over an accent-tinted Gaussian halo.
fn outline_layer(uv: vec2f, sigma: f32, alpha_gain: f32, tint: vec4f) -> vec4f {
    let size = vec2i(textureDimensions(ika_surface_layer));
    let source = textureSampleLevel(ika_surface_layer, image_sampler, uv, 0.0);
    if sigma <= 0.0 || alpha_gain <= 0.0 || tint.a <= 0.0 || source.a >= 1.0 {
        return source;
    }
    let center = vec2i(uv * vec2f(size));
    let radius = i32(ceil(3.0 * sigma));
    let coefficient = -0.5 / (sigma * sigma);
    var alpha = 0.0;
    var total = 0.0;
    for (var y = -radius; y <= radius; y += 1) {
        for (var x = -radius; x <= radius; x += 1) {
            let delta = vec2i(x, y);
            let point = center + delta;
            let weight = exp(f32(x * x + y * y) * coefficient);
            total += weight;
            if all(point >= vec2i(0)) && all(point < size) {
                alpha += textureLoad(ika_surface_layer, point, 0).a * weight;
            }
        }
    }
    let halo = min(alpha / total * alpha_gain, 1.0) * tint.a * (1.0 - source.a);
    return source + vec4f(tint.rgb * halo, halo);
}
