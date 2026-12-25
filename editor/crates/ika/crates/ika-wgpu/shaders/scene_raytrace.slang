// Unified Z-up/camera-space GPU path tracer for `ika::scene_3d::Scene` (Ebi & Shrimply).
// Supports per-pixel barycentric UV interpolation, packed GPU texture atlases (including
// live 2D SceneTexture SVGs, raster Textures, and Model3D textures), per-vertex colors,
// and native `wgpu_ray_query` hardware BLAS/TLAS acceleration lowered in `ika-wgpu/build.rs`.

struct RaytraceParams
{
    uint width;
    uint height;
    uint samples;
    uint tri_count;
    float zoom;
    float weight_z;
    float weight_w;
    float _pad0;
    float4 light_dir; // xyz = normalized key light direction in camera space, w = intensity
    float4 sky_top;   // linear RGB + alpha
    float4 sky_horizon;
};

struct RtTriangle
{
    float4 v0;        // xyz = camera-space pos, w = roughness
    float4 v1;        // xyz = camera-space pos, w = metallic
    float4 v2;        // xyz = camera-space pos, w = alpha_cutoff (< 0 means no cutout)
    float4 n0;        // xyz = camera-space normal, w = has_texture (1.0 or 0.0)
    float4 n1;        // xyz = camera-space normal, w = wrap_x (0=clamp, 1=mirror, 2=repeat)
    float4 n2;        // xyz = camera-space normal, w = wrap_y (0=clamp, 1=mirror, 2=repeat)
    float4 c0;        // linear RGBA vertex 0 color
    float4 c1;        // linear RGBA vertex 1 color
    float4 c2;        // linear RGBA vertex 2 color
    float4 uv0_uv1;   // xy = uv0, zw = uv1
    float4 uv2_pad;   // xy = uv2
    float4 atlas;     // xy = uv offset in atlas, zw = uv scale in atlas
};

struct RtBvhNode
{
    float4 bmin; // xyz = min corner
    float4 bmax; // xyz = max corner
    uint4 range; // x = first_tri, y = tri_count, z = miss_next
};

ConstantBuffer<RaytraceParams> params;
StructuredBuffer<RtTriangle> triangles;
StructuredBuffer<RtBvhNode> bvh_nodes;
Texture2D<float4> atlas_texture;
SamplerState atlas_sampler;
RWStructuredBuffer<uint> output_pixels;

