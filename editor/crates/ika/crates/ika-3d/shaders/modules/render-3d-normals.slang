module render_3d_normals;

import render_3d_abi;

static const float NORMAL_EPSILON = 0.000001;

float3 spherical_interpolate(float3 a, float3 b, float t) {
    float angle = acos(clamp(dot(a, b), -1.0, 1.0));
    if (angle < NORMAL_EPSILON)
        return a;
    return normalize((a * sin((1.0 - t) * angle) + b * sin(t * angle)) / sin(angle));
}

public float3 spherical_normal(float3 normals[3], float3 bary) {
    float w = bary.x + bary.y;
    if (w < NORMAL_EPSILON)
        return normals[2];
    return spherical_interpolate(spherical_interpolate(normals[0], normals[1], bary.y / w), normals[2], bary.z);
}

float3 pn_edge_normal(float3 p0, float3 p1, float3 n0, float3 n1) {
    float3 edge = p1 - p0;
    float3 sum = n0 + n1;
    return normalize(sum - edge * (2.0 * dot(edge, sum) / max(dot(edge, edge), NORMAL_EPSILON)));
}

public float3 pn_triangle_normal(float3 p[3], float3 n[3], float3 b) {
    float3 e01 = pn_edge_normal(p[0], p[1], n[0], n[1]);
    float3 e12 = pn_edge_normal(p[1], p[2], n[1], n[2]);
    float3 e20 = pn_edge_normal(p[2], p[0], n[2], n[0]);
    return normalize(
        n[0] * (b.x * b.x) + n[1] * (b.y * b.y) + n[2] * (b.z * b.z)
        + e01 * (2.0 * b.x * b.y) + e12 * (2.0 * b.y * b.z) + e20 * (2.0 * b.z * b.x));
}

public float3 surface_normal(NormalMode mode, float3 p[3], float3 n[3], float3 b) {
    switch (mode) {
    case NormalMode::Spherical: return spherical_normal(n, b);
    case NormalMode::PnTriangle: return pn_triangle_normal(p, n, b);
    case NormalMode::Flat: return normalize(cross(p[1] - p[0], p[2] - p[0]));
    default: return normalize(n[0] * b.x + n[1] * b.y + n[2] * b.z);
    }
}

public float3 apply_normal_map(float3 normal, float3 tangent, float handedness, float3 sampled, float scale) {
    tangent = normalize(tangent - normal * dot(normal, tangent));
    float3 bitangent = cross(normal, tangent) * handedness;
    float3 tn = sampled * 2.0 - 1.0;
    tn.xy *= scale;
    return normalize(tangent * tn.x + bitangent * tn.y + normal * tn.z);
}
