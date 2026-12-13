module render_3d_outline;

import render_3d_abi;
import render_3d_sampling;
import render_3d_toon;

static const uint OUTLINE_NOISE_X_CHANNEL = 0x68bc21ebu;
static const uint OUTLINE_NOISE_Y_CHANNEL = 0x02e5be93u;
static const uint OUTLINE_NOISE_WIDTH_CHANNEL = 0x967a889bu;
static const uint OUTLINE_NOISE_HASH_X = 0x9e3779b9u;
static const uint OUTLINE_NOISE_HASH_Y = 0x85ebca6bu;
static const uint OUTLINE_NOISE_HASH_Z = 0xc2b2ae35u;
static const float OUTLINE_UINT_TO_UNIT_FLOAT = 1.0 / 4294967296.0;
static const float OUTLINE_DETECTION_THRESHOLD = 0.1;
static const uint OUTLINE_DOG_RING_COUNT = 3u;
static const int OUTLINE_CONTINUATION_STEPS = 3;
static const float OUTLINE_EDGE_PEAK_RATIO = 2.0;

public static const float OUTLINE_MINIMUM_WIDTH = 0.25;
public static const int OUTLINE_MAXIMUM_WIDTH = 16;

public struct OutlineSurface {
    public uint hit;
    public float3 normal;
    public float depth;
    public float facing;
};

public interface IOutlineTracer {
    OutlineSurface trace(float2 position, uint2 dimensions, uint sample_index);
}

public interface IRegionOutlineStorage {
    float4 guide(float2 position, uint2 dimensions);
    float2 distance(float2 position, uint2 dimensions);
}

struct OutlineContext {
    float2 position;
    uint2 dimensions;
    OutlineSurface center;
    ToonSettings settings;
};

float outline_noise_value(int3 cell, uint channel, ToonSettings s) {
    uint state = asuint(cell.x) * OUTLINE_NOISE_HASH_X ^ asuint(cell.y) * OUTLINE_NOISE_HASH_Y
        ^ asuint(cell.z) * OUTLINE_NOISE_HASH_Z ^ s.outline_noise_seed ^ channel;
    return float(hash_finalize(state)) * OUTLINE_UINT_TO_UNIT_FLOAT;
}

float outline_noise_plane(int3 cell, uint channel, ToonSettings s, float2 blend) {
    float a = lerp(outline_noise_value(cell, channel, s), outline_noise_value(cell + int3(1, 0, 0), channel, s), blend.x);
    float b = lerp(outline_noise_value(cell + int3(0, 1, 0), channel, s), outline_noise_value(cell + int3(1, 1, 0), channel, s), blend.x);
    return lerp(a, b, blend.y);
}

float outline_noise(float2 position, float frequency, uint channel, ToonSettings s) {
    float3 point = float3(position * frequency, s.outline_noise_evolution);
    int3 cell = int3(floor(point));
    float3 blend = frac(point);
    blend = blend * blend * (3.0 - 2.0 * blend);
    return lerp(
        outline_noise_plane(cell, channel, s, blend.xy),
        outline_noise_plane(cell + int3(0, 0, 1), channel, s, blend.xy),
        blend.z) * 2.0 - 1.0;
}

public void outline_variation(float2 position, ToonSettings s, out float2 offset, out float width) {
    offset = float2(0.0);
    width = 0.0;
    if (s.outline_offset_variation > 0.0)
        offset = s.outline_offset_variation * float2(
            outline_noise(position, s.outline_frequency.x, OUTLINE_NOISE_X_CHANNEL, s),
            outline_noise(position, s.outline_frequency.x, OUTLINE_NOISE_Y_CHANNEL, s));
    if (s.outline_width_variation > 0.0)
        width = s.outline_width_variation * outline_noise(position, s.outline_frequency.y, OUTLINE_NOISE_WIDTH_CHANNEL, s);
}

public float outline_clamp_width(float w) { return clamp(w, OUTLINE_MINIMUM_WIDTH, float(OUTLINE_MAXIMUM_WIDTH)); }
public float varied_outline_width(float v, ToonSettings s) { return outline_clamp_width(s.outline_width + v); }
public float outline_binary_coverage(float c, ToonSettings s) { return c >= OUTLINE_DETECTION_THRESHOLD / s.outline_aggressiveness ? 1.0 : 0.0; }