uint pcg_hash(inout uint state)
{
    state = state * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

float rand01(inout uint state)
{
    return float(pcg_hash(state) & 0x00FFFFFFu) / 16777216.0;
}

float3 safe_normalize(float3 v, float3 fallback)
{
    float len2 = dot(v, v);
    return len2 > 1e-12 ? v * rsqrt(len2) : fallback;
}

float wrap_coord(float c, uint mode)
{
    if (mode == 2u)
    {
        return frac(c);
    }
    if (mode == 1u)
    {
        float p = c - 2.0 * floor(c * 0.5);
        return p > 1.0 ? 2.0 - p : p;
    }
    return saturate(c);
}

bool hit_aabb(float3 bmin, float3 bmax, float3 ro, float3 inv_rd, float t_min, float t_max)
{
    float3 t0 = (bmin - ro) * inv_rd;
    float3 t1 = (bmax - ro) * inv_rd;
    float3 n = min(t0, t1);
    float3 f = max(t0, t1);
    return max(max(max(n.x, n.y), n.z), t_min) <= min(min(min(f.x, f.y), f.z), t_max);
}

[noinline]
bool trace_scene_hit(
    float3 ro,
    float3 rd,
    float t_min,
    float t_max,
    out uint hit_tri,
    out float2 hit_uv,
    out float hit_t)
{
    hit_tri = 0xFFFFFFFFu;
    hit_uv = float2(0.0);
    hit_t = t_max;
    if (params.tri_count == 0u)
    {
        return false;
    }

    float3 inv_rd = float3(
        rd.x < 0.0 ? -1.0 : 1.0,
        rd.y < 0.0 ? -1.0 : 1.0,
        rd.z < 0.0 ? -1.0 : 1.0
    ) / max(abs(rd), float3(1e-20));

    uint node_idx = 0u;
    uint node_end = bvh_nodes[0].range.z;
    while (node_idx < node_end)
    {
        RtBvhNode node = bvh_nodes[node_idx];
        if (!hit_aabb(node.bmin.xyz, node.bmax.xyz, ro, inv_rd, t_min, hit_t))
        {
            node_idx = node.range.z;
            continue;
        }
        uint start = node.range.x;
        uint count = node.range.y;
        for (uint k = 0u; k < count; ++k)
        {
            uint tid = start + k;
            RtTriangle tri = triangles[tid];
            float3 e1 = tri.v1.xyz - tri.v0.xyz;
            float3 e2 = tri.v2.xyz - tri.v0.xyz;
            float3 p = cross(rd, e2);
            float det = dot(e1, p);
            if (abs(det) < 1e-9) continue;
            float inv_det = 1.0 / det;
            float3 s = ro - tri.v0.xyz;
            float u = dot(s, p) * inv_det;
            if (u < 0.0 || u > 1.0) continue;
            float3 q = cross(s, e1);
            float v = dot(rd, q) * inv_det;
            if (v < 0.0 || u + v > 1.0) continue;
            float t = dot(e2, q) * inv_det;
            if (t >= t_min && t < hit_t)
            {
                hit_t = t;
                hit_tri = tid;
                hit_uv = float2(u, v);
            }
        }
        node_idx += 1u;
    }
    return hit_tri != 0xFFFFFFFFu;
}

float3 cosine_hemisphere(float3 n, inout uint rng)
{
    float u1 = rand01(rng);
    float u2 = rand01(rng);
    float r = sqrt(u1);
    float phi = 6.28318530718 * u2;
    float x = r * cos(phi);
    float y = r * sin(phi);
    float z = sqrt(max(0.0, 1.0 - u1));
    float3 up = abs(n.z) < 0.999 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0);
    float3 tangent = safe_normalize(cross(up, n), float3(1.0, 0.0, 0.0));
    float3 bitangent = cross(n, tangent);
    return safe_normalize(tangent * x + bitangent * y + n * z, n);
}

float3 eval_sky(float3 rd)
{
    float t = saturate(rd.y * 0.5 + 0.5);
    return lerp(params.sky_horizon.rgb, params.sky_top.rgb, t);
}

float3 linear_to_srgb(float3 c)
{
    float3 lo = c * 12.92;
    float3 hi = 1.055 * pow(max(c, float3(0.0)), float3(1.0 / 2.4)) - 0.055;
    return select(c <= float3(0.0031308), lo, hi);
}

