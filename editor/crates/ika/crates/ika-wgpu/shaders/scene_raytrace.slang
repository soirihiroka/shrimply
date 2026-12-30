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
    float4 sky_top;   // linear RGB
    float4 sky_horizon; // linear RGB
    float4 sun; // linear RGB
    float4 haze; // linear RGB and extinction per camera-space point
    float4 scatter; // albedo, HG anisotropy
    float4 camera_to_world[3];
    float4 volume[48]; // center + extinction, inverse sigma + contrast, frequency + phase
    float4 land; // unit scale, wind, seed, node count
    float4 path;
    float4 slope;
    float4 strata; // fracture size, persistence, relief, bedding anisotropy
    float4 botany; // bark and leaf feature sizes, then their strengths
    float4 bed; // feature size, persistence, roughness, soil fraction
    float4 water; // level, ripple slope, absorption per unit, seconds
    float4 decoders[140]; // soil and rock, 70 rows of four coefficients each
    float4 adaptive; // minimum samples, pilot M2 limit, pilot count
    float4 sampling; // tangent of sun radius, exposure, kernel count, bounce count
};

struct RtTriangle
{
    float4 v0;        // xyz = object-space pos, w = roughness
    float4 v1;        // xyz = object-space pos, w = dielectric IOR (>1), metallic (0..1), or negative scattering length
    float4 v2;        // xyz = object-space pos, w = alpha_cutoff (< 0 means no cutout)
    float4 n0;        // xyz = object-space normal, w = texture (0 absent, 1 straight, 2 premultiplied)
    float4 n1;        // xyz = object-space normal, w = wrap_x (0=clamp, 1=mirror, 2=repeat)
    float4 n2;        // xyz = object-space normal, w = wrap_y (0=clamp, 1=mirror, 2=repeat)
    float4 c0;        // linear RGBA vertex 0 color
    float4 c1;        // linear RGBA vertex 1 color
    float4 c2;        // linear RGBA vertex 2 color
    float4 uv0_uv1;   // uv0, uv1 or inverse period, relative height, packed maps, unused
    float4 uv2_pad;   // xy = uv2, z = texture slot, w = flags (1 nearest, 2 unlit, 4 object-space, bits 3..10 transmission)
    float4 atlas;     // xy = uv offset in atlas, zw = uv scale in atlas
};

// Inverse affine rows transform rays without changing t. Their transpose transforms normals.
struct RtInstance
{
    float4 row_x;
    float4 row_y;
    float4 row_z;
    uint4 span; // first triangle, bottom-level root, linear RGB8 tint, strand tree end
};

struct RtBvhNode
{
    float4 bmin; // xyz = min corner
    float4 bmax; // xyz = max corner
    uint4 range; // x = first_tri, y = tri_count, z = miss_next
};

struct RtField {
    float4 center;
    float4 radius;
    float4 shape;
};
StructuredBuffer<RtField> fields;
// Singleton leaves only. Both indices fit exactly in a float under
// the analytic scatter limits. Keep the full precision of all six bounds.
struct RtFieldNode {
    float4 bmin; // |w| = next node on miss, negative at a prototype root
    float4 bmax; // w = signed one-based leaf (field +, placement -), zero inside
};
StructuredBuffer<RtFieldNode> field_nodes;
ConstantBuffer<RaytraceParams> params;
StructuredBuffer<RtTriangle> triangles;
StructuredBuffer<RtInstance> instances;
StructuredBuffer<RtBvhNode> bvh_nodes;
Texture2D<float4> atlas_texture;
SamplerState atlas_sampler;
RWStructuredBuffer<uint> output_pixels;
Texture2DArray<float4> bed_layers;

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

float3 linear_rgb8(uint tint)
{
    return float3(tint & 255u, (tint >> 8u) & 255u, (tint >> 16u) & 255u) / 255.0;
}

float3 safe_normalize(float3 v, float3 fallback)
{
    float len2 = dot(v, v);
    return len2 > 1e-12 ? v * rsqrt(len2) : fallback;
}

// Compute shaders have no screen derivatives. Differentiate the camera
// projection at the hit, then invert that basis to get UVs per output pixel.
float4 barycentric_derivatives(RtTriangle tri, RtInstance placement, float2 bary)
{
    // Differential projection needs camera-space edges, including the
    // individual placement's scale. Reconstruct its basis from inverse rows.
    float3 x = cross(placement.row_y.xyz, placement.row_z.xyz);
    float3 y = cross(placement.row_z.xyz, placement.row_x.xyz);
    float3 z = cross(placement.row_x.xyz, placement.row_y.xyz);
    float3x3 basis = transpose(float3x3(x, y, z)) / dot(placement.row_x.xyz, x);
    float3 translation = float3(placement.row_x.w, placement.row_y.w, placement.row_z.w);
    float3 e = mul(basis, tri.v1.xyz - tri.v0.xyz);
    float3 f = mul(basis, tri.v2.xyz - tri.v0.xyz);
    float3 p = mul(basis, tri.v0.xyz - translation) + e * bary.x + f * bary.y;
    float w = max(params.weight_z * p.z + params.weight_w, 1e-6);
    float2 offset = p.xy * (params.weight_z / w);
    float2 a = e.xy - offset * e.z;
    float2 b = f.xy - offset * f.z;
    float det = a.x * b.y - a.y * b.x;
    float k = det != 0.0 ? w / (params.zoom * det) : 0.0;
    return float4(b.y, -a.y, -b.x, a.x) * k;
}