public float4 composite_outline(float4 color, float coverage, ToonSettings s) {
    float alpha = s.outline_color.a * s.outline_opacity * coverage;
    color.rgb = lerp(color.rgb, s.outline_color.rgb, alpha);
    color.a = max(color.a, alpha);
    return color;
}

bool outline_guide_hit(float4 guide) { return guide.w < RAY_MAXIMUM; }
float relative_depth_diff(float a, float b) { return abs(a - b) / max(min(a, b), RAY_MINIMUM); }
float outline_relative_depth(OutlineSurface c, OutlineSurface s) { return c.hit != 0 && s.hit != 0 ? (s.depth - c.depth) / max(c.depth, RAY_MINIMUM) : 0.0; }
float3 outline_sampled_normal(OutlineSurface c, OutlineSurface s) { return c.hit != 0 && s.hit != 0 ? s.normal : c.normal; }
float outline_threshold_response(float v, float t) { return saturate((v - t) / max(t, RAY_MINIMUM)); }

bool directional_outline_crease<T : IRegionOutlineStorage>(
    float2 pos, float2 dir, uint2 dims, float depth_thresh, float normal_thresh, T storage) {
    float4 center = storage.guide(pos, dims);
    float4 neighbor = storage.guide(pos + dir, dims);
    if (!outline_guide_hit(center) || !outline_guide_hit(neighbor))
        return false;

    float depth_change = relative_depth_diff(center.w, neighbor.w);
    float normal_change = 1.0 - dot(center.xyz, neighbor.xyz);
    if (depth_change <= depth_thresh && normal_change <= normal_thresh)
        return false;

    float cont_depth = 0.0, cont_normal = 0.0;
    float4 prev = neighbor;
    for (int step = 2; step <= OUTLINE_CONTINUATION_STEPS + 1; ++step) {
        float4 next = storage.guide(pos + dir * step, dims);
        if (!outline_guide_hit(next))
            break;
        cont_depth = max(cont_depth, relative_depth_diff(prev.w, next.w));
        cont_normal = max(cont_normal, 1.0 - dot(prev.xyz, next.xyz));
        prev = next;
    }
    return (depth_change > depth_thresh && depth_change > cont_depth * OUTLINE_EDGE_PEAK_RATIO)
        || (normal_change > normal_thresh && normal_change > cont_normal * OUTLINE_EDGE_PEAK_RATIO);
}

bool outline_crease_seed<T : IRegionOutlineStorage>(float2 pos, uint2 dims, ToonSettings s, T storage) {
    float depth_thresh = s.outline_depth_threshold / s.outline_aggressiveness;
    float normal_thresh = (1.0 - s.outline_normal_cosine) / s.outline_aggressiveness;
    for (int axis = 0; axis < 2; ++axis) {
        for (int dir = -1; dir <= 1; dir += 2) {
            float2 offset = axis == 0 ? float2(dir, 0.0) : float2(0.0, dir);
            if (directional_outline_crease(pos, offset, dims, depth_thresh, normal_thresh, storage))
                return true;
        }
    }
    return false;
}

public float2 region_horizontal_outline_distances<T : IRegionOutlineStorage>(
    float2 pos, uint2 dims, OutlineMode mode, ToonSettings s, T storage) {
    float region_dist = RAY_MAXIMUM, crease_dist = RAY_MAXIMUM;
    int max_w = min(OUTLINE_MAXIMUM_WIDTH, int(ceil(s.outline_width + s.outline_width_variation)));
    for (int x = -max_w; x <= max_w; ++x) {
        float2 cand = pos + float2(x, 0.0);
        if (!outline_guide_hit(storage.guide(cand, dims)))
            continue;
        float d = abs(float(x));
        region_dist = min(region_dist, d);
        if (mode == OutlineMode::SilhouetteAndCreases && outline_crease_seed(cand, dims, s, storage))
            crease_dist = min(crease_dist, d);
    }
    return float2(region_dist, crease_dist);
}

public float region_boundary_outline<T : IRegionOutlineStorage>(
    float2 center_pos, uint2 dims, OutlineMode mode, float width, T storage) {
    bool center_hit = outline_guide_hit(storage.guide(center_pos, dims));
    float region_dist = RAY_MAXIMUM, crease_dist = RAY_MAXIMUM;
    float crease_radius = width * 0.5;
    int extent = min(OUTLINE_MAXIMUM_WIDTH, int(ceil(width)));
    for (int y = -extent; y <= extent; ++y) {
        float vy = abs(float(y));
        float2 horiz = storage.distance(center_pos + float2(0.0, y), dims);
        if (!center_hit && vy <= width)
            region_dist = min(region_dist, length(float2(horiz.x, vy)));
        if (center_hit && mode == OutlineMode::SilhouetteAndCreases && vy <= crease_radius)
            crease_dist = min(crease_dist, length(float2(horiz.y, vy)));
    }
    bool silhouette = !center_hit && region_dist <= width + 0.5;
    bool crease = center_hit && mode == OutlineMode::SilhouetteAndCreases && crease_dist <= crease_radius;
    return silhouette || crease ? 1.0 : 0.0;
}