float3 aces_filmic(float3 x)
{
    float a = 2.51;
    float b = 0.03;
    float c = 2.43;
    float d = 0.59;
    float e = 0.14;
    return saturate((x * (a * x + b)) / (x * (c * x + d) + e));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void raytrace_main(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= params.width || tid.y >= params.height)
    {
        return;
    }

    uint spp = max(params.samples, 1u);
    uint rng = (tid.x * 1973u) ^ (tid.y * 9277u) ^ 26699u;
    float3 accum = float3(0.0);
    float alpha_accum = 0.0;
    float3 key_dir = safe_normalize(params.light_dir.xyz, float3(0.0, 0.0, 1.0));
    float key_intensity = params.light_dir.w;

    for (uint s = 0u; s < spp; ++s)
    {
        float jx = rand01(rng);
        float jy = rand01(rng);
        float sx = (float(tid.x) + jx) - float(params.width) * 0.5;
        float sy = -((float(tid.y) + jy) - float(params.height) * 0.5);

        float3 ro;
        float3 rd;
        if (abs(params.weight_z) > 1e-6)
        {
            float focal = -params.weight_w / params.weight_z;
            ro = float3(0.0, 0.0, focal);
            float3 target = float3(sx / params.zoom, sy / params.zoom, 0.0);
            rd = safe_normalize(target - ro, float3(0.0, 0.0, -1.0));
        }
        else
        {
            ro = float3(sx / params.zoom, sy / params.zoom, 1e4);
            rd = float3(0.0, 0.0, -1.0);
        }

        float3 throughput = float3(1.0);
        float3 radiance = float3(0.0);
        float sample_alpha = 0.0;

        for (uint bounce = 0u; bounce < 3u; ++bounce)
        {
            uint hit_tri;
            float2 hit_uv;
            float hit_t;
            if (!trace_scene_hit(ro, rd, 1e-3, 1e5, hit_tri, hit_uv, hit_t))
            {
                if (bounce > 0u)
                {
                    radiance += throughput * eval_sky(rd);
                }
                break;
            }

            RtTriangle tri = triangles[hit_tri];
            float w = 1.0 - hit_uv.x - hit_uv.y;
            float3 n = safe_normalize(
                tri.n0.xyz * w + tri.n1.xyz * hit_uv.x + tri.n2.xyz * hit_uv.y,
                float3(0.0, 0.0, 1.0)
            );
            if (dot(n, rd) > 0.0)
            {
                n = -n;
            }
            float3 hit_pos = ro + rd * hit_t + n * 1e-3;
            float4 base = tri.c0 * w + tri.c1 * hit_uv.x + tri.c2 * hit_uv.y;
            if (tri.n0.w > 0.5)
            {
                float2 uv = tri.uv0_uv1.xy * w + tri.uv0_uv1.zw * hit_uv.x + tri.uv2_pad.xy * hit_uv.y;
                float2 wrapped = float2(
                    wrap_coord(uv.x, uint(tri.n1.w + 0.5)),
                    wrap_coord(uv.y, uint(tri.n2.w + 0.5))
                );
                float2 atlas_uv = tri.atlas.xy + wrapped * tri.atlas.zw;
                float4 texel = atlas_texture.SampleLevel(atlas_sampler, atlas_uv, 0.0);
                base *= texel;
            }
            if (bounce == 0u)
            {
                sample_alpha = max(sample_alpha, saturate(base.a));
            }
            float3 albedo = base.rgb;
            float roughness = clamp(tri.v0.w, 0.05, 1.0);
            float metallic = clamp(tri.v1.w, 0.0, 1.0);

            // Direct key-light with hardware/BVH shadow ray.
            float ndl = max(dot(n, key_dir), 0.0);
            if (ndl > 0.0)
            {
                uint sh_tri;
                float2 sh_uv;
                float sh_t;
                float3 jitter_l = safe_normalize(
                    key_dir + (float3(rand01(rng), rand01(rng), rand01(rng)) - 0.5) * 0.04,
                    key_dir
                );
                bool occluded = trace_scene_hit(hit_pos, jitter_l, 1e-3, 1e5, sh_tri, sh_uv, sh_t);
                if (!occluded)
                {
                    float3 h = safe_normalize(key_dir - rd, n);
                    float ndh = max(dot(n, h), 0.0);
                    float spec_pow = lerp(64.0, 4.0, roughness);
                    float spec = pow(ndh, spec_pow) * lerp(0.08, 0.85, metallic);
                    float3 diff = albedo * (1.0 - metallic);
                    radiance += throughput * (diff + float3(spec)) * ndl * key_intensity;
                }
            }

            // Ambient hemisphere fill for crisp low-SPP clarity.
            radiance += throughput * albedo * eval_sky(n) * 0.28;

            // Cosine-weighted diffuse / glossy bounce.
            float3 diffuse_dir = cosine_hemisphere(n, rng);
            float3 refl_dir = reflect(rd, n);
            rd = safe_normalize(lerp(refl_dir, diffuse_dir, roughness), diffuse_dir);
            ro = hit_pos;
            throughput *= lerp(albedo, float3(1.0), metallic * 0.5) * 0.65;
        }

        accum += radiance;
        alpha_accum += sample_alpha;
    }

    float inv_spp = 1.0 / float(spp);
    float alpha = saturate(alpha_accum * inv_spp);
    float3 linear_rgb = aces_filmic(accum * inv_spp);
    float3 srgb = linear_to_srgb(saturate(linear_rgb));
    uint4 q = uint4(round(float4(srgb, alpha) * 255.0));
    output_pixels[tid.y * params.width + tid.x] =
        q.r | (q.g << 8u) | (q.b << 16u) | (q.a << 24u);
}
