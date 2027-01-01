// libadwaita _drawing.scss, @mixin overshoot. Source-over the narrow
// 3% gradient on the 50% gradient in one pass, both in currentColor.
fn material(input: SurfaceInput) -> vec4f {
    let ellipse = param(0u);
    let color = param(1u);
    let axes = param(2u);
    let p = (input.local - ellipse.xy) / ellipse.zw;
    let wide = color.a * 0.05 * max(1.0 - length(p), 0.0);
    let q = vec2f(dot(p, axes.xy), dot(p, axes.zw) * (0.50 / 0.03));
    let narrow = color.a * 0.12 * clamp((1.0 - length(q)) / 0.15, 0.0, 1.0);
    return vec4f(color.rgb, narrow + wide * (1.0 - narrow));
}
