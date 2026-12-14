uint noise_hash_bits(int2 point, uint channel) {
    let cell = asuint(point);
    uint bits = (cell.x * 0x9e3779b9u) ^ (cell.y * 0x85ebca6bu) ^ (channel * 0xc2b2ae35u);
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    return bits ^ (bits >> 16u);
}

float noise_hash(int2 point, uint channel) {
    return float(noise_hash_bits(point, channel) >> 8u) / 16777216.0;
}

float2 noise_gradient(int2 point, uint channel, bool discrete) {
    let bits = noise_hash_bits(point, channel);
    if (discrete) {
        // Eight unit directions avoid trigonometry for dense surface textures.
        let direction = bits >> 29u;
        let sign = select((uint2(direction) & uint2(1u, 2u)) != uint2(0u), float2(1.0), float2(-1.0));
        if (direction < 4u) {
            return sign * 0.70710678118;
        }
        return (direction & 1u) != 0u ? float2(0., sign.y) : float2(sign.y, 0.);
    }
    let theta = (float(bits >> 8u) / 16777216.0) * 6.28318530718;
    return float2(cos(theta), sin(theta));
}

float gradient_noise(float2 point, uint channel, bool discrete) {
    let cell = int2(floor(point));
    let local = frac(point);
    let blend_amount = local * local * (3.0 - 2.0 * local);
    let a = dot(noise_gradient(cell, channel, discrete), local);
    let b = dot(noise_gradient(cell + int2(1, 0), channel, discrete), local - float2(1.0, 0.0));
    let c = dot(noise_gradient(cell + int2(0, 1), channel, discrete), local - float2(0.0, 1.0));
    let d = dot(noise_gradient(cell + int2(1), channel, discrete), local - float2(1.0));
    return lerp(lerp(a, b, blend_amount.x), lerp(c, d, blend_amount.x), blend_amount.y);
}

float3 perlin_noise_sample(float2 point) {
    let cell = int2(floor(point));
    let local = frac(point);
    let blend = local * local * local * (local * (6.0 * local - 15.0) + 10.0);
    let edge = local * (local - 1.0);
    let derivative = 30.0 * edge * edge;
    float3 result = float3(0.0);
    [unroll]
    for (int y = 0; y < 2; ++y) {
        [unroll]
        for (int x = 0; x < 2; ++x) {
            let offset = int2(x, y);
            let weights = 1.0 - abs(blend - float2(offset));
            let gradient = noise_gradient(cell + offset, 0u, true);
            let contribution = dot(gradient, local - float2(offset));
            let weight = weights.x * weights.y;
            let slope = weight * gradient + contribution * derivative * (2.0 * float2(offset) - 1.0) * weights.yx;
            result += float3(weight * contribution, slope);
        }
    }
    return result;
}

float3 simplex_corner(int2 cell, float2 delta) {
    let influence = 0.5 - dot(delta, delta);
    if (influence <= 0.0) {
        return float3(0.0);
    }
    let gradient = noise_gradient(cell, 0u, true);
    let cubed = influence * influence * influence;
    let projection = dot(gradient, delta);
    let slope = cubed * (influence * gradient - 8.0 * projection * delta);
    return float3(cubed * influence * projection, slope);
}

float3 simplex_noise_sample(float2 point) {
    const float skew = 0.3660254;
    const float unskew = 0.21132487;
    let cell = floor(point + (point.x + point.y) * skew);
    let local = point - cell + (cell.x + cell.y) * unskew;
    let middle = local.x > local.y ? int2(1, 0) : int2(0, 1);
    return 50.0 * (
        simplex_corner(int2(cell), local)
        + simplex_corner(int2(cell) + middle, local - float2(middle) + unskew)
        + simplex_corner(int2(cell) + 1, local - (1.0 - 2.0 * unskew))
    );
}

float filtered_gradient_noise(float2 point, float footprint, uint channel) {
    let detail = 1.0 - smoothstep(0.42, 1.1, footprint);
    if (detail <= 0.0) {
        return 0.0;
    }
    return detail * gradient_noise(point, channel, true);
}
