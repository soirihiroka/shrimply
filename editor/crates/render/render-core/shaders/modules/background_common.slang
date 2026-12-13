static const float PI = 3.14159265358979323846;
static const float TAU = 6.28318530717958647692;
static const uint MAX_CENTERED_LINE_COUNT = 4096;

enum class BackgroundKind : uint32_t {
    ColorGradient,
    Grid,
    WhiteNoise,
    PerlinNoise,
    CenteredLines,
    Rainbow,
    Checkerboard,
    Voronoi,
    TestPattern,
};

struct CommonSettings { uint width; uint height; BackgroundKind kind; float time; };
struct GradientSettings { uint mode; uint curve; float angle; float scale; float4 color_a; float4 color_b; float2 center; float2 position; float cycle_position; float2 padding; };
struct GridSettings { float4 background; float4 horizontal; float4 vertical; float2 spacing; float2 line_width; float2 position; float rotation; uint line_style; float dash_length; float dash_gap; float dash_position; float wobble_amount; float wobble_scale; float wobble_position; float2 middle_padding; float2 padding_randomness; uint seed; };
struct NoiseSettings { uint distribution; uint color_mode; uint pixel_size; uint epoch; float4 color_a; float4 color_b; float brightness; float contrast; uint seed; float padding; };
struct PerlinSettings { uint mode; uint octaves; uint seed; float scale; float4 color_a; float4 color_b; float lacunarity; float persistence; float contrast; float evolution; float2 position; float warp_amount; float warp_scale; };
struct CenteredLinesSettings { float4 background; float4 line; float2 center; float rotation_degrees; uint line_count; float line_width; float line_width_randomness; float line_length; float line_length_randomness; float line_offset; float line_offset_randomness; float angular_randomness; float fade_length; uint seed; };
struct RainbowSettings { uint fill; uint bands; uint band_count; float angle; float2 center; float scale; float saturation; float brightness; float alpha; float2 position; float hue_position; };
struct CheckerSettings { float4 color_a; float4 color_b; float2 cell_size; float edge_softness; float2 position; float rotation; };
struct VoronoiSettings { uint fill; uint metric; uint seed; float cell_size; float4 color_a; float4 color_b; float4 edge_color; float jitter; float edge_width; float2 position; float motion_amount; float motion_position; };
struct BackgroundUniforms { CommonSettings common; GradientSettings gradient; GridSettings grid; NoiseSettings noise; PerlinSettings perlin; CenteredLinesSettings centered_lines; RainbowSettings rainbow; CheckerSettings checker; VoronoiSettings voronoi; };

uint hashUint(uint value) {
    value ^= value >> 16; value *= 0x7feb352d;
    value ^= value >> 15; value *= 0x846ca68b;
    return value ^ (value >> 16);
}

uint seededHash(uint2 p, uint seed) {
    uint s = hashUint(seed ^ 0x9e3779b9u);
    s = hashUint(s ^ hashUint(p.x ^ 0x85ebca6bu));
    return hashUint(s ^ hashUint(p.y ^ 0xc2b2ae35u));
}

float random01(uint2 p, uint seed) { return float(seededHash(p, seed)) / 4294967295.0; }
float2 random2(int2 p, uint seed) {
    uint2 q = uint2(p);
    return float2(random01(q, seed), random01(q, hashUint(seed ^ 0x68bc21ebu)));
}
float4 mixColor(float4 a, float4 b, float t) { return lerp(a, b, saturate(t)); }

uint packRgba(float4 color) {
    uint4 b = uint4(round(saturate(color) * 255.0));
    return b.x | (b.y << 8) | (b.z << 16) | (b.w << 24);
}

float2 rotatePoint(float2 p, float degrees) {
    if (degrees == 0.0) return p;
    float a = degrees * PI / 180.0, c = cos(a), s = sin(a);
    return float2(c * p.x - s * p.y, s * p.x + c * p.y);
}

float curveValue(float v, uint curve) {
    if (curve == 0) return 0.0;
    if (curve == 1) return v;
    if (curve == 2) return v * v * (3.0 - 2.0 * v);
    return v * v * v * (v * (v * 6.0 - 15.0) + 10.0);
}

float valueNoise(float2 p, uint seed) {
    int2 c = int2(floor(p));
    float2 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    return lerp(lerp(random01(uint2(c), seed), random01(uint2(c + int2(1, 0)), seed), f.x),
                lerp(random01(uint2(c + int2(0, 1)), seed), random01(uint2(c + 1), seed), f.x), f.y);
}

