module mesh_material;

public float wrap_texture_coordinate(float value, uint mode) {
    if (mode == 0)
        return saturate(value);
    return mode == 1 ? 1.0 - abs(frac(value * 0.5) * 2.0 - 1.0) : frac(value);
}

public float linear_to_srgb(float v) {
    return v <= 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

public float3 linear_to_srgb_rgb(float3 c) { return float3(linear_to_srgb(c.r), linear_to_srgb(c.g), linear_to_srgb(c.b)); }
