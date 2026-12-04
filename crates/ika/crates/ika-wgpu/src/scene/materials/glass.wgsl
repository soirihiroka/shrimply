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
    let light = 0.045 * min(refraction, 1.0) * rim * rim * max(0.0, dot(normal, vec2f(-0.5, -0.866)));
    result = vec4f(vec3f(light), light) + result * (1.0 - light);
    return vec4f(result.rgb / max(result.a, 1e-5), result.a);
}
