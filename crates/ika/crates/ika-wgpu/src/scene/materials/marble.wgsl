fn material(input: SurfaceInput) -> vec4f {
    let color = param(0u);
    let vein = param(1u);
    let settings = param(2u);
    let contrast = clamp(settings.x, 0.0, 1.0);
    if contrast == 0.0 || vein.a == 0.0 {
        return color;
    }
    let local = (input.local - input.bounds.xy) / (92.0 * clamp(settings.y, 0.01, 100.0));
    const axis = vec2f(cos(0.55), sin(0.55));
    let point = vec2f(dot(local, axis), dot(local, vec2f(-axis.y, axis.x)));
    let pixel = max(length(dpdx(point)), length(dpdy(point)));

    // Broad folding sets the course of the veins. The smaller octaves add
    // irregular width and convergence without introducing a tile edge.
    let broad = ika_gradient_noise(point * vec2f(0.62, 0.95) + vec2f(1.7, 3.2), 23u, true);
    let folded = point + vec2f(0.9, -0.65) * broad;
    let fold = ika_gradient_noise(folded * vec2f(1.7, 2.4), 47u, true);
    let fine_detail = 1.0 - smoothstep(0.09, 0.21, pixel);
    var fine = 0.0;
    if fine_detail > 0.0 {
        fine = ika_gradient_noise(folded * vec2f(4.4, 5.8), 71u, true) * fine_detail;
    }
    let phase = point.y + 0.88 * broad + 0.41 * fold + 0.11 * fine;
    let branch = phase + 0.042 + 0.21 * fold + 0.075 * fine;
    let footprint = max(length(vec2f(dpdx(phase), dpdy(phase))), 1e-4);
    let branch_pixel = max(length(vec2f(dpdx(branch), dpdy(branch))), 1e-4);
    let width = 0.016 + 0.022 * smoothstep(-0.25, 0.30, fold);
    let edge = ika_periodic_coverage(phase, width, footprint + 0.012);
    let haze = ika_periodic_coverage(phase, width + 0.075, footprint + 0.12);
    let joined = ika_periodic_coverage(branch, 0.011, branch_pixel + 0.018)
        * smoothstep(-0.22, 0.19, fold + 0.35 * broad);
    let coverage = contrast * (0.66 * edge + 0.19 * haze + 0.15 * joined);
    let base = vec4f(color.rgb * color.a, color.a);
    let ink = vec4f(vein.rgb * vein.a, vein.a) * coverage;
    let result = ink + base * (1.0 - ink.a);
    return vec4f(result.rgb / max(result.a, 1e-6), result.a);
}
