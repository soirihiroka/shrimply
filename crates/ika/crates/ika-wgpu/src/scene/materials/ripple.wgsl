fn ripple_grain(local: vec2f) -> f32 {
    let cell = bitcast<vec2u>(vec2i(floor(local)));
    var bits = (cell.x * 0x9e3779b9u) ^ (cell.y * 0x85ebca6bu);
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    bits = bits ^ (bits >> 16u);
    return f32(bits >> 8u) / 16777216.0;
}

fn material(input: SurfaceInput) -> vec4f {
    let tint = param(0u);
    let settings = param(1u);
    let origin = clamp(settings.xy, vec2f(0.0), vec2f(1.0));
    let progress = clamp(settings.z, 0.0, 1.0);
    let grain = clamp(settings.w, 0.0, 1.0);

    let extent = max(input.bounds.zw - input.bounds.xy, vec2f(0.0));
    let distance = length((input.uv - origin) * extent);
    let far_corner = max(origin, vec2f(1.0) - origin) * extent;
    let feather = clamp(min(extent.x, extent.y) * 0.06, 0.5, 6.0);
    let remaining = 1.0 - progress;
    let radius = (length(far_corner) + feather) * (1.0 - remaining * remaining);

    let coverage = 1.0 - smoothstep(radius - feather, radius + feather, distance);
    let crest = 1.0 - smoothstep(0.0, feather * 2.0, abs(distance - radius));
    let fade = smoothstep(0.0, 0.08, progress) * (1.0 - smoothstep(0.4, 1.0, progress));
    let texture = mix(1.0, 0.78 + 0.22 * ripple_grain(input.local), grain);
    let alpha = tint.a * coverage * mix(0.66, 1.0, crest) * fade * texture;
    return vec4f(tint.rgb, alpha);
}