// Each atlas tile is rounded independently when the mip chain is built.
// Clamp within each level before blending so adjacent materials never leak.
float4 tile_level(uint2 dims, uint2 first, uint2 last, float2 uv, uint lod,
                  float relief, out float2 grad)
{
    grad = float2(0.0);
    uint2 level_size = max(dims >> lod, uint2(1u));
    float2 lo = float2((first * level_size + dims / 2u) / dims);
    float2 hi = float2((last * level_size + dims / 2u) / dims);
    float2 texel = clamp(lerp(lo, hi, uv), lo + 0.5, hi - 0.5);
    float2 delta = 1.0/float2(level_size);
    float4 center = atlas_texture.SampleLevel(atlas_sampler, texel * delta, lod);
    if (relief>0.0)
    {
        float2 right = min(hi-0.5,texel+float2(1.0,0.0));
        float2 up = min(hi-0.5,texel+float2(0.0,1.0));
        float3 du = atlas_texture.SampleLevel(atlas_sampler,right*delta,lod).rgb-center.rgb;
        float3 dv = atlas_texture.SampleLevel(atlas_sampler,up*delta,lod).rgb-center.rgb;
        float3 luma = float3(0.2126,0.7152,0.0722);
        grad = float2(dot(du,luma),dot(dv,luma))*(hi-lo)*relief;
    }
    return center;
}

float4 sample_surface(RtTriangle tri, float4 db, float2 uv, float relief, out float2 grad)
{
    grad = float2(0.0);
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
    float2 du = (tri.uv0_uv1.zw - tri.uv0_uv1.xy) * span;
    float2 dv = (tri.uv2_pad.xy - tri.uv0_uv1.xy) * span;
    float2 dx = du * db.x + dv * db.y;
    float2 dy = du * db.z + dv * db.w;
    // Subpixel rays already integrate over the pixel. Preserve the fine grain
    // between samples, with a conservative limit for grazing projections.
    float spacing = rsqrt(min(16.0, max(1.0, float(params.samples))));
    dx *= spacing;
    dy *= spacing;
    if (relief == 0.0 && all(span == float2(1.0))) {
        return atlas_texture.SampleGrad(atlas_sampler, coord, dx, dy);
    }
    // Snap to the same integer tile boundaries as the mip render passes.
    uint2 dims = uint2(width, height);
    uint2 first = uint2(round(start * size));
    uint2 last = uint2(round((start + span) * size));
    float2 tile = float2(last - first);
    float footprint = max(length(dx * size), length(dy * size));
    float last_lod = floor(log2(max(1.0, min(tile.x, tile.y) * 0.5)));
    float lod = min(log2(max(1.0, footprint)), last_lod);
    uint lower = uint(lod);
    float4 color = tile_level(dims, first, last, uv, lower, relief, grad);
    if (frac(lod) == 0.0) return color;
    float2 other;
    float4 next_color = tile_level(dims, first, last, uv, lower + 1u, relief, other);
    grad = lerp(grad, other, frac(lod));
    return lerp(color, next_color, frac(lod));
}

#include "surface_detail.slang"

// Object-space projection keeps the grain locked to an animated instance.
float4 triplanar_color(RtTriangle tri, float4 db, float2 bary,
                        float3 n, float relief, float3 view, out float3 slope, inout float3 arm)
{
    float scale = tri.uv0_uv1.x;
    bool packed = tri.uv0_uv1.z > 0.5;
    float2 origin = tri.atlas.xy;
    float2 grain = tri.uv2_pad.xy;
    bool primary = any(view != float3(0.0));
    if (packed) {
        tri.atlas.zw *= 0.5;
        arm = float3(0.0);
    }
    float3 a=tri.v0.xyz*scale, b=tri.v1.xyz*scale, c=tri.v2.xyz*scale;
    float3 w = n*n;
    w *= w;
    w /= max(dot(w,float3(1.0)),1e-8);
    bool textured = tri.n0.w > 0.5;
    float4 color = textured ? float4(0.0) : float4(1.0);
    slope = float3(0.0);
    for (uint i=0u; textured && i<3u; i++)
    {
        if (w[i]<0.00001) continue;
        uint j=(i+1u)%3u, k=(i+2u)%3u;
        tri.uv0_uv1=float4(a[j],a[k],b[j],b[k]);
        tri.uv2_pad.xy=float2(c[j],c[k]);
        float2 uv=tri.uv0_uv1.xy*(1.0-bary.x-bary.y)+tri.uv0_uv1.zw*bary.x+tri.uv2_pad.xy*bary.y;
        // Mirroring keeps height and albedo continuous at tile boundaries.
        float2 side = frac(uv*0.5)*2.0-1.0;
        float2 du = tri.uv0_uv1.zw - tri.uv0_uv1.xy;
        float2 dv = tri.uv2_pad.xy - tri.uv0_uv1.xy;
        float pixel = max(length(du*db.x+dv*db.y),length(du*db.z+dv*db.w));
        float2 grad;
        if (packed) {
            // Clockwise from the top left: albedo, OpenGL normal, height, ARM.
            // Mirrored UVs keep the relief and all channels in registration.
            if (relief > 0.0) {
                tri.atlas.xy = origin + tri.atlas.zw;
                float2 shift = float2(view[j],view[k]) * (relief / max(0.35,abs(view[i])));
                // Resolve virtual height layers only where the projected relief
                // spans pixels. Interpolate the crossing between adjacent layers.
                float lod = smoothstep(0.8,3.0,length(shift)/max(1e-8,pixel))*smoothstep(0.1,0.6,w[i]);
                float h = sample_surface(tri,db,1.0-abs(side),0.0,grad).r;
                if (lod > 0.0) {
                    float gap = 0.0;
                    for (uint layer=0u; layer<=4u; ++layer) {
                        float z = 1.0-float(layer)*0.25;
                        float2 at = frac((uv+shift*(z-0.5))*0.5)*2.0-1.0;
                        float d = z - (layer==2u ? h : sample_surface(tri,db,1.0-abs(at),0.0,grad).r);
                        if (d<=0.0) {
                            float surface = z+0.25*(-d)/max(1e-6,gap-d);
                            h = lerp(h,surface,lod);
                            break;
                        }
                        gap=d;
                    }
                }
                side = frac((uv+shift*(h-0.5))*0.5)*2.0-1.0;
            }
            float2 st = 1.0-abs(side);
            tri.atlas.xy = origin;
            color += w[i] * sample_surface(tri,db,st,0.0,grad);
            tri.atlas.y += tri.atlas.w;
            arm += w[i] * sample_surface(tri,db,st,0.0,grad).rgb;
            tri.atlas.xy = origin + float2(tri.atlas.z,0.0);
            float3 mapped = 2.0 * sample_surface(tri,db,st,0.0,grad).rgb-1.0;
            grad = float2(-mapped.x, mapped.y) / max(0.25, mapped.z);
        } else {
            color += w[i]*sample_surface(tri,db,1.0-abs(side),relief,grad);
        }
        grad *= -sign(side)*w[i];
        slope[j] += grad.x;
        slope[k] += grad.y;
    }
    if (primary && grain.y>0.0) {
        // A continuous 3D wave sum has no cells or UV seam. Only the filter
        // bandwidth depends on the camera. Evaluate one band per visible octave.
        float3 e = (tri.v1.xyz-tri.v0.xyz)*grain.x;
        float3 f = (tri.v2.xyz-tri.v0.xyz)*grain.x;
        float3 point = tri.v0.xyz*grain.x + e*bary.x + f*bary.y;
        float3 dx = e*db.x + f*db.y, dy = e*db.z + f*db.w;
        float width = max(length(dx),length(dy));
        float strength = grain.y;
        SurfaceDetail detail=surface_detail(point,width,0.76,true);
        slope+=strength*(detail.slope+0.42*detail.fine.yzw);
        color.rgb*=max(0.,1.+strength*(0.25*dot(detail.layers,float4(1.))+0.57*detail.fine.x));
        arm.y=saturate(sqrt(arm.y*arm.y+strength*strength*detail.variance));
    }
    slope -= n*dot(n,slope);
    return color;
}