public float sample_region_outline<T : IRegionOutlineStorage>(float2 center_pos, uint2 dims, ToonSettings s, T storage) {
    float2 offset;
    float width_var;
    outline_variation(center_pos, s, offset, width_var);
    return region_boundary_outline(center_pos + offset, dims, s.outline_mode, varied_outline_width(width_var, s), storage);
}

float outline_crease_response(OutlineContext ctx, float base_response, float depth_metric, float normal_metric) {
    if (ctx.center.hit == 0 || ctx.settings.outline_mode != OutlineMode::SilhouetteAndCreases)
        return base_response;
    float depth_r = outline_threshold_response(depth_metric, ctx.settings.outline_depth_threshold);
    float normal_t = sqrt(max(2.0 - 2.0 * ctx.settings.outline_normal_cosine, RAY_MINIMUM));
    float normal_r = outline_threshold_response(normal_metric, normal_t);
    return max(base_response, max(depth_r, normal_r));
}

float radial_outline<T : IOutlineTracer>(OutlineContext ctx, float radius, uint probe_count, T tracer) {
    float edges = 0.0;
    for (uint i = 0; i < probe_count; ++i) {
        float angle = 2.0 * PI * float(i) / float(probe_count);
        OutlineSurface n = tracer.trace(ctx.position + float2(cos(angle), sin(angle)) * radius, ctx.dimensions, i);
        if (ctx.center.hit != n.hit)
            edges += 1.0;
        else if (ctx.center.hit != 0 && ctx.settings.outline_mode == OutlineMode::SilhouetteAndCreases
            && (relative_depth_diff(ctx.center.depth, n.depth) > ctx.settings.outline_depth_threshold
                || dot(ctx.center.normal, n.normal) < ctx.settings.outline_normal_cosine))
            edges += 1.0;
    }
    return saturate(edges * 2.0 / float(probe_count));
}

float sobel_outline<T : IOutlineTracer>(OutlineContext ctx, float radius, T tracer) {
    static const float2 offsets[8] = {
        float2(-1.0, -1.0), float2(0.0, -1.0), float2(1.0, -1.0),
        float2(-1.0, 0.0), float2(1.0, 0.0),
        float2(-1.0, 1.0), float2(0.0, 1.0), float2(1.0, 1.0)
    };
    static const float2 weights[8] = {
        float2(-1.0, -1.0), float2(0.0, -2.0), float2(1.0, -1.0),
        float2(-2.0, 0.0), float2(2.0, 0.0),
        float2(-1.0, 1.0), float2(0.0, 2.0), float2(1.0, 1.0)
    };
    float2 hit_g = float2(0.0), depth_g = float2(0.0);
    float3 nx = float3(0.0), ny = float3(0.0);
    for (uint i = 0; i < 8; ++i) {
        OutlineSurface n = tracer.trace(ctx.position + offsets[i] * radius, ctx.dimensions, i);
        float3 norm = outline_sampled_normal(ctx.center, n);
        hit_g += weights[i] * (n.hit != 0 ? 1.0 : 0.0);
        depth_g += weights[i] * outline_relative_depth(ctx.center, n);
        nx += norm * weights[i].x;
        ny += norm * weights[i].y;
    }
    return outline_crease_response(ctx, saturate(length(hit_g) / 4.0), length(depth_g) / 4.0,
        sqrt(dot(nx, nx) + dot(ny, ny)) / 4.0);
}

