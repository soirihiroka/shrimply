fn paper_strands(local: vec2f, pixel_size: f32, spacing: f32, seed: u32) -> f32 {
    let pixel = pixel_size / spacing;
    let detail = 1.0 - smoothstep(0.39, 0.58, pixel);
    if detail <= 0.0 {
        return 0.0;
    }

    let position = local / spacing;
    let first = vec2i(floor(position - 0.5));
    let footprint = max(pixel * 0.5, 0.0001);
    var fibers = 0.0;
    for (var y = 0; y < 2; y += 1) {
        for (var x = 0; x < 2; x += 1) {
            let cell = first + vec2i(x, y);
            let hash = ika_noise_hash(cell, seed);
            // An excluded center is at least one cell away. Even at the
            // largest filter radius, jitter, length, and width stay inside that limit.
            let jitter = vec2f(hash, fract(hash * 251.0)) - 0.5;
            let delta = position - (vec2f(cell) + 0.5 + 0.40 * jitter);
            let angle = fract(hash * 139.0) * 6.2831853;
            let axis = vec2f(cos(angle), sin(angle));
            let across = vec2f(-axis.y, axis.x);
            let t = dot(delta, axis);
            let half_length = 0.12 + 0.25 * fract(hash * 47.0);
            let radius = 0.017 + 0.027 * fract(hash * 73.0);
            let taper = 1.0 - 0.75 * smoothstep(0.45 * half_length, half_length, abs(t));
            let centerline = min(abs(t), half_length);
            let bend = (fract(hash * 103.0) - 0.5) * centerline * centerline;
            let cross_distance = abs(dot(delta, across) - bend);
            let half_width = radius * taper;
            let crossed = min(2.0 * half_width, footprint + half_width - cross_distance);
            let across_coverage = clamp(crossed / (2.0 * footprint), 0.0, 1.0);
            let end_coverage = clamp(0.5 + (half_length - abs(t)) / (2.0 * footprint), 0.0, 1.0);
            let shade = 0.28 - 0.85 * fract(hash * 199.0);
            fibers += shade * across_coverage * end_coverage;
        }
    }
    return fibers * detail;
}

fn paper_texture(local: vec2f, pixel_size: f32, seed: u32) -> f32 {
    let salt = seed * 0x9e3779b9u;
    let long = paper_strands(local, pixel_size, 2.7, salt ^ 17u);
    let fine = paper_strands(local, pixel_size, 1.3, salt ^ 43u);
    let cell_size = 1.35;
    let detail = 1.0 - smoothstep(0.42, 1.1, pixel_size / cell_size);
    var grain = 0.0;
    if detail > 0.0 {
        grain = detail * ika_gradient_noise(local / cell_size + vec2f(0.29, 0.37), salt ^ 83u, true);
    }
    return 0.33 * long + 0.20 * fine + 0.045 * grain;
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
    let seed = clamp(settings.z, 0.0, 16777215.0);
    let key = u32(seed);
    let blend = fract(seed);
    var pattern = paper_texture(local, pixel_size, key);
    if blend > 0.0 {
        pattern = mix(pattern, paper_texture(local, pixel_size, key + 1u), smoothstep(0.0, 1.0, blend));
    }
    let relief = grain * pattern;
    let range = select(color.rgb, vec3f(1.0) - color.rgb, relief > 0.0);
    return vec4f(color.rgb + relief * range, color.a);
}