float4 surface_color(RtTriangle tri, RtInstance placement, float2 bary, float3 view, inout float3 n, out float3 arm)
{
    float w = 1.0 - bary.x - bary.y;
    arm = float3(1.0, tri.v0.w, tri.v1.w);
    float4 base = tri.c0 * w + tri.c1 * bary.x + tri.c2 * bary.y;
    bool object_space = (uint(tri.uv2_pad.w) & 4u) != 0u;
    if (tri.n0.w > 0.5 || (object_space && any(view != float3(0.))))
    {
        float4 db = float4(0.0);
        if (object_space || (uint(tri.uv2_pad.w) & 1u) == 0u)
            db = barycentric_derivatives(tri, placement, bary);
        float4 texel;
        if (object_space) {
            float3 slope;
            texel=triplanar_color(tri,db,bary,n,any(view != float3(0.0)) ? tri.uv0_uv1.y : 0.0,view,slope,arm);
            n=safe_normalize(n-slope,n);
        } else {
            float2 uv = tri.uv0_uv1.xy * w + tri.uv0_uv1.zw * bary.x + tri.uv2_pad.xy * bary.y;
            float2 wrapped = float2(
                wrap_texture_coordinate(uv.x, uint(tri.n1.w + 0.5)),
                wrap_texture_coordinate(uv.y, uint(tri.n2.w + 0.5))
            );
            float2 unused;
            texel=sample_surface(tri, db, wrapped,0.0,unused);
        }
        base *= tri.n0.w > 1.5 ? unpremultiply_rgba(texel) : texel;
    }
    return base;
}

[noinline]
bool scene_hit_accepted(uint placement, uint primitive, float2 bary)
{
    uint index = instances[placement].span.x + primitive;
    RtTriangle tri = triangles[index];
    if (tri.v2.w == 0.0) return true;
    float3 n=safe_normalize(tri.n0.xyz*(1.0-bary.x-bary.y)+tri.n1.xyz*bary.x+tri.n2.xyz*bary.y,float3(0.,0.,1.));
    float3 unused;
    return material_hit_accepted(index, bary, tri.v2.w < 0.0 ? 2u : 1u,
        surface_color(tri, instances[placement], bary,float3(0.0),n,unused).a, tri.v2.w);
}

bool hit_aabb(float3 bmin, float3 bmax, float3 ro, float3 inv_rd, float t_min, float t_max)
{
    float3 t0 = (bmin - ro) * inv_rd;
    float3 t1 = (bmax - ro) * inv_rd;
    float3 n = min(t0, t1);
    float3 f = max(t0, t1);
    return max(max(max(n.x, n.y), n.z), t_min) <= min(min(min(f.x, f.y), f.z), t_max);
}

float3 inverse_ray(float3 d)
{
    return select(d < 0.0, float3(-1.0), float3(1.0)) / max(abs(d), float3(1e-20));
}

float3 instance_local(RtInstance inst, float3 v, float w)
{
    float4 h=float4(v,w);
    return float3(dot(inst.row_x,h),dot(inst.row_y,h),dot(inst.row_z,h));
}

