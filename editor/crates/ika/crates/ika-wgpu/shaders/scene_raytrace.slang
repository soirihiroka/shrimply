import noise_bits;
import mesh_material;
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
    uint row_stride;
    float4 light_dir; // xyz = normalized key light direction in camera space, w = intensity
    float4 sky_top;   // linear RGB + alpha
    float4 sky_horizon;
};

struct RtTriangle
{
    float4 v0;        // xyz = camera-space pos, w = roughness
    float4 v1;        // xyz = camera-space pos, w = metallic
    float4 v2;        // xyz = camera-space pos, w = alpha_cutoff (< 0 means no cutout)
    float4 n0;        // xyz = camera-space normal, w = texture (0 absent, 1 straight, 2 premultiplied)
    float4 n1;        // xyz = camera-space normal, w = wrap_x (0=clamp, 1=mirror, 2=repeat)
    float4 n2;        // xyz = camera-space normal, w = wrap_y (0=clamp, 1=mirror, 2=repeat)
    float4 c0;        // linear RGBA vertex 0 color
    float4 c1;        // linear RGBA vertex 1 color
    float4 c2;        // linear RGBA vertex 2 color
    float4 uv0_uv1;   // xy = uv0, zw = uv1
    float4 uv2_pad;   // xy = uv2, z = texture slot, w = flags (1 nearest, 2 unlit)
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
    return unit_float24(pcg_hash(state));
}

float3 safe_normalize(float3 v, float3 fallback)
{
    float len2 = dot(v, v);
    return len2 > 1e-12 ? v * rsqrt(len2) : fallback;
}

// Compute shaders have no screen derivatives. Differentiate the camera
// projection at the hit, then invert that basis to get UVs per output pixel.
float4 sample_surface(RtTriangle tri, float2 bary, float2 uv)
{
    uint width, height;
    atlas_texture.GetDimensions(width, height);
    float2 size = float2(width, height);
    float2 start = tri.atlas.xy;
    float2 span = tri.atlas.zw;
    float2 coord = start + uv * span;
    if ((uint(tri.uv2_pad.w) & 1u) != 0u) {
        float2 texel = clamp(floor(coord * size), round(start * size), round((start + span) * size) - 1.0);
        return atlas_texture.Load(int3(int2(texel), 0));
    }
    float3 e = tri.v1.xyz - tri.v0.xyz;
    float3 f = tri.v2.xyz - tri.v0.xyz;
    float3 p = tri.v0.xyz + e * bary.x + f * bary.y;
    float w = max(params.weight_z * p.z + params.weight_w, 1e-6);
    float2 offset = p.xy * (params.weight_z / w);
    float2 a = e.xy - offset * e.z;
    float2 b = f.xy - offset * f.z;
    float det = a.x * b.y - a.y * b.x;
    float k = det != 0.0 ? w / (params.zoom * det) : 0.0;
    float2 du = (tri.uv0_uv1.zw - tri.uv0_uv1.xy) * span;
    float2 dv = (tri.uv2_pad.xy - tri.uv0_uv1.xy) * span;
    float2 dx = (du * b.y - dv * a.y) * k;
    float2 dy = (dv * a.x - du * b.x) * k;
    if (all(span == float2(1.0))) {
        return atlas_texture.SampleGrad(atlas_sampler, coord, dx, dy);
    }
    // Snap to the same integer tile boundaries as the mip render passes.
    uint2 dims = uint2(width, height);
    uint2 first = uint2(round(start * size));
    uint2 last = uint2(round((start + span) * size));
    float2 tile = float2(last - first);
    float footprint = max(length(dx * size), length(dy * size));
    float lod = floor(log2(max(1.0, min(footprint, min(tile.x, tile.y) * 0.5))));
    uint2 level_size = max(dims >> uint(lod), uint2(1u));
    float2 lo = float2((first * level_size + dims / 2u) / dims);
    float2 hi = float2((last * level_size + dims / 2u) / dims);
    float2 texel = clamp(lerp(lo, hi, uv), lo + 0.5, hi - 0.5);
    return atlas_texture.SampleLevel(atlas_sampler, texel / float2(level_size), lod);
}

float4 surface_color(RtTriangle tri, float2 bary)
{
    float w = 1.0 - bary.x - bary.y;
    float4 base = tri.c0 * w + tri.c1 * bary.x + tri.c2 * bary.y;
    if (tri.n0.w > 0.5)
    {
        float2 uv = tri.uv0_uv1.xy * w + tri.uv0_uv1.zw * bary.x + tri.uv2_pad.xy * bary.y;
        float2 wrapped = float2(
            wrap_texture_coordinate(uv.x, uint(tri.n1.w + 0.5)),
            wrap_texture_coordinate(uv.y, uint(tri.n2.w + 0.5))
        );
        float4 texel = sample_surface(tri, bary, wrapped);
        base *= tri.n0.w > 1.5 ? unpremultiply_rgba(texel) : texel;
    }
    return base;
}

[noinline]
bool scene_hit_accepted(uint index, float2 bary)
{
    RtTriangle tri = triangles[index];
    if (tri.v2.w == 0.0) return true;
    return material_hit_accepted(index, bary, tri.v2.w < 0.0 ? 2u : 1u,
        surface_color(tri, bary).a, tri.v2.w);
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
            if (t >= t_min && t < hit_t && scene_hit_accepted(tid, float2(u, v)))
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
    float4 unlit = float4(0.0);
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
            float4 base = surface_color(tri, hit_uv);
            if (bounce == 0u) sample_alpha = 1.0;
            if ((uint(tri.uv2_pad.w) & 2u) != 0u)
            {
                if (bounce == 0u)
                    unlit += float4(base.rgb, 1.0);
                else
                    radiance += throughput * base.rgb;
                break;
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
    // The host composites straight RGBA. Average color over covered samples only.
    float lit_count = alpha_accum - unlit.w;
    float3 lit_rgb = aces_filmic(accum / max(1.0, lit_count));
    float3 linear_rgb = (lit_rgb * lit_count + unlit.rgb) / max(1.0, alpha_accum);
    float3 srgb = linear_to_srgb_rgb(saturate(linear_rgb));
    uint4 q = uint4(round(float4(srgb, alpha) * 255.0));
    output_pixels[tid.y * params.row_stride + tid.x] =
        q.r | (q.g << 8u) | (q.b << 16u) | (q.a << 24u);
}
