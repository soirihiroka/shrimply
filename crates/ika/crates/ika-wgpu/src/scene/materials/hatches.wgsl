struct HatchPattern {
    rate: f32,
    width: f32,
    length: f32,
    roughness: f32,
}

fn hatch_coverage(phase: f32, width: f32, footprint: f32) -> f32 {
    let center = fract(phase + 0.5 * width);
    let low = center - 0.5 * footprint;
    let high = center + 0.5 * footprint;
    let covered = (floor(high) - floor(low)) * width
        + min(fract(high), width) - min(fract(low), width);
    return clamp(covered / footprint, 0.0, 1.0);
}

fn hatch_strokes(local: vec2f, pattern: HatchPattern, angle: f32, seed: u32) -> f32 {
    let along = vec2f(cos(angle), sin(angle));
    let across = vec2f(-along.y, along.x);
    let coordinates = vec2f(dot(local, along), dot(local, across)) / pattern.length;

    // Warp the whole stroke field, then break up the ink with independently
    // rotated noise. Both fields stay continuous across the surface.
    let axis = select(vec2f(0.8, 0.6), vec2f(0.8, -0.6), seed == 37u);
    let turn = mat2x2f(axis, vec2f(-axis.y, axis.x));
    let bending = ika_gradient_noise(turn * coordinates + vec2f(13.2, 6.6), seed, true);
    let bent = coordinates.y + 0.48 * pattern.roughness * bending;
    let phase = bent * pattern.length * pattern.rate;
    let grain = transpose(turn) * vec2f(2.1 * coordinates.x, 5.4 * bent) + vec2f(23.7, 7.1);
    let breaks = ika_gradient_noise(grain, seed + 13u, true);

    let dx = dpdx(local);
    let dy = dpdy(local);
    let delta = vec2f(dpdx(phase), dpdy(phase));
    let jacobian = max(abs(determinant(mat2x2f(dx, dy))), 1e-6);
    let gradient = vec2f(dy.y * delta.x - dx.y * delta.y, dx.x * delta.y - dy.x * delta.x);
    let width = clamp(pattern.width * mix(pattern.rate, length(gradient) / jacobian, 0.15), 0.0, 1.0);

    // Integrate visible strokes and keep their average ink when spacing falls
    // below screen resolution. The finer ink variation remains in the mask.
    let frequency = max(abs(delta.x), abs(delta.y));
    let resolved = 1.0 - smoothstep(0.40, 0.75, frequency);
    let coverage = mix(width, hatch_coverage(phase, width, max(length(delta), 1e-4)), resolved);
    let pixel_grain = max(length(dpdx(grain)), length(dpdy(grain)));
    let detail = 1.0 - smoothstep(0.40, 1.25, pixel_grain);
    let ink = mix(0.77, mix(0.45, 1.0, smoothstep(-0.27, 0.28, breaks)), detail);
    return ink * coverage;
}

fn material(input: SurfaceInput) -> vec4f {
    let color = param(0u);
    let settings = param(1u);
    let shape = param(2u);
    let local = input.local - input.bounds.xy;
    let pattern = HatchPattern(clamp(settings.x, 0.01, 1000.0) / 100.0,
        max(settings.z, 0.0), clamp(shape.x, 1.0, 1000.0), clamp(shape.y, 0.0, 1.0));
    let first = hatch_strokes(local, pattern, settings.y, 1u);
    let turn = select(0.42 * pattern.roughness, 1.57079632679, settings.w > 0.5);
    let second = hatch_strokes(local, pattern, settings.y + turn, 37u);
    return vec4f(color.rgb, color.a * (first + second * (1.0 - first)));
}
