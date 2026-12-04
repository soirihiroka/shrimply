struct HatchPattern {
    normal: vec2f,
    footprint: mat2x2f,
    periods: f32,
    duty: f32,
    roughness: f32,
    cross: bool,
}

fn hatch_bundle(cell: vec2i, point: vec2f, offset: vec2f, pattern: HatchPattern) -> f32 {
    let turn = pattern.cross && (cell.x & 1) != (cell.y & 1);
    let base = select(pattern.normal, vec2f(-pattern.normal.y, pattern.normal.x), turn);
    let bend = (2.0 * ika_noise_hash(cell, 37u) - 1.0) * 1.45 * pattern.roughness;
    let normal = normalize(base + bend * vec2f(-base.y, base.x));
    let shift = ika_noise_hash(cell, 71u);

    // The envelope reaches zero before a corner leaves the neighborhood.
    // Warping this envelope separately keeps the ink strokes straight.
    let taper = 1.0 - smoothstep(0.18, 1.0, dot(offset, offset));
    let weight = taper * mix(1.0, 0.75 + 0.25 * shift, pattern.roughness);
    let phase = dot(point, normal) * pattern.periods + shift * pattern.roughness;
    let footprint = max(length(pattern.footprint * normal), 1e-4);
    let resolved = ika_periodic_coverage(phase, pattern.duty, footprint);
    // Fade unresolved lines to their mean coverage to avoid moiré.
    return weight * mix(resolved, pattern.duty, smoothstep(0.46, 0.90, footprint));
}

fn material(input: SurfaceInput) -> vec4f {
    let color = param(0u);
    let settings = param(1u);
    let shape = param(2u);
    let span = clamp(shape.x, 1.0, 1000.0);
    let roughness = clamp(shape.y, 0.0, 1.0);
    let rate = clamp(settings.x, 0.01, 1000.0) * 0.01;
    let periods = rate * span;
    let axes = mat2x2f(0.8, 0.6, -0.6, 0.8);
    let point = axes * (input.local - input.bounds.xy) / span;
    let noise_point = 0.81 * point + vec2f(7.4, 13.1);
    let drift = vec2f(
        ika_gradient_noise(noise_point, 11u, true),
        ika_gradient_noise(noise_point, 29u, true),
    );
    let lattice = point + (0.32 + 0.76 * roughness) * drift + vec2f(0.37, 0.61);
    let corner = floor(lattice);
    let pattern = HatchPattern(
        axes * vec2f(-settings.y, shape.z),
        transpose(mat2x2f(dpdx(point) * periods, dpdy(point) * periods)),
        periods,
        clamp(settings.z * rate, 0.0, 1.0),
        roughness,
        settings.w > 0.5,
    );
    var uncovered = 1.0;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let cell = corner + vec2f(f32(x), f32(y));
            uncovered *= 1.0 - hatch_bundle(vec2i(cell), point, lattice - cell, pattern);
        }
    }
    return vec4f(color.rgb, color.a * (1.0 - uncovered));
}