float roberts_cross_outline<T : IOutlineTracer>(OutlineContext ctx, float radius, T tracer) {
    OutlineSurface r = tracer.trace(ctx.position + float2(radius, 0.0), ctx.dimensions, 0u);
    OutlineSurface d = tracer.trace(ctx.position + float2(0.0, radius), ctx.dimensions, 1u);
    OutlineSurface diag = tracer.trace(ctx.position + float2(radius, radius), ctx.dimensions, 2u);
    float2 hit_diff = float2((ctx.center.hit != 0 ? 1.0 : 0.0) - (diag.hit != 0 ? 1.0 : 0.0),
        (r.hit != 0 ? 1.0 : 0.0) - (d.hit != 0 ? 1.0 : 0.0));
    float2 depth_diff = float2(-outline_relative_depth(ctx.center, diag),
        outline_relative_depth(ctx.center, r) - outline_relative_depth(ctx.center, d));
    float3 nx = ctx.center.normal - outline_sampled_normal(ctx.center, diag);
    float3 ny = outline_sampled_normal(ctx.center, r) - outline_sampled_normal(ctx.center, d);
    return outline_crease_response(ctx, saturate(length(hit_diff)), length(depth_diff), sqrt(dot(nx, nx) + dot(ny, ny)));
}

float dog_outline<T : IOutlineTracer>(OutlineContext ctx, float inner_sigma, uint probe_count, T tracer) {
    float i_hit = 0.0, o_hit = 0.0, i_depth = 0.0, o_depth = 0.0, i_wsum = 0.0, o_wsum = 0.0;
    float3 i_norm = float3(0.0), o_norm = float3(0.0);
    float outer_sigma = inner_sigma * ctx.settings.dog_radius_ratio;
    for (uint ring = 0; ring < OUTLINE_DOG_RING_COUNT; ++ring) {
        float radius = 3.0 * outer_sigma * (float(ring) + 0.5) / float(OUTLINE_DOG_RING_COUNT);
        float iw = radius * exp(-0.5 * radius * radius / (inner_sigma * inner_sigma));
        float ow = radius * exp(-0.5 * radius * radius / (outer_sigma * outer_sigma));
        for (uint p = 0; p < probe_count; ++p) {
            float angle = 2.0 * PI * (float(p) / float(probe_count) + float(ring) / float(OUTLINE_DOG_RING_COUNT * probe_count));
            OutlineSurface n = tracer.trace(ctx.position + float2(cos(angle), sin(angle)) * radius, ctx.dimensions, ring * probe_count + p);
            float h = n.hit != 0 ? 1.0 : 0.0;
            float d = outline_relative_depth(ctx.center, n);
            float3 norm = outline_sampled_normal(ctx.center, n);
            i_hit += h * iw; o_hit += h * ow;
            i_depth += d * iw; o_depth += d * ow;
            i_norm += norm * iw; o_norm += norm * ow;
            i_wsum += iw; o_wsum += ow;
        }
    }
    float base = ctx.center.hit != 0 ? i_hit / i_wsum - o_hit / o_wsum : 0.0;
    float response = outline_crease_response(ctx, base,
        abs(i_depth / i_wsum - o_depth / o_wsum), length(i_norm / i_wsum - o_norm / o_wsum));
    return 1.0 - exp(-ctx.settings.dog_sharpness * max(response - ctx.settings.dog_threshold, 0.0));
}

public float4 apply_traced_outline<T : IOutlineTracer>(
    float4 color, float2 center_position, uint2 dimensions, ToonSettings settings, T tracer) {
    float2 offset;
    float width_var;
    outline_variation(center_position, settings, offset, width_var);
    float2 pos = center_position + offset;
    OutlineContext ctx = { pos, dimensions, tracer.trace(pos, dimensions, 0u), settings };
    float width = varied_outline_width(width_var, settings);
    uint probes = uint(settings.outline_quality);
    float coverage = 0.0;
    switch (settings.outline_method) {
    case OutlineMethod::RayTraced:
    case OutlineMethod::Hybrid:
        coverage = radial_outline(ctx, width, probes, tracer);
        break;
    case OutlineMethod::Sobel:
        coverage = sobel_outline(ctx, width, tracer);
        break;
    case OutlineMethod::RobertsCross:
        coverage = roberts_cross_outline(ctx, width, tracer);
        break;
    case OutlineMethod::DifferenceOfGaussians:
        coverage = dog_outline(ctx, outline_clamp_width(settings.dog_inner_radius + width_var), probes, tracer);
        break;
    default:
        break;
    }
    if ((settings.outline_method == OutlineMethod::Fresnel || settings.outline_method == OutlineMethod::Hybrid)
        && ctx.center.hit != 0)
        coverage = max(coverage, toon_outline_fresnel(ctx.center.facing, width));
    return composite_outline(color, outline_binary_coverage(coverage, settings), settings);
}