float4 gradientColor(BackgroundUniforms uniforms, float2 pixel) {
    GradientSettings g = uniforms.gradient;
    if (g.mode == 0) return g.color_a;
    float2 extent = float2(uniforms.common.width, uniforms.common.height);
    float2 p = rotatePoint(pixel - g.center * extent - g.position, g.angle);
    float s = max(g.scale, 0.001);
    float v = g.mode == 1 ? p.x / (extent.x * s) + 0.5
            : g.mode == 2 ? length(p) / (min(extent.x, extent.y) * 0.5 * s)
            : atan2(p.y, p.x) / TAU + 0.5;
    return mixColor(g.color_a, g.color_b, curveValue(frac(v + g.cycle_position), g.curve));
}

float lineDash(float along, GridSettings g) {
    if (g.line_style == 0) return 1.0;
    float len = g.line_style == 2 ? max(g.line_width.x, g.line_width.y) : max(g.dash_length, 0.1);
    float period = len + max(g.dash_gap, 0.1);
    return frac((along + g.dash_position) / period) * period < len ? 1.0 : 0.0;
}

float4 gridColor(BackgroundUniforms uniforms, float2 pixel) {
    GridSettings g = uniforms.grid;
    float2 extent = float2(uniforms.common.width, uniforms.common.height);
    float2 p = rotatePoint(pixel - extent * 0.5, g.rotation) - g.position;
    if (g.wobble_amount != 0.0) {
        float ws = max(g.wobble_scale, 0.1);
        p += float2(sin(p.y / ws * TAU + g.wobble_position), sin(p.x / ws * TAU + g.wobble_position)) * g.wobble_amount;
    }
    float2 padScale = float2(1.0);
    if ((g.middle_padding.x != 0.0 || g.middle_padding.y != 0.0) &&
        (g.padding_randomness.x != 0.0 || g.padding_randomness.y != 0.0)) {
        float2 rnd = float2(random01(uint2(0, 1), g.seed), random01(uint2(0, 2), g.seed));
        padScale = max(float2(1.0) + (rnd * 2.0 - 1.0) * g.padding_randomness, float2(0.0));
    }
    float2 padding = g.middle_padding * padScale * extent;
    float2 outside = float2(1.0);
    if (padding.x != 0.0 || padding.y != 0.0) {
        float2 halfPad = padding * 0.5;
        outside = step(halfPad, abs(p));
        p -= sign(p) * halfPad;
    }
    float2 spacing = max(g.spacing, float2(0.1));
    float2 d = min(frac(p / spacing), 1.0 - frac(p / spacing)) * spacing;
    float vert = d.x <= g.line_width.x * 0.5 ? lineDash(p.y, g) * outside.x : 0.0;
    float horiz = d.y <= g.line_width.y * 0.5 ? lineDash(p.x, g) * outside.y : 0.0;
    return mixColor(mixColor(g.background, g.vertical, vert * g.vertical.a), g.horizontal, horiz * g.horizontal.a);
}

float jitterScale(uint line, uint axis, uint seed, float randomness) {
    return max(1.0 + (random01(uint2(line, axis), seed) * 2.0 - 1.0) * saturate(randomness), 0.0);
}

float4 centeredLinesColor(BackgroundUniforms uniforms, float2 pixel) {
    CenteredLinesSettings c = uniforms.centered_lines;
    float2 extent = float2(uniforms.common.width, uniforms.common.height);
    float2 p = pixel - c.center * extent;
    float radius = length(p), radial_scale = min(extent.x, extent.y) * 0.5;
    uint line_count = clamp(c.line_count, 1u, MAX_CENTERED_LINE_COUNT);
    float sector_angle = TAU / float(line_count), pixel_angle = atan2(p.y, p.x);
    float rotation = radians(c.rotation_degrees);
    float angle = pixel_angle - rotation + PI;
    angle -= floor(angle / TAU) * TAU;
    int sector = int(floor(angle / sector_angle));
    float coverage = 0.0;
    for (int neighbor = -1; neighbor <= 1; ++neighbor) {
        int cand = (sector + neighbor) % int(line_count);
        uint line = uint(cand < 0 ? cand + int(line_count) : cand);
        float angle_jitter = (random01(uint2(line, 0u), c.seed) - 0.5) * saturate(c.angular_randomness);
        float line_angle = (float(line) + 0.5 + angle_jitter) * sector_angle - PI + rotation;
        float dist = abs(sin(atan2(sin(pixel_angle - line_angle), cos(pixel_angle - line_angle)))) * radius;
        float lw = max(c.line_width, 0.0) * jitterScale(line, 3u, c.seed, c.line_width_randomness);
        float ll = max(c.line_length, 0.0) * jitterScale(line, 1u, c.seed, c.line_length_randomness);
        float lo = max(c.line_offset + (random01(uint2(line, 2u), c.seed) * 2.0 - 1.0) * max(c.line_offset_randomness, 0.0), 0.0);
        if (lw <= 0.0 || ll <= 0.0 || radius < lo || radius > lo + ll) continue;
        float edge_cov = saturate((lw * radius / radial_scale) * 0.5 + 0.5 - dist);
        float fade_dist = max(c.fade_length, 0.0);
        float fade = fade_dist > 0.0 ? saturate((radius - lo) / fade_dist) : 1.0;
        coverage = max(coverage, edge_cov * fade);
    }
    return mixColor(c.background, c.line, coverage * c.line.a);
}

