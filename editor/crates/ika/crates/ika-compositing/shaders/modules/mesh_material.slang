module mesh_material;
import noise_bits;

public float4 unpremultiply_rgba(float4 c) {
    let a = saturate(c.a);
    return a > 1e-5 ? float4(c.rgb / a, a) : float4(0.0);
}

public float wrap_texture_coordinate(float value, uint mode) {
    if (mode == 0)
        return saturate(value);
    return mode == 1 ? 1.0 - abs(frac(value * 0.5) * 2.0 - 1.0) : frac(value);
}

public float linear_to_srgb(float v) {
    return v <= 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

public float3 linear_to_srgb_rgb(float3 c) { return float3(linear_to_srgb(c.r), linear_to_srgb(c.g), linear_to_srgb(c.b)); }

public bool material_hit_accepted(uint material_index, float2 bary, uint alpha_mode, float alpha, float alpha_cutoff) {
    if (alpha_mode == 0)
        return true;
    if (alpha_mode == 1)
        return alpha >= alpha_cutoff;
    if (alpha <= 0.0 || alpha >= 1.0)
        return alpha >= 1.0;
    // Nearby hits on a large triangle share high barycentric bits. Mix both
    // coordinates before testing stochastic coverage to avoid opaque bands.
    uint seed = coordinate_seed(material_index, asuint(bary.x), asuint(bary.y));
    return unit_float24(mix_bits(seed)) < alpha;
}