[noinline]
bool trace_scene_hit(
    float3 origin,
    float3 direction,
    float t_min,
    float t_max,
    out uint hit_tri,
    out float2 hit_uv,
    out float hit_t,
    out uint hit_instance)
{
    hit_tri = 0xFFFFFFFFu;
    hit_instance = 0u;
    hit_uv = float2(0.0);
    hit_t = t_max;
    if (params.tri_count == 0u) return false;
    float3 inv_direction = inverse_ray(direction);
    uint top = 0u;
    uint end = bvh_nodes[0].range.z;
    while (top < end)
    {
        RtBvhNode outer = bvh_nodes[top];
        if (!hit_aabb(outer.bmin.xyz, outer.bmax.xyz, origin, inv_direction, t_min, hit_t))
        {
            top = outer.range.z;
            continue;
        }
        top++;
        if (outer.range.y == 0u) continue;
        uint placement = outer.range.x;
        RtInstance inst = instances[placement];
        float3 ro = instance_local(inst,origin,1.);
        float3 rd = instance_local(inst,direction,0.);
        float3 inv_rd = inverse_ray(rd);
        uint node_idx = inst.span.y;
        uint node_end = bvh_nodes[node_idx].range.z;
        while (node_idx < node_end)
        {
            RtBvhNode node = bvh_nodes[node_idx];
            if (!hit_aabb(node.bmin.xyz, node.bmax.xyz, ro, inv_rd, t_min, hit_t))
            {
                node_idx = node.range.z;
                continue;
            }
            node_idx++;
            for (uint k = 0u; k < node.range.y; ++k)
            {
                uint tid = node.range.x + k;
                RtTriangle tri = triangles[inst.span.x + tid];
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
                if (t >= t_min && t < hit_t && scene_hit_accepted(placement, tid, float2(u, v)))
                {
                    hit_t = t;
                    hit_tri = tid;
                    hit_instance = placement;
                    hit_uv = float2(u, v);
                }
            }
        }
    }
    return hit_tri != 0xFFFFFFFFu;
}

float3 transform_normal(RtInstance obj, float3 local, float3 fallback)
{
    return safe_normalize(local.x*obj.row_x.xyz + local.y*obj.row_y.xyz + local.z*obj.row_z.xyz, fallback);
}

// Project the hit onto the vertex tangent planes on the convex side.
// Barycentric weights make this offset vanish at vertices and agree on shared edges.
float3 raised_origin(RtTriangle tri, RtInstance obj, float3 weights, float3 smooth_n)
{
    float3 p = weights.x*tri.v0.xyz + weights.y*tri.v1.xyz + weights.z*tri.v2.xyz;
    float3x3 planes = float3x3(tri.n0.xyz,tri.n1.xyz,tri.n2.xyz);
    float3 h = float3(dot(tri.n0.xyz,tri.v0.xyz-p),dot(tri.n1.xyz,tri.v1.xyz-p),dot(tri.n2.xyz,tri.v2.xyz-p));
    float3 orientation = float3(dot(obj.row_x.xyz,smooth_n),dot(obj.row_y.xyz,smooth_n),dot(obj.row_z.xyz,smooth_n));
    float3 alignment = mul(planes,orientation);
    float3 lift = max(0.0,h*sign(alignment)) / max(0.5*length(orientation),abs(alignment));
    return smooth_n * dot(weights,lift);
}

float3 cosine_hemisphere(float3 n, float2 uv)
{
    float r = sqrt(uv.x);
    float phi = 6.28318530718 * uv.y;
    float x = r * cos(phi);
    float y = r * sin(phi);
    float z = sqrt(max(0.0, 1.0 - uv.x));
    float3 up = abs(n.z) < 0.999 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0);
    float3 tangent = safe_normalize(cross(up, n), float3(1.0, 0.0, 0.0));
    float3 bitangent = cross(n, tangent);
    return safe_normalize(tangent * x + bitangent * y + n * z, n);
}

float3 cosine_hemisphere(float3 n, inout uint rng)
{
    float radius = rand01(rng);
    return cosine_hemisphere(n, float2(radius, rand01(rng)));
}

// Backward random walk through a closed, homogeneous scattering solid.
// Collision distances are exponential. The color is single-scatter albedo.
[noinline]
bool walk_solid(uint placement, float mfp, float3 albedo, inout uint rng,
                inout float3 pos, inout float3 normal, inout float3 weight)
{
    float3 origin=pos-normal*0.006;
    float3 dir=cosine_hemisphere(-normal,rng);
    for (uint i=0u; i<32u; ++i)
    {
        float path=-mfp*log(max(1e-7,1.0-rand01(rng)));
        uint tri, inst;
        float2 uv;
        float t;
        if (trace_scene_hit(origin,dir,1e-4,path,tri,uv,t,inst))
        {
            if (inst != placement) return false;
            RtInstance obj=instances[inst];
            RtTriangle hit=triangles[obj.span.x+tri];
            float3 n=cross(hit.v1.xyz-hit.v0.xyz,hit.v2.xyz-hit.v0.xyz);
            normal=transform_normal(obj,n,dir);
            if (dot(normal,dir)<0.0) normal=-normal;
            pos=origin+dir*t+normal*0.003;
            return true;
        }
        origin+=dir*path;
        weight*=albedo;
        if (i>=3u) {
            float survive=clamp(max(weight.x,max(weight.y,weight.z)),0.05,0.95);
            if (rand01(rng)>=survive) return false;
            weight/=survive;
        }
        float z=2.0*rand01(rng)-1.0;
        float angle=6.2831853*rand01(rng);
        dir=float3(sqrt(max(0.0,1.0-z*z))*float2(cos(angle),sin(angle)),z);
    }
    return false;
}

