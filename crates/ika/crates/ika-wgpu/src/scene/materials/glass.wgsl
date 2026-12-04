fn lens_blur(center: vec2f, radius: f32) -> vec4f {
    if radius <= 0.0 {
        return backdrop(center);
    }
    let x = vec2f(radius, 0.0);
    let y = x.yx;
    let close = 0.32;
    let diagonal = 0.56;
    return 0.20 * backdrop(center)
        + 0.09 * (backdrop(center + close * x) + backdrop(center - close * x)
                + backdrop(center + close * y) + backdrop(center - close * y))
        + 0.07 * (backdrop(center + diagonal * (x + y)) + backdrop(center - diagonal * (x + y))
                + backdrop(center + diagonal * (x - y)) + backdrop(center - diagonal * (x - y)))
        + 0.04 * (backdrop(center + x) + backdrop(center - x)
                + backdrop(center + y) + backdrop(center - y));
}

fn material(input: SurfaceInput) -> vec4f {
    let tint = clamp(param(0u), vec4f(0.), vec4f(1.));
    let options = param(1u);
    let blur = clamp(options.x, 0.0, 128.0);
    let refraction = clamp(options.y, 0.0, 128.0);
    let edge = box_edge(input.local, input.bounds, options.z, options.w > 0.5);
    let derivative = vec2f(dpdx(edge), dpdy(edge));
    let magnitude = max(length(derivative), 1e-5);
    let normal = derivative / magnitude;
    let pixels_inside = -edge / magnitude;
    let rim = 1.0 - smoothstep(0.0, max(4.0, refraction * 1.35), pixels_inside);
    let refracted = input.pixel - normal * (refraction * rim * rim);
    let background = lens_blur(refracted, blur);
    var result = vec4f(tint.rgb * tint.a, tint.a) + background * (1.0 - tint.a);

    let optics = min(max(blur, refraction), 1.0);
    let facing_light = dot(normal, vec2f(-0.5, -0.866));
    let luminance = dot(result.rgb, vec3f(0.2126, 0.7152, 0.0722)) / max(result.a, 1e-5);
    let bright = smoothstep(0.25, 0.8, luminance);
    let bevel = 1.0 - smoothstep(0.35, 3.5, pixels_inside);
    let shade = optics * bevel * max(0.0, -facing_light) * mix(0.06, 0.19, bright);
    result = vec4f(result.rgb * (1.0 - shade), result.a);
    let glint = 1.0 - smoothstep(0.15, 1.85, pixels_inside);
    let light = optics * glint * (0.23 + 0.47 * max(0.0, facing_light)) * mix(1.0, 0.62, bright);
    result = vec4f(vec3f(light), light) + result * (1.0 - light);
    return vec4f(result.rgb / max(result.a, 1e-5), result.a);
}
