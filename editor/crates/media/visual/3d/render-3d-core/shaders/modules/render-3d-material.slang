module render_3d_material;

import render_3d_abi;
import render_3d_pbr;

public float wrap_texture_coordinate(float value, uint mode) {
    if (mode == 0)
        return saturate(value);
    return mode == 1 ? 1.0 - abs(frac(value * 0.5) * 2.0 - 1.0) : frac(value);
}

public float2 mapped_texture_coordinates(TextureMapping mapping, float2 uv) {
    float sine, cosine;
    sincos(mapping.rotation_filter.x, sine, cosine);
    float2 scaled = uv * mapping.transform.zw;
    float2 t = mapping.transform.xy + float2(
        cosine * scaled.x - sine * scaled.y,
        sine * scaled.x + cosine * scaled.y);
    return float2(wrap_texture_coordinate(t.x, mapping.settings.z), wrap_texture_coordinate(t.y, mapping.settings.w));
}

public float4 material_base_color(float4 factor, float4 vertex_color, float4 texture_color) {
    texture_color.rgb = srgb_to_linear_rgb(texture_color.rgb);
    return factor * vertex_color * texture_color;
}

public float2 material_texture_coordinates(TextureMapping mapping, float2 a, float2 b, float2 c, float3 bary) {
    return mapping.atlas.xy + mapped_texture_coordinates(mapping, a * bary.x + b * bary.y + c * bary.z) * mapping.atlas.zw;
}

public float4 material_vertex_color(float4 a, float4 b, float4 c, float3 bary) {
    return a * bary.x + b * bary.y + c * bary.z;
}

public float material_metallic(bool has_material, float factor, float4 sampled, float fallback) {
    return has_material ? factor * sampled.b : fallback;
}

public float material_roughness(bool has_material, float factor, float4 sampled, float fallback) {
    return has_material ? factor * sampled.g : fallback;
}

public float material_shadow_coverage(uint alpha_mode, float alpha, float alpha_cutoff) {
    if (alpha_mode == 0)
        return 1.0;
    return alpha_mode == 1 ? (alpha >= alpha_cutoff ? 1.0 : 0.0) : saturate(alpha);
}

public float3 material_shadow_transmittance(float4 base_color, float coverage, float metallic, float cosine, PbrSettings settings) {
    float fresnel = pbr_fresnel(float3(1.0), 0.0, abs(cosine), settings.ior).r;
    float transmission = saturate(settings.transmission * (1.0 - metallic) * (1.0 - fresnel));
    return lerp(float3(1.0), saturate(base_color.rgb) * transmission, coverage);
}

public bool material_hit_accepted(uint material_index, float2 bary, uint alpha_mode, float alpha, float alpha_cutoff) {
    if (alpha_mode == 0)
        return true;
    if (alpha_mode == 1)
        return alpha >= alpha_cutoff;
    uint hash = material_index * 0x9e3779b9u ^ asuint(bary.x) ^ (asuint(bary.y) << 1);
    hash ^= hash >> 16;
    return float(hash & 0x00ffffffu) / float(0x01000000u) < saturate(alpha);
}