float3 eval_sky(float3 rd)
{
    float t = saturate(rd.y * 0.5 + 0.5);
    return lerp(params.sky_horizon.rgb, params.sky_top.rgb, t);
}

// Gabor density in a Gaussian envelope. Integrate in standard deviations
// along each clipped chord, so even narrow layers get their own samples.
float3 to_world(float3 v, float w)
{
    float4 p = float4(v, w);
    return float3(dot(params.camera_to_world[0], p), dot(params.camera_to_world[1], p),
        dot(params.camera_to_world[2], p));
}

[noinline]
float optical_depth(float3 origin, float3 direction, float limit, float footprint,
                    float offset, float pick, out float distance)
{
    float3 ro = to_world(origin, 1.0);
    float3 rd = to_world(direction, 0.0);
    float mass = 0.0;
    distance = 0.0;
    for (uint i = 0; i < uint(params.sampling.z); i++)
    {
        float4 center = params.volume[3*i];
        float4 inv = params.volume[3*i+1];
        float4 wave = params.volume[3*i+2];
        float3 a = (ro - center.xyz) * inv.xyz;
        float3 b = rd * inv.xyz;
        float scale = rsqrt(dot(b,b));
        float3 axis = b * scale;
        float mid = -dot(a,axis);
        float3 closest = a + mid * axis;
        float r2 = dot(closest,closest);
        float lo = max(-4.0, -mid);
        float hi = min(4.0, limit/scale-mid);
        if (lo >= hi || r2 >= 36.0) continue;
        float density = center.w * exp(-0.5*r2) * scale;
        float frequency = inv.w>0.0 ? dot(wave.xyz,axis) : 0.0;
        float phase = dot(wave.xyz,closest) + wave.w;
        // Gaussian pixel filter in the plane normal to the ray.
        float3 omega = wave.xyz * inv.xyz;
        float3 transverse = omega - rd * dot(omega,rd);
        float radius = footprint * max(0.0,mid*scale) * 0.425;
        float amplitude = footprint>0.0 ? inv.w * exp(-0.5*dot(transverse,transverse)*radius*radius) : inv.w;
        float count = ceil((hi-lo) * (2.0 + abs(frequency)*0.75));
        float step = (hi-lo)/count;
        for (uint j=0; j<uint(count); j++)
        {
            float t=lo+(float(j)+offset)*step;
            float weight = density * step * exp(-0.5*t*t);
            if (amplitude>0.00001) weight*=1.0+amplitude*cos(phase+frequency*t);
            if (pick<0.0) {mass+=weight;continue;}
            // Streaming weighted selection, remapping one uniform variate.
            float total = mass + weight;
            if (weight > 0.0)
            {
                float value = pick*total;
                if (value < weight) {
                    distance = (mid+t)*scale;
                    pick = value/weight;
                } else {
                    pick = (value-weight)/max(1e-30,mass);
                }
                mass = total;
            }
        }
    }
    return mass;
}

float visibility_fog(float3 ro, float3 rd, float limit)
{
    float unused;
    return exp(-optical_depth(ro,rd,limit,0.0,0.5,-1.0,unused));
}

float scatter_phase(float3 rd,float3 sun) {
    float g = params.scatter.w;
    float den = max(1e-6, 1.0+g*g-2.0*g*dot(rd,sun));
    return (1.0-g*g)/(12.56637061*den*sqrt(den));
}

