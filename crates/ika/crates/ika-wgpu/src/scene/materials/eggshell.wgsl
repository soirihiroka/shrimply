fn paper_tooth(point: vec2f, pixel_size: f32, cell_size: f32, channel: u32) -> f32 {
    let detail = 1.0 - smoothstep(0.38, 1.05, pixel_size / cell_size);
    if detail <= 0.0 {
        return 0.0;
    }
    return ika_gradient_noise(point / cell_size, channel, true) * detail;
}

fn paper_fibers(local: vec2f, pixel_size: f32) -> f32 {
    const spacing = 2.2;
    // Keep the filtered fiber inside the four sampled cells at every zoom.
    let detail = 1.0 - smoothstep(1.15, 1.65, pixel_size);
    if detail <= 0.0 {
        return 0.0;
    }

    let position = local / spacing;
    let first = vec2i(floor(position - 0.5));
    let footprint = max(pixel_size * 0.5, 0.001);
    var coverage = 0.0;
    for (var y = 0; y < 2; y += 1) {
        for (var x = 0; x < 2; x += 1) {
            let cell = first + vec2i(x, y);
            let hash = ika_noise_hash(cell, 11u);
            let jitter = vec2f(hash, fract(hash * 251.0)) - 0.5;
            let center = vec2f(cell) + 0.5 + 0.65 * jitter;
            let delta = (position - center) * spacing;
            let angle = fract(hash * 139.0) * 6.2831853;
            let axis = vec2f(cos(angle), sin(angle));
            let half_length = 0.11 + 0.33 * fract(hash * 47.0);
            let closest = clamp(dot(delta, axis), -half_length, half_length) * axis;
            let radius = 0.07 + 0.12 * fract(hash * 73.0);
            let distance = length(delta - closest);
            let edge = 1.0 - smoothstep(max(radius - footprint, 0.0), radius + footprint, distance);
            let opacity = (0.20 + 0.80 * fract(hash * 199.0)) * min(1.0, radius / footprint);
            coverage = max(coverage, opacity * edge);
        }
    }
    return coverage * detail;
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

    // Short-range surface relief with individual fragments of pulp.
    let tooth = paper_tooth(local, pixel_size, 2.1, 1u);
    let fine = paper_tooth(local, pixel_size, 0.95, 2u);
    let fibers = paper_fibers(local, pixel_size);
    let relief = grain * (0.23 * tooth + 0.13 * fine - 0.27 * fibers);
    let range = select(color.rgb, vec3f(1.0) - color.rgb, relief > 0.0);
    return vec4f(color.rgb + relief * range, color.a);
}
