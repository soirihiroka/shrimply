// AOSP android.widget.Magnifier backdrop zoom (1.25x around source point).
fn material(input: SurfaceInput) -> vec4f {
    let src = param(0u);
    let dst = param(1u);
    let sample_px = src.xy + (input.pixel - dst.xy) / src.z;
    let bg = backdrop(sample_px);
    let a = max(bg.a, 1e-5);
    return vec4f(bg.rgb / a, bg.a);
}