float3 volume_light(float3 ro, float3 rd, float end, float3 sun, float sample_u,
                    float offset, out float transmittance)
{
    float loc;
    float pixel = abs(params.weight_z) / params.zoom;
    float tau = optical_depth(ro,rd,end,pixel,offset,sample_u,loc);
    transmittance = exp(-tau);
    if (tau <= 0.0 || all(params.scatter.rgb==float3(0.0))) return float3(0.0);
    float3 pos = ro + loc*rd;
    float3 ambient = eval_sky(rd)*(1.0-transmittance);
    uint tri, inst;
    float2 uv;
    float t;
    if (params.light_dir.w==0.0 || trace_scene_hit(pos,sun,1e-3,1e5,tri,uv,t,inst))
        return params.scatter.rgb*ambient;
    float phase=scatter_phase(rd,sun);
    float tr = visibility_fog(ro,rd,loc)*visibility_fog(pos,sun,1e5);
    return params.scatter.rgb*(ambient+params.sun.rgb*params.light_dir.w*phase*tau*tr);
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

#include "landscape.slang"

void store_color(uint2 xy,float3 linear_rgb,float alpha) {
    float3 srgb=linear_to_srgb_rgb(saturate(linear_rgb));
    uint4 q=uint4(round(float4(srgb,alpha)*255.));
    output_pixels[xy.y*params.row_stride+xy.x]=q.r|(q.g<<8u)|(q.b<<16u)|(q.a<<24u);
}

void camera_ray(uint2 tid,float jx,float jy,out float3 ro,out float3 rd) {
    float sx = (float(tid.x) + jx) - float(params.width) * 0.5;
    float sy = -((float(tid.y) + jy) - float(params.height) * 0.5);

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

}

// Independently shift the Hammersley pixel, volume phase and R2 disk.
void primary_sample(uint s,uint spp,float2 scramble,float phase,float2 solar,
                    out float2 jitter,out float u,out float2 disk) {
    jitter=frac(scramble+float2(float(s)/float(spp),float(reversebits(s))*2.32830643654e-10));
    u=frac(phase+float(s)*0.618033989);
    disk=frac(solar+float(s)*float2(0.754877666,0.569840291));
}

float3 sample_sun(float3 key_dir,float3 side,float3 up,float2 disk) {
    float angle=disk.x*6.2831853;
    return normalize(key_dir+params.sampling.x*sqrt(disk.y)*(side*cos(angle)+up*sin(angle)));
}

struct BedVertex {
    float4 position : SV_Position;
    nointerpolation uint stage : TEXCOORD0;
};
[shader("vertex")]
BedVertex bed_vertex(uint id : SV_VertexID,uint stage : SV_InstanceID) {
    BedVertex vertex;
    vertex.position=float4(id==1u ? 3. : -1., id==2u ? 3. : -1.,0.,1.);
    vertex.stage=stage;
    return vertex;
}

struct BedLighting {
    float4 direct : SV_Target0;
    float4 irradiance : SV_Target1;
    float4 albedo : SV_Target2;
};

// Two-channel octahedral normal, including the underside of overhangs.
float2 oct_fold(float2 xy) {
    return (1.-abs(xy.yx))*float2(xy.x<0. ? -1. : 1.,xy.y<0. ? -1. : 1.);
}
float3 guide_normal(float2 xy) {
    float3 n=float3(xy,1.-abs(xy.x)-abs(xy.y));
    if (n.z<0.) n.xy=oct_fold(n.xy);
    return normalize(n);
}

// Shifted 2D Sobol sequence. The second coordinate is the binary Pascal
// transform of the index. Three butterfly stages cover the 256-sample cap.
// Each power-of-two prefix stratifies both axes, even after early exit.
float2 progressive_jitter(uint i,float2 shift) {
    uint j=i;
    j^=(j&0xaau)>>1u;
    j^=(j&0xccu)>>2u;
    j^=(j&0xf0u)>>4u;
    uint2 bits=uint2(reversebits(i),reversebits(j))>>8u;
    return float2(bits^uint2(shift*16777216.))*(1./16777216.);
}

// Only one tile is in flight. The first four queue words describe its
// origin, width and area. The next two count low and high variance pixels.
// Push from opposite ends so the second draw runs equal budgets together.
RWStructuredBuffer<Atomic<uint>> sample_queue;
struct SampleSums {
    float4 light;
    float4 indirect;
    float4 normal;
    float4 color;
};
RWStructuredBuffer<SampleSums> sample_sums;

BedLighting finish_lighting(SampleSums sums,float spp) {
    float3 n=safe_normalize(sums.normal.xyz,float3(0.,0.,1.));
    n/=dot(abs(n),float3(1.));
    float2 oct=n.z<0. ? oct_fold(n.xy) : n.xy;
    float3 albedo=max(0.002,sums.color.xyz/spp);
    BedLighting outp;
    outp.direct=float4(max(0.,sums.light.xyz-sums.indirect.xyz)/spp,sums.normal.w/max(1.,sums.light.w));
    outp.irradiance=float4(sums.indirect.xyz/(spp*albedo),oct.x);
    outp.albedo=float4(albedo,oct.y);
    return outp;
}

SampleSums trace_samples(uint2 tid,uint stage,uint count,out float3 m2) {
    uint spp=max(params.samples,1u);
    uint rng=(tid.x*1973u)^(tid.y*9277u)^26699u;
    if (stage==2u) rng=mix_bits(rng^GOLDEN_RATIO_32);
    float2 scramble=float2(rand01(rng),rand01(rng));
    float phase=rand01(rng);
    float2 solar=float2(rand01(rng),rand01(rng));
    float4 shift=float4(rand01(rng),rand01(rng),rand01(rng),rand01(rng));
    float3 sun=safe_normalize(params.light_dir.xyz,float3(0.,0.,1.));
    float3 side=safe_normalize(cross(sun,float3(0.,0.,1.)),float3(1.,0.,0.));
    float3 up=cross(sun,side);
    SampleSums sums=(SampleSums)0;
    float3 mean=0.;
    m2=0.;
    [loop] for (uint s=0;s<count;s++) {
        float2 jitter,disk;
        float u;
        primary_sample(s,spp,scramble,phase,solar,jitter,u,disk);
        if (stage!=0u) jitter=progressive_jitter(s,scramble);
        float3 ro,rd;
        camera_ray(tid,jitter.x,jitter.y,ro,rd);
        BounceGuide g;
        float3 radiance=landscape_radiance(ro,rd,sample_sun(sun,side,up,disk),u,rand01(rng),
                                         frac(shift+float4(jitter.x,u,disk)),g);
        sums.light+=float4(radiance,g.depth>0. ? 1. : 0.);
        sums.indirect.xyz+=g.indirect;
        sums.color.xyz+=g.color;
        sums.normal+=float4(g.normal,g.depth);
        if (stage==1u) {
            float3 shown=linear_to_srgb_rgb(aces_filmic(params.sampling.y*max(0.,radiance)));
            float3 delta=shown-mean;
            mean+=delta/float(s+1u);
            m2+=delta*(shown-mean);
        }
    }
    return sums;
}

[shader("fragment")]
BedLighting bed_fragment(BedVertex input) {
    uint spp=max(1u,params.samples);
    float3 unused;
    SampleSums sums=trace_samples(uint2(input.position.xy),0u,spp,unused);
    return finish_lighting(sums,float(spp));
}

[shader("fragment")]
BedLighting bed_adaptive(BedVertex input) {
    uint2 tid=uint2(input.position.xy);
    uint stage=input.stage;
    uint spp=params.samples;
    uint minimum=uint(params.adaptive.x);
    uint pilot=uint(params.adaptive.z);
    uint2 offset=uint2(sample_queue[0].load(),sample_queue[1].load());
    uint width=sample_queue[2].load();
    uint area=sample_queue[3].load();
    uint slot=(tid.y-offset.y)*width+tid.x-offset.x;
    if (stage==3u) return finish_lighting(sample_sums[slot],float(spp));
    uint count=pilot;
    if (stage==2u) {
        count=(slot<sample_queue[4].load() ? minimum : spp)-pilot;
        slot=sample_queue[6u+slot].load();
        tid=offset+uint2(slot%width,slot/width);
    }
    float3 m2;
    SampleSums sums=trace_samples(tid,stage,count,m2);
    if (stage==1u) {
        bool uniformCoverage=sums.light.w==0. || sums.light.w==float(pilot);
        bool quiet=uniformCoverage && all(m2<=params.adaptive.y);
        uint index;
        if (quiet) index=sample_queue[4].add(1u);
        else index=area-1u-sample_queue[5].add(1u);
        sample_queue[6u+index].store(slot);
    } else {
        // Independent production shifts and a fixed pilot weight avoid
        // overweighting pilot rays that happen to miss a partial shadow.
        SampleSums previous=sample_sums[slot];
        float weight=float(spp-pilot)/float(count);
        sums.light=previous.light+weight*sums.light;
        sums.indirect=previous.indirect+weight*sums.indirect;
        sums.normal=previous.normal+weight*sums.normal;
        sums.color=previous.color+weight*sums.color;
    }
    sample_sums[slot]=sums;
    return (BedLighting)0;
}

// Resolve in linear light. Only the diffuse irradiance crosses pixel boundaries.
[shader("fragment")]
float4 bed_resolve(float4 position : SV_Position) : SV_Target {
    int2 pos=int2(position.xy);
    float4 lit=bed_layers.Load(int4(pos,0,0));
    float4 indirect=bed_layers.Load(int4(pos,1,0));
    float4 color=bed_layers.Load(int4(pos,2,0));
    if (lit.w>0. && params.sampling.w>0.) {
        float3 n=guide_normal(float2(indirect.w,color.w));
        float range=max(1.e-7,abs(params.weight_z)*lit.w/params.zoom);
        float3 sum=0.;
        float weight=0.;
        for (int y=-3;y<=3;y++) for (int x=-3;x<=3;x++) {
            int2 xy=pos+int2(x,y);
            if (any(xy<0) || xy.x>=int(params.width) || xy.y>=int(params.height)) continue;
            float depth=bed_layers.Load(int4(xy,0,0)).w;
            if (depth<=0.) continue;
            float4 other=bed_layers.Load(int4(xy,1,0));
            float3 m=guide_normal(float2(other.w,bed_layers.Load(int4(xy,2,0)).w));
            float delta=abs(lit.w-depth)/range;
            float w=exp2(-0.18*float(x*x+y*y)-0.14*delta-4.5*(1.-saturate(dot(n,m))));
            sum+=w*other.xyz;
            weight+=w;
        }
        indirect.xyz=sum/max(1.e-6,weight);
    }
    float3 rgb=aces_filmic(params.sampling.y*(lit.xyz+color.xyz*indirect.xyz));
    return float4(linear_to_srgb_rgb(saturate(rgb)),1.);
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

    float2 scramble = float2(rand01(rng),rand01(rng));
    float phase_offset = rand01(rng);
    float2 sun_shift = float2(rand01(rng), rand01(rng));
    float3 side = safe_normalize(cross(key_dir,float3(0.,0.,1.)),float3(1.,0.,0.));
    float3 up = cross(key_dir, side);
    for (uint s = 0u; s < spp; ++s)
    {
        float2 jitter,disk;
        float u;
        primary_sample(s,spp,scramble,phase_offset,sun_shift,jitter,u,disk);
        float3 ro,rd;
        camera_ray(tid.xy,jitter.x,jitter.y,ro,rd);
        float3 throughput = float3(1.0);
        float3 radiance = float3(0.0);
        float sample_alpha = 0.0;

        for (uint bounce = 0u; bounce <= uint(params.sampling.w); ++bounce)
        {
            uint hit_tri, hit_instance;
            float2 hit_uv;
            float hit_t;
            if (bounce > 0u) disk = float2(rand01(rng), rand01(rng));
            float3 jitter_l=sample_sun(key_dir,side,up,disk);
            bool found=trace_scene_hit(ro, rd, 1e-3, 1e5, hit_tri, hit_uv, hit_t, hit_instance);
            if (params.sampling.z>0.0)
            {
                float tr;
                radiance+=throughput*volume_light(ro,rd,found?hit_t:1e5,jitter_l,u,rand01(rng),tr);
                throughput*=tr;
                if (!found) {
                    if (bounce==0u) sample_alpha=1.0-tr;
                    else radiance+=throughput*eval_sky(rd);
                    break;
                }
            }
            if (!found)
            {
                if (bounce > 0u)
                {
                    radiance += throughput * eval_sky(rd);
                }
                break;
            }

            RtInstance placement = instances[hit_instance];
            RtTriangle tri = triangles[placement.span.x + hit_tri];
            float w = 1.0 - hit_uv.x - hit_uv.y;
            float3 local = tri.n0.xyz * w + tri.n1.xyz * hit_uv.x + tri.n2.xyz * hit_uv.y;
            local=safe_normalize(local,float3(0.0,0.0,1.0));
            float3 arm;
            float3 view = float3(0.0);
            if (bounce == 0u) {
                view = -float3(dot(placement.row_x.xyz, rd), dot(placement.row_y.xyz, rd), dot(placement.row_z.xyz, rd));
                view = safe_normalize(view,local);
            }
            float3 geometric = cross(tri.v1.xyz-tri.v0.xyz,tri.v2.xyz-tri.v0.xyz);
            float3 face = transform_normal(placement,geometric,-rd);
            float facing = dot(face,rd)>0.0 ? -1.0 : 1.0;
            face *= facing;
            float3 smooth_n = transform_normal(placement,local,face);
            float flip = dot(smooth_n,face)<0.0 ? -1.0 : 1.0;
            smooth_n *= flip;
            float4 base = surface_color(tri, placement, hit_uv,view,local,arm);
            float3 n = transform_normal(placement,local,smooth_n) * flip;
            // Keep the mapped normal on the visible hemisphere without snapping
            // entire patches of grazing relief back to a triangle's flat normal.
            n = safe_normalize(n - rd * max(0.0,dot(n,rd)),smooth_n);
            float3 hit_pos = ro + rd * hit_t + face * 0.003;
            base.rgb *= linear_rgb8(placement.span.z);
            if (bounce == 0u) sample_alpha = 1.0;
            if ((uint(tri.uv2_pad.w) & 2u) != 0u)
            {
                if (bounce == 0u && params.sampling.z==0.0)
                    unlit += float4(base.rgb, 1.0);
                else
                    radiance += throughput * base.rgb;
                break;
            }
            if (bounce == 0u && params.haze.w > 0.0)
            {
                float transmittance = exp(-params.haze.w * hit_t);
                radiance += params.haze.rgb * (1.0 - transmittance);
                throughput *= transmittance;
            }
            float3 albedo = base.rgb;
            float roughness = clamp(arm.y, 0.05, 1.0);
            float metallic = saturate(arm.z);

            if (tri.v1.w>1.0)
            {
                float f0=(tri.v1.w-1.0)/(tri.v1.w+1.0);
                float fresnel=lerp(f0*f0,1.0,pow(saturate(1.0+dot(rd,n)),5.0));
                radiance+=throughput*(1.0-fresnel)*albedo*eval_sky(n);
                throughput*=fresnel;
                rd=reflect(rd,n);
                if (dot(rd,face)<0.0) rd=reflect(rd,face);
                ro=hit_pos;
                if (bounce==uint(params.sampling.w)) radiance+=throughput*eval_sky(rd);
                continue;
            }
            bool solid = tri.v1.w<0.0;
            if (solid) {
                if (!walk_solid(hit_instance,-tri.v1.w,albedo,rng,hit_pos,face,throughput)) break;
                n=face;
                albedo=float3(1.0);
                roughness=1.0;
            }
            // Direct key-light with hardware/BVH shadow ray.
            float transmission = float(uint(tri.uv2_pad.w)>>3u)/255.0;
            float cosine=dot(n,jitter_l);
            bool backlit=cosine<0.0 && transmission>0.0;
            float ndl=backlit ? -cosine*transmission : max(cosine,0.0)*(1.0-transmission);
            if (!solid && transmission==0.0 && cosine>0.0) {
                // Smooth the shadow terminator in the unperturbed shading frame.
                float g = saturate(dot(smooth_n,jitter_l) / max(1e-6,cosine*dot(smooth_n,n)));
                ndl *= g*(1.0+g*(1.0-g));
            }
            if (ndl > 0.0)
            {
                uint sh_tri, sh_instance;
                float2 sh_uv;
                float sh_t;
                float3 shadow_origin=backlit ? hit_pos-face*0.006 : hit_pos;
                if (!solid && !backlit && dot(smooth_n,jitter_l)<0.35) {
                    float3 lift = raised_origin(tri,placement,float3(w,hit_uv),smooth_n);
                    shadow_origin += lift*(1.0-smoothstep(0.0,0.35,dot(smooth_n,jitter_l)));
                }
                bool occluded = trace_scene_hit(shadow_origin, jitter_l, 1e-3, 1e5, sh_tri, sh_uv, sh_t, sh_instance);
                if (!occluded)
                {
                    float3 h = safe_normalize(jitter_l - rd, n);
                    float ndh = max(dot(n, h), 0.0);
                    float spec_pow = lerp(64.0, 4.0, roughness);
                    float spec = pow(ndh, spec_pow) * lerp(0.08, 0.85, metallic);
                    float3 diff = albedo * (1.0 - metallic);
                    float att = params.sampling.z>0.0 ? visibility_fog(shadow_origin,jitter_l,1e5) : 1.0;
                    if (backlit || solid) spec=0.0;
                    radiance += throughput * (diff + float3(spec)) * ndl * key_intensity * params.sun.rgb * att;
                }
            }

            throughput *= arm.x;
            // A constant fill on the first bounce washes out contact shadows.
            if (bounce == uint(params.sampling.w))
                radiance += throughput * albedo * eval_sky(n) * 0.33;

            if (bounce == uint(params.sampling.w)) break;
            // Cosine-weighted diffuse / glossy bounce.
            float3 diffuse_dir = cosine_hemisphere(n, rng);
            // Sample diffuse dielectrics over the full cosine lobe. A biased
            // mirror direction sends grazing bounces back into the mesh.
            rd = metallic > 0.0 ? safe_normalize(lerp(reflect(rd,n), diffuse_dir, roughness), diffuse_dir) : diffuse_dir;
            if (dot(rd,face)<0.0) rd=reflect(rd,face);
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
    float3 lit_rgb = aces_filmic(params.sampling.y * accum / max(1e-6, lit_count));
    float3 linear_rgb = (lit_rgb * lit_count + unlit.rgb) / max(1e-6, alpha_accum);
    store_color(tid.xy,linear_rgb,alpha);
}