float4 noiseColor(BackgroundUniforms uniforms, uint2 pixel) {
    NoiseSettings n = uniforms.noise;
    uint2 cell = pixel / max(n.pixel_size, 1);
    uint seed = n.seed ^ hashUint(n.epoch);
    float v = random01(cell, seed);
    if (n.distribution == 1) v = (v + random01(cell.yx, seed + 1) + random01(cell + 17, seed + 2)) / 3.0;
    if (n.distribution == 2) v = v >= 0.5 ? 1.0 : 0.0;
    v = saturate((v - 0.5) * n.contrast + 0.5 + n.brightness);
    if (n.color_mode == 1) return float4(v, random01(cell, seed + 3), random01(cell, seed + 7), 1.0);
    if (n.color_mode == 2) return mixColor(n.color_a, n.color_b, v);
    return float4(v, v, v, lerp(n.color_a.a, n.color_b.a, v));
}

float4 perlinColor(BackgroundUniforms uniforms, float2 pixel) {
    PerlinSettings n = uniforms.perlin;
    float2 p = (pixel - n.position) / max(n.scale, 0.1);
    if (n.warp_amount != 0.0) {
        float ws = n.scale / max(n.warp_scale, 0.1);
        p += (float2(valueNoise(p * ws, n.seed + 31), valueNoise(p * ws, n.seed + 67)) - 0.5) * n.warp_amount;
    }
    float value = 0.0, amp = 1.0, total = 0.0, freq = 1.0;
    for (uint o = 0; o < min(n.octaves, 8); ++o) {
        float s = valueNoise(p * freq + n.evolution, n.seed + o * 101);
        if (n.mode == 1) s = abs(s * 2.0 - 1.0);
        else if (n.mode == 2) s = 1.0 - abs(s * 2.0 - 1.0);
        value += s * amp; total += amp;
        freq *= max(n.lacunarity, 1.0); amp *= saturate(n.persistence);
    }
    return mixColor(n.color_a, n.color_b, saturate(((value / max(total, 0.001)) - 0.5) * n.contrast + 0.5));
}

