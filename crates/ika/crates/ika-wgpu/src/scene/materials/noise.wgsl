fn ika_noise_hash(point: vec2i, channel: u32) -> f32 {
    let cell = bitcast<vec2u>(point);
    var bits = (cell.x * 0x9e3779b9u) ^ (cell.y * 0x85ebca6bu) ^ (channel * 0xc2b2ae35u);
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    return f32((bits ^ (bits >> 16u)) >> 8u) / 16777216.0;
}

fn ika_noise_gradient(point: vec2i, channel: u32, discrete: bool) -> vec2f {
    let hash = ika_noise_hash(point, channel);
    if discrete {
        // Eight unit directions avoid trigonometry for dense surface textures.
        let direction = u32(hash * 8.0);
        let sign = select(vec2f(-1.0), vec2f(1.0), (vec2u(direction) & vec2u(1u, 2u)) != vec2u(0u));
        if direction < 4u {
            return sign * 0.70710678118;
        }
        return select(vec2f(sign.y, 0.), vec2f(0., sign.y), (direction & 1u) != 0u);
    }
    let theta = hash * 6.28318530718;
    return vec2f(cos(theta), sin(theta));
}

fn ika_gradient_noise(point: vec2f, channel: u32, discrete: bool) -> f32 {
    let cell = vec2i(floor(point));
    let local = fract(point);
    let blend_amount = local * local * (3.0 - 2.0 * local);
    let a = dot(ika_noise_gradient(cell, channel, discrete), local);
    let b = dot(ika_noise_gradient(cell + vec2i(1, 0), channel, discrete), local - vec2f(1.0, 0.0));
    let c = dot(ika_noise_gradient(cell + vec2i(0, 1), channel, discrete), local - vec2f(0.0, 1.0));
    let d = dot(ika_noise_gradient(cell + vec2i(1), channel, discrete), local - vec2f(1.0));
    return mix(mix(a, b, blend_amount.x), mix(c, d, blend_amount.x), blend_amount.y);
}

fn ika_filtered_gradient_noise(point: vec2f, footprint: f32, channel: u32) -> f32 {
    let detail = 1.0 - smoothstep(0.42, 1.1, footprint);
    if detail <= 0.0 {
        return 0.0;
    }
    return detail * ika_gradient_noise(point, channel, true);
}
