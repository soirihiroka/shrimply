fn material(input: SurfaceInput) -> vec4f {
    let tint = param(0u);
    let color = vec4f(tint.rgb * tint.a, tint.a) + frosted_backdrop(input.pixel) * (1.0 - tint.a);
    return vec4f(color.rgb / max(color.a, 1e-5), color.a);
}
