fn eggshell_aggregate(local: vec2f, pixel_size: f32, spacing: f32, seed: u32) -> f32 {
    let pixel = pixel_size / spacing;
    let detail = 1.0 - smoothstep(0.47, 0.78, pixel);
    if detail <= 0.0 {
        return 0.0;
    }

    let point = local / spacing;
    let first = vec2i(floor(point - 0.5));
    let footprint = max(0.42 * pixel, 1e-4);
    var grain = 0.0;
    for (var y = 0; y < 2; y += 1) {
        for (var x = 0; x < 2; x += 1) {
            let cell = first + vec2i(x, y);
            let hash = ika_noise_hash(cell, seed);
            let center = vec2f(cell) + 0.5 + 0.54 * (vec2f(hash, fract(hash * 251.0)) - 0.5);
            let offset = point - center;
            let radius = 0.14 + 0.18 * fract(hash * 43.0);
            let facet = offset + vec2f(offset.y, -offset.x) * (fract(hash * 127.0) - 0.5);
            let edge = 0.8 * max(abs(facet.x), abs(facet.y)) + 0.23 * (abs(facet.x) + abs(facet.y));
            let coverage = 1.0 - smoothstep(radius - footprint, radius + footprint, edge);
            let light = clamp(dot(offset, vec2f(-0.6, -0.8)) / radius, -1.0, 1.0);
            let tone = fract(hash * 67.0) - 0.54;
            grain += coverage * (0.46 * light + 0.57 * tone);
        }
    }
    return grain * detail;
}

fn material(input: SurfaceInput) -> vec4f {
    let color = param(0u);
    let settings = param(1u);
    let grain = clamp(settings.x, 0.0, 1.0);
    if grain == 0.0 {
        return color;
    }

    let local = (input.local - input.bounds.xy) / clamp(settings.y, 0.01, 100.0);
    let pixel_size = max(length(dpdx(local)), length(dpdy(local)));
    let stones = eggshell_aggregate(local, pixel_size, 2.55, 19u);
    let rotated = mat2x2f(0.8, 0.6, -0.6, 0.8) * local;
    let grit = eggshell_aggregate(rotated + vec2f(0.37, 0.59), pixel_size, 1.46, 41u);

    // Low-frequency tones describe the finish beneath the individual grains.
    let broad = ika_filtered_gradient_noise(local / 42.0 + vec2f(3.8, 5.2), pixel_size / 42.0, 79u);
    let mottling = ika_filtered_gradient_noise(rotated / 14.0 + vec2f(2.7, 6.1), pixel_size / 14.0, 101u);
    let tone = 0.50 * broad + 0.17 * mottling + 0.61 * stones + 0.31 * grit;
    return ika_shade_surface(color, grain * tone);
}
