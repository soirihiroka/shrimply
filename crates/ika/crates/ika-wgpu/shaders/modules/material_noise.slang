import material_support;

[noinline]
float ika_noise_hash(int2 point, uint channel) {
    let cell = asuint(point);
    uint bits = (cell.x * 0x9e3779b9u) ^ (cell.y * 0x85ebca6bu) ^ (channel * 0xc2b2ae35u);
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    return float((bits ^ (bits >> 16u)) >> 8u) / 16777216.0;
}

[noinline]
float2 ika_noise_gradient(int2 point, uint channel, bool discrete) {
    let hash = ika_noise_hash(point, channel);
    if (discrete) {
        // Eight unit directions avoid trigonometry for dense surface textures.
        let direction = uint(hash * 8.0);
        let sign = select((uint2(direction) & uint2(1u, 2u)) != uint2(0u), float2(1.0), float2(-1.0));
        if (direction < 4u) {
            return sign * 0.70710678118;
        }
        return choose(float2(sign.y, 0.), float2(0., sign.y), (direction & 1u) != 0u);
    }
    let theta = hash * 6.28318530718;
    return float2(cos(theta), sin(theta));
}

[noinline]
float ika_gradient_noise(float2 point, uint channel, bool discrete) {
    let cell = int2(floor(point));
    let local = frac(point);
    let blend_amount = local * local * (3.0 - 2.0 * local);
    let a = dot(ika_noise_gradient(cell, channel, discrete), local);
    let b = dot(ika_noise_gradient(cell + int2(1, 0), channel, discrete), local - float2(1.0, 0.0));
    let c = dot(ika_noise_gradient(cell + int2(0, 1), channel, discrete), local - float2(0.0, 1.0));
    let d = dot(ika_noise_gradient(cell + int2(1), channel, discrete), local - float2(1.0));
    return lerp(lerp(a, b, blend_amount.x), lerp(c, d, blend_amount.x), blend_amount.y);
}

[noinline]
float ika_filtered_gradient_noise(float2 point, float footprint, uint channel) {
    let detail = 1.0 - smoothstep(0.42, 1.1, footprint);
    if (detail <= 0.0) {
        return 0.0;
    }
    return detail * ika_gradient_noise(point, channel, true);
}