float3 hsv(float h, float s, float v) {
    float3 p = abs(frac(h + float3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0);
    return v * lerp(float3(1.0), saturate(p - 1.0), s);
}

float4 rainbowColor(BackgroundUniforms uniforms, float2 pixel) {
    RainbowSettings r = uniforms.rainbow;
    float2 extent = float2(uniforms.common.width, uniforms.common.height);
    float2 p = rotatePoint(pixel - r.center * extent - r.position, r.angle);
    float s = max(r.scale, 0.001);
    float v = r.fill == 0 ? p.x / (extent.x * s)
            : r.fill == 1 ? length(p) / (min(extent.x, extent.y) * s)
            : atan2(p.y, p.x) / TAU;
    v = frac(v + r.hue_position);
    if (r.bands != 0) { float bc = float(max(r.band_count, 2)); v = floor(v * bc) / bc; }
    return float4(hsv(v, saturate(r.saturation), max(r.brightness, 0.0)), saturate(r.alpha));
}

float4 checkerColor(BackgroundUniforms uniforms, float2 pixel) {
    CheckerSettings c = uniforms.checker;
    float2 extent = float2(uniforms.common.width, uniforms.common.height);
    float2 p = rotatePoint(pixel - extent * 0.5 - c.position, c.rotation);
    float2 cell = max(c.cell_size, float2(0.1)), pos = p / cell;
    float parity = float((int(floor(pos.x)) + int(floor(pos.y))) & 1);
    float2 edge = min(frac(pos), 1.0 - frac(pos)) * cell;
    float blend = c.edge_softness <= 0.0 ? parity : lerp(0.5, parity, smoothstep(0.0, c.edge_softness, min(edge.x, edge.y)));
    return mixColor(c.color_a, c.color_b, blend);
}

float metricDistance(float2 v, uint metric) {
    v = abs(v);
    return metric == 1 ? v.x + v.y : metric == 2 ? max(v.x, v.y) : dot(v, v);
}

float4 voronoiColor(BackgroundUniforms uniforms, float2 pixel) {
    VoronoiSettings v = uniforms.voronoi;
    float cell_size = max(v.cell_size, 0.1);
    float2 p = (pixel - v.position) / cell_size;
    int2 base = int2(floor(p));
    float nearest = 1000.0, second = 1000.0, identity = 0.0;
    for (int y = -1; y <= 1; ++y)
        for (int x = -1; x <= 1; ++x) {
            int2 cell = base + int2(x, y);
            float2 rnd = random2(cell, v.seed);
            float2 site = float2(cell) + 0.5 + (rnd - 0.5) * v.jitter;
            if (v.motion_amount != 0.0) site += sin(rnd.yx * TAU + v.motion_position) * v.motion_amount;
            float d = metricDistance(site - p, v.metric);
            if (d < nearest) { second = nearest; nearest = d; identity = rnd.x; }
            else if (d < second) { second = d; }
        }
    if (v.metric == 0) { nearest = sqrt(nearest); second = sqrt(second); }
    float edge = second - nearest, ew = v.edge_width / cell_size;
    if (v.fill == 0) return mixColor(v.color_a, v.color_b, nearest);
    if (v.fill == 2) return mixColor(v.edge_color, v.color_b, smoothstep(ew, ew * 2.0, edge));
    return mixColor(v.edge_color, mixColor(v.color_a, v.color_b, identity), smoothstep(0.0, ew, edge));
}

float4 testPatternColor(BackgroundUniforms uniforms, float2 pixel) {
    float2 uv = (pixel + 0.5) / float2(uniforms.common.width, uniforms.common.height);
    const float margin = 1.0 / 8.0, barW = 3.0 / 28.0, plugeStart = 5.0 / 8.0, plugeW = 1.0 / 28.0;
    const float s = 0.83;
    const float4 black = float4(0.0, 0.0, 0.0, 1.0), white = float4(1.0, 1.0, 1.0, 1.0);
    if (uv.y < 7.0 / 12.0) {
        if (uv.x < margin || uv.x >= 1.0 - margin) return float4(0.48, 0.48, 0.48, 1.0);
        static const float3 bars[7] = {
            float3(s, s, s), float3(s, s, 0.0), float3(0.0, s, s), float3(0.0, s, 0.0),
            float3(s, 0.0, s), float3(s, 0.0, 0.0), float3(0.0, 0.0, s),
        };
        return float4(bars[min(uint((uv.x - margin) / barW), 6u)], 1.0);
    }
    if (uv.y < 3.0 / 4.0) {
        bool upper = uv.y < 2.0 / 3.0;
        if (uv.x < margin) return upper ? float4(0.0, s, s, 1.0) : float4(s, s, 0.0, 1.0);
        if (uv.x >= 1.0 - margin) return upper ? float4(0.0, 0.0, s, 1.0) : float4(s, 0.0, 0.0, 1.0);
        if (uv.x < margin + barW) return upper ? white : black;
        if (upper) return float4(s, s, s, 1.0);
        float ramp = saturate((uv.x - margin - barW) / (plugeStart - margin - barW));
        return float4(ramp, ramp, ramp, 1.0);
    }
    if (uv.x < margin || uv.x >= 1.0 - margin) return float4(0.18, 0.18, 0.18, 1.0);
    if (uv.x < 2.0 / 7.0) return black;
    if (uv.x < 1.0 / 2.0) return white;
    if (uv.x < plugeStart) return black;
    if (uv.x < plugeStart + plugeW) return float4(0.015, 0.015, 0.015, 1.0);
    if (uv.x < plugeStart + plugeW * 2.0) return black;
    if (uv.x < plugeStart + plugeW * 3.0) return float4(0.04, 0.04, 0.04, 1.0);
    if (uv.x < 43.0 / 56.0) return float4(0.01, 0.01, 0.01, 1.0);
    return float4(0.1, 0.1, 0.1, 1.0);
}

float4 backgroundColor(BackgroundUniforms uniforms, uint2 pixel) {
    float2 p = float2(pixel);
    switch (uniforms.common.kind) {
        case BackgroundKind::ColorGradient: return gradientColor(uniforms, p);
        case BackgroundKind::Grid: return gridColor(uniforms, p);
        case BackgroundKind::WhiteNoise: return noiseColor(uniforms, pixel);
        case BackgroundKind::PerlinNoise: return perlinColor(uniforms, p);
        case BackgroundKind::CenteredLines: return centeredLinesColor(uniforms, p + 0.5);
        case BackgroundKind::Rainbow: return rainbowColor(uniforms, p);
        case BackgroundKind::Checkerboard: return checkerColor(uniforms, p);
        case BackgroundKind::Voronoi: return voronoiColor(uniforms, p);
        case BackgroundKind::TestPattern: return testPatternColor(uniforms, p);
        default: return float4(1.0, 0.0, 1.0, 1.0);
    }
}
