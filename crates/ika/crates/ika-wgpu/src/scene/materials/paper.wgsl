fn paper_noise(point: vec2f, channel: u32) -> f32 {
    // Fade a layer as its cells become smaller than a pixel.
    let footprint = fwidth(point);
    let detail = 1.0 - smoothstep(0.45, 1.15, max(footprint.x, footprint.y));
    if detail <= 0.0 {
        return 0.0;
    }
    return ika_gradient_noise(point, channel, true) * detail;
}

fn material(input: SurfaceInput) -> vec4f {
    let color = param(0u);
    let settings = param(1u);
    let grain = clamp(settings.x, 0.0, 1.0);
    if grain == 0.0 {
        return color;
    }
    let local = (input.local - input.bounds.xy) / clamp(settings.y, 0.01, 100.0);

    // Broad changes in pulp density, small surface pits, and elongated fibers.
    let mottle = paper_noise(local / 18.0, 1u);
    let tooth = paper_noise(local / 3.0, 2u);
    let along = vec2f(0.96, 0.28);
    let across = vec2f(-along.y, along.x);
    let fiber_point = vec2f(dot(local, along) / 6.0, dot(local, across) / 1.6);
    let fiber = paper_noise(fiber_point, 3u);
    let relief = grain * (0.20 * mottle + 0.15 * tooth + 0.19 * fiber);
    let range = select(color.rgb, vec3f(1.0) - color.rgb, relief > 0.0);
    return vec4f(color.rgb + relief * range, color.a);
}
