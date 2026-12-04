fn material(input: SurfaceInput) -> vec4f {
    let ellipse = param(0u);
    let color = param(1u);
    let solid = param(2u).x;
    let distance = length((input.local - ellipse.xy) / ellipse.zw);
    let alpha = color.a * (1.0 - clamp((distance - solid) / (1.0 - solid), 0.0, 1.0));
    return vec4f(color.rgb, alpha);
}
