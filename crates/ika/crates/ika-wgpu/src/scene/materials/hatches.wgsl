struct HatchPosition {
    local: vec2f,
    dx: vec2f,
    dy: vec2f,
}

struct HatchPattern {
    rate: f32,
    width: f32,
    length: f32,
    roughness: f32,
}

fn hatch_coverage(phase: f32, width: f32, footprint: f32) -> f32 {
    // Integrate the periodic stripe across the pixel footprint. Dense lines
    // converge to their average coverage as the pattern shrinks.
    let center = fract(phase + 0.5 * width);
    let low = center - 0.5 * footprint;
    let high = center + 0.5 * footprint;
    let cycles = floor(high) - floor(low);
    let covered = cycles * width + min(fract(high), width) - min(fract(low), width);
    return clamp(covered / footprint, 0.0, 1.0);
}

fn hatch_bundle(
    point: HatchPosition,
    pattern: HatchPattern,
    angle: f32,
    shift: vec2f,
    seed: u32,
) -> f32 {
    let grid = point.local / pattern.length + shift;
    let cell = vec2i(floor(grid));
    let local = fract(grid) - 0.5;
    let edge = max(abs(local.x), abs(local.y));
    // Staggered cells overlap where this set fades at its tile boundaries.
    let envelope = 1.0 - smoothstep(0.42, 0.5, edge);
    let bundle = ika_noise_hash(cell, seed);
    let theta = angle + (bundle - 0.5) * 2.5 * pattern.roughness;
    let along = vec2f(cos(theta), sin(theta));
    let across = vec2f(-along.y, along.x);
    let t = dot(local, along);
    let curvature = 0.24 * (2.0 * bundle - 1.0) * pattern.roughness;
    let phase = (dot(local, across) + t * t * curvature) * pattern.length * pattern.rate
        + bundle * pattern.roughness;
    let index = bitcast<u32>(i32(floor(phase + 0.5)));
    let stroke = ika_noise_hash(cell, seed ^ index);
    let variation = fract(stroke * 17.0);
    let position = abs(t + (variation - 0.5) * 0.24 * pattern.roughness);
    let end = mix(0.5, 0.29 + 0.21 * stroke, pattern.roughness);
    let taper = 1.0 - 0.72 * smoothstep(0.60 * end, end, position);
    let along_pixel = (abs(dot(point.dx, along)) + abs(dot(point.dy, along))) / pattern.length;
    let normal = across + along * (2.0 * t * curvature);
    let across_pixel = length(vec2f(dot(point.dx, normal), dot(point.dy, normal))) * pattern.rate;
    let cap = clamp(0.5 + (end - position) / max(along_pixel, 1e-4), 0., 1.);
    let pressure = mix(1.0, 0.76 + 0.48 * variation, pattern.roughness);
    let width = clamp(pattern.width * taper * pressure * pattern.rate, 0.0, 1.0);
    let coverage = hatch_coverage(phase, width, max(across_pixel, 1e-4));
    // Keep some of the subpixel ink where densely pitched bundles taper out.
    // Resolved strokes still fade to clear at their ends.
    let unresolved = smoothstep(0.32, 0.72, across_pixel);
    let average = clamp(pattern.width * pattern.rate, 0.0, 1.0);
    return mix(0.83 * average * unresolved, coverage, cap * envelope);
}

fn material(input: SurfaceInput) -> vec4f {
    let color = param(0u);
    let settings = param(1u);
    let shape = param(2u);
    let local = input.local - input.bounds.xy;
    let point = HatchPosition(local, dpdx(local), dpdy(local));
    var pattern = HatchPattern(clamp(settings.x, 0.01, 1000.0) / 100.0,
        max(settings.z, 0.0), clamp(shape.x, 1.0, 1000.0), clamp(shape.y, 0.0, 1.0));
    let first = hatch_bundle(point, pattern, settings.y, vec2f(0.0), 1u);
    let turn = select(0.6 * pattern.roughness, 1.57079632679, settings.w > 0.5);
    // Rotate the second tile lattice independently of its strokes to avoid
    // reinforcing the first lattice's gaps.
    const lattice_turn = 0.5410521;
    const lattice_axis = vec2f(cos(lattice_turn), sin(lattice_turn));
    let rotate = mat2x2f(lattice_axis, vec2f(-lattice_axis.y, lattice_axis.x));
    let shifted = HatchPosition(rotate * local, rotate * point.dx, rotate * point.dy);
    pattern.length *= 0.87;
    let second = hatch_bundle(shifted, pattern, settings.y + turn + lattice_turn, vec2f(0.5), 37u);
    let coverage = first + second * (1.0 - first);
    return vec4f(color.rgb, color.a * coverage);
}
