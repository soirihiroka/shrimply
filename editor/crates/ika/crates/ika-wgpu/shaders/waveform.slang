import adw;

[[vk::binding(0, 0)]] Texture2D<float4> image;
[[vk::binding(1, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> plot;

struct WaveformParameters {
    uint flags;
};
[[vk::binding(2, 0)]] ConstantBuffer<WaveformParameters> parameters;
[[vk::binding(3, 0)]] RWStructuredBuffer<Atomic<uint>> bins;

static const uint LEVELS = 256;
static const uint CHANNELS = 3;
static const uint LANES = 64;
static const uint ACCUM_GROUP = 16;
static const uint SAMPLE_GRID = 512;
static const uint VECTOR_STRIDE = 256;
static const uint VECTOR_MAX = 254;
static const uint VECTOR_TOTAL_SLOT = VECTOR_STRIDE * VECTOR_STRIDE;

// 100% Rec.709 Green/Magenta reach radius 0.5957 in (Cb, Cr); 0.62 leaves margin inside the rim.
static const float VECTOR_RADIUS = 0.62;
static const float CIRCLE_EXTENT = 0.90;
static const float CIE_MIN = -0.04;
static const float CIE_SPAN = 0.92;
static const float PI = 3.14159265359;

static const float3 PRIMARY_RGB[CHANNELS] = {
    float3(1.0, 0.0, 0.0),
    float3(0.0, 1.0, 0.0),
    float3(0.0, 0.0, 1.0),
};

static const float3 TARGET_COLORS[6] = {
    float3(1.0, 0.0, 0.0),
    float3(1.0, 0.0, 1.0),
    float3(0.0, 0.0, 1.0),
    float3(0.0, 1.0, 1.0),
    float3(0.0, 1.0, 0.0),
    float3(1.0, 1.0, 0.0),
};

// CIE 1931 2-degree spectral locus (380nm to 700nm).
static const uint CIE_LOCUS_COUNT = 26;
static const float2 CIE_LOCUS[CIE_LOCUS_COUNT] = {
    float2(0.1741, 0.0050),
    float2(0.1714, 0.0051),
    float2(0.1689, 0.0069),
    float2(0.1644, 0.0109),
    float2(0.1566, 0.0177),
    float2(0.1440, 0.0297),
    float2(0.1241, 0.0578),
    float2(0.0913, 0.1327),
    float2(0.0454, 0.2950),
    float2(0.0082, 0.5384),
    float2(0.0139, 0.7502),
    float2(0.0743, 0.8338),
    float2(0.1547, 0.8059),
    float2(0.2296, 0.7543),
    float2(0.3016, 0.6923),
    float2(0.3731, 0.6245),
    float2(0.4441, 0.5547),
    float2(0.5125, 0.4866),
    float2(0.5752, 0.4242),
    float2(0.6270, 0.3725),
    float2(0.6658, 0.3340),
    float2(0.6915, 0.3083),
    float2(0.7079, 0.2920),
    float2(0.7190, 0.2809),
    float2(0.7260, 0.2740),
    float2(0.7347, 0.2653),
};

// Each workgroup accumulates one plot column (waveform) or local histogram bins.
groupshared Atomic<uint> counts[LEVELS * CHANNELS];

float4 over(float4 src, float4 dst) {
    return src + dst * (1.0 - src.a);
}

float4 premul(float3 rgb, float alpha) {
    return float4(rgb * alpha, alpha);
}

float3 linear_to_srgb(float3 linear) {
    return select(linear > 0.0031308, 1.055 * pow(linear, 1.0 / 2.4) - 0.055, 12.92 * linear);
}

float3 srgb_to_linear(float3 c) {
    return select(c <= 0.04045, c / 12.92, pow((c + 0.055) / 1.055, 2.4));
}

bool sample_rgb(int2 coord, out float3 rgb) {
    let pixel = image.Load(int3(coord, 0));
    if (pixel.a <= 0.0) {
        rgb = float3(0.0);
        return false;
    }
    rgb = pixel.rgb;
    if ((parameters.flags & 4) != 0) {
        rgb /= pixel.a;
    }
    rgb = saturate(rgb);
    return true;
}

bool sample_grid(uint2 id, out float3 rgb) {
    uint width, height;
    image.GetDimensions(width, height);
    let samples_x = min(SAMPLE_GRID, width);
    let samples_y = min(SAMPLE_GRID, height);
    if (id.x >= samples_x || id.y >= samples_y) {
        rgb = float3(0.0);
        return false;
    }
    let x = (id.x * 2 + 1) * width / (2 * samples_x);
    let y = (id.y * 2 + 1) * height / (2 * samples_y);
    return sample_rgb(int2(x, y), rgb);
}

float2 rgb_to_cbcr(float3 rgb) {
    let y = dot(rgb, float3(0.2126, 0.7152, 0.0722));
    return float2((rgb.b - y) / 1.8556, (rgb.r - y) / 1.5748);
}

// Reconstruct exact Rec.709 RGB at maximum unclipped luma so pure primaries/secondaries
// map identically to (1,0,0), (0,1,0), (0,0,1), (0,1,1), (1,0,1), (1,1,0) and neutral to (1,1,1).
float3 cbcr_to_pure_rgb(float2 cbcr) {
    let dr = 1.5748 * cbcr.y;
    let db = 1.8556 * cbcr.x;
    let dg = -(0.2126 * dr + 0.0722 * db) / 0.7152;
    let delta = float3(dr, dg, db);
    let lo = min(delta.r, min(delta.g, delta.b));
    let hi = max(delta.r, max(delta.g, delta.b));
    let y = max(-lo, 1.0 - hi);
    return saturate(delta + float3(y));
}

bool srgb_to_cie_xy(float3 rgb, out float2 xy) {
    let lin = srgb_to_linear(rgb);
    let xyz = float3(
        0.4124564 * lin.r + 0.3575761 * lin.g + 0.1804375 * lin.b,
        0.2126729 * lin.r + 0.7151522 * lin.g + 0.0721750 * lin.b,
        0.0193339 * lin.r + 0.1191920 * lin.g + 0.9503041 * lin.b
    );
    let sum = xyz.x + xyz.y + xyz.z;
    if (sum <= 1e-5) {
        xy = float2(0.0);
        return false;
    }
    xy = xyz.xy / sum;
    return true;
}

float3 cie_xy_to_srgb(float2 xy) {
    let safe_y = max(xy.y, 0.005);
    let X = xy.x / safe_y;
    let Y = 1.0;
    let Z = max(0.0, 1.0 - xy.x - xy.y) / safe_y;
    var lin = float3(
        3.2404542 * X - 1.5371385 * Y - 0.4985314 * Z,
        -0.9692660 * X + 1.8760108 * Y + 0.0415560 * Z,
        0.0556434 * X - 0.2040259 * Y + 1.0572252 * Z
    );
    lin = max(lin, float3(0.0));
    let peak = max(lin.r, max(lin.g, lin.b));
    if (peak > 1e-5) {
        lin /= peak;
    }
    return linear_to_srgb(saturate(lin));
}

float histogram_curve(uint channel, float pos, uint peak) {
    if (peak == 0u) {
        return 0.0;
    }
    let clamped = clamp(pos, 0.0, float(LEVELS - 1));
    let b0 = uint(floor(clamped));
    let b1 = min(b0 + 1u, LEVELS - 1u);
    let f = clamped - float(b0);
    let raw = lerp(
        float(bins[channel * LEVELS + b0].load()),
        float(bins[channel * LEVELS + b1].load()),
        f
    );
    let norm = min(1.0, raw / float(peak));
    return log2(1.0 + 7.0 * norm) / 3.0;
}

float sample_chroma_density(float2 uv, uint total) {
    if (total == 0u || !all(uv >= 0.0) || !all(uv <= 1.0)) {
        return 0.0;
    }
    let exposure = 1.0 / log2(1.0 + max(16.0, float(total) * 0.02));
    let f = uv * float(VECTOR_MAX);
    let x0 = min(VECTOR_MAX, uint(floor(f.x)));
    let y0 = min(VECTOR_MAX, uint(floor(f.y)));
    let x1 = min(x0 + 1u, VECTOR_MAX);
    let y1 = min(y0 + 1u, VECTOR_MAX);
    let t = frac(f);
    let d00 = min(1.0, log2(1.0 + float(bins[y0 * VECTOR_STRIDE + x0].load())) * exposure);
    let d10 = min(1.0, log2(1.0 + float(bins[y0 * VECTOR_STRIDE + x1].load())) * exposure);
    let d01 = min(1.0, log2(1.0 + float(bins[y1 * VECTOR_STRIDE + x0].load())) * exposure);
    let d11 = min(1.0, log2(1.0 + float(bins[y1 * VECTOR_STRIDE + x1].load())) * exposure);
    let density = lerp(lerp(d00, d10, t.x), lerp(d01, d11, t.x), t.y);
    return lerp(density * density, density, 0.78);
}

float aa_line(float dist, float half_width) {
    return 1.0 - smoothstep(half_width * 0.5, half_width * 1.5, dist);
}

float segment_distance(float2 p, float2 a, float2 b) {
    let ab = b - a;
    let denom = dot(ab, ab);
    let t = denom > 0.0 ? saturate(dot(p - a, ab) / denom) : 0.0;
    return length(p - (a + ab * t));
}

float bracket_box(float2 delta, float half_size, float corner_len, float px) {
    let a = abs(delta);
    let on_x = abs(a.x - half_size);
    let on_y = abs(a.y - half_size);
    let near_corner_y = a.y <= half_size + px && a.y >= half_size - corner_len;
    let near_corner_x = a.x <= half_size + px && a.x >= half_size - corner_len;
    var cov = 0.0;
    if (near_corner_y) {
        cov = max(cov, aa_line(on_x, px * 0.65));
    }
    if (near_corner_x) {
        cov = max(cov, aa_line(on_y, px * 0.65));
    }
    let inner = 0.012;
    if (a.y <= inner) {
        cov = max(cov, aa_line(a.x, px * 0.5) * 0.7);
    }
    if (a.x <= inner) {
        cov = max(cov, aa_line(a.y, px * 0.5) * 0.7);
    }
    return cov;
}

[shader("compute")]
[numthreads(LANES, 1, 1)]
void waveform(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    let parade = (parameters.flags & 1) != 0;
    uint width, height, plot_width, plot_height;
    image.GetDimensions(width, height);
    plot.GetDimensions(plot_width, plot_height);
    let columns = parade ? plot_width / CHANNELS : plot_width;
    let column = group.x % columns;
    let channel = group.x / columns;
    let first = column * width / columns;
    let end = min(width, max(first + 1, (column + 1) * width / columns));
    let samples_x = min(3u, end - first);
    let samples_y = min(512u, height);
    let samples = samples_x * samples_y;

    for (uint bin = lane; bin < LEVELS * CHANNELS; bin += LANES) {
        counts[bin].store(0u);
    }
    GroupMemoryBarrierWithGroupSync();
    for (uint sample_index = lane; sample_index < samples; sample_index += LANES) {
        let x = first + ((sample_index % samples_x) * 2 + 1) * (end - first) / (2 * samples_x);
        let y = ((sample_index / samples_x) * 2 + 1) * height / (2 * samples_y);
        float3 rgb;
        if (sample_rgb(int2(x, y), rgb)) {
            let b = uint3(round(rgb * float(LEVELS - 1)));
            if (parade) {
                counts[channel * LEVELS + b[channel]].add(1u);
            } else {
                counts[b.r].add(1u);
                counts[LEVELS + b.g].add(1u);
                counts[2 * LEVELS + b.b].add(1u);
            }
        }
    }
    GroupMemoryBarrierWithGroupSync();

    let exposure = 1.0 / log2(1.0 + float(samples));
    let grid_guide = premul(adw::LIGHT5.rgb, 0.16);
    for (uint level = lane; level < LEVELS; level += LANES) {
        let hits = float3(counts[level].load(), counts[LEVELS + level].load(), counts[2 * LEVELS + level].load());
        let density = log2(1.0 + hits) * exposure;
        let trace = lerp(density * density, density, 0.72);
        let alpha = max(trace.r, max(trace.g, trace.b));
        let signal = float4(trace, alpha);
        let grid = (level > 0 && level % (LEVELS / 8) == 0)
            || (parade && column == 0 && group.x > 0);
        let guide = grid ? grid_guide : float4(0.0);
        plot.Store(int2(group.x, LEVELS - 1 - level), over(signal, guide));
    }
}

[shader("compute")]
[numthreads(ACCUM_GROUP, ACCUM_GROUP, 1)]
void accumulate_histogram(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex) {
    let group_size = ACCUM_GROUP * ACCUM_GROUP;
    for (uint bin = lane; bin < LEVELS * CHANNELS; bin += group_size) {
        counts[bin].store(0u);
    }
    GroupMemoryBarrierWithGroupSync();

    float3 rgb;
    if (sample_grid(id.xy, rgb)) {
        let b = uint3(round(rgb * float(LEVELS - 1)));
        counts[b.r].add(1u);
        counts[LEVELS + b.g].add(1u);
        counts[2 * LEVELS + b.b].add(1u);
    }
    GroupMemoryBarrierWithGroupSync();

    for (uint bin = lane; bin < LEVELS * CHANNELS; bin += group_size) {
        let value = counts[bin].load();
        if (value > 0u) {
            bins[bin].add(value);
        }
    }
}

[shader("compute")]
[numthreads(LANES, 1, 1)]
void draw_histogram(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    uint plot_width, plot_height;
    plot.GetDimensions(plot_width, plot_height);

    if (lane < 2u) {
        counts[lane].store(0u);
    }
    GroupMemoryBarrierWithGroupSync();
    var local_interior = 0u;
    var local_all = 0u;
    for (uint c = 0u; c < CHANNELS; c++) {
        for (uint b = lane; b < LEVELS; b += LANES) {
            let v = bins[c * LEVELS + b].load();
            local_all = max(local_all, v);
            if (b > 0u && b + 1u < LEVELS) {
                local_interior = max(local_interior, v);
            }
        }
    }
    if (local_interior > 0u) {
        counts[0].max(local_interior);
    }
    if (local_all > 0u) {
        counts[1].max(local_all);
    }
    GroupMemoryBarrierWithGroupSync();
    let interior_peak = counts[0].load();
    let peak = interior_peak > 0u ? interior_peak : counts[1].load();

    let step = float(LEVELS - 1) / float(max(1u, plot_width - 1u));
    let pos = float(group.x) * step;
    float curve[CHANNELS];
    float slope[CHANNELS];
    for (uint c = 0u; c < CHANNELS; c++) {
        curve[c] = histogram_curve(c, pos, peak);
        slope[c] = abs(histogram_curve(c, pos + step, peak) - histogram_curve(c, pos - step, peak)) * 0.5;
    }

    let grid_x = group.x > 0u && group.x + 1u < plot_width && (group.x % (plot_width / 8u) == 0u);
    let grid_guide = grid_x ? premul(adw::LIGHT5.rgb, 0.16) : float4(0.0);
    let band_height = 76.0;
    let band_stride = 84.0;
    let top_margin = 6.0;

    for (uint y = lane; y < plot_height; y += LANES) {
        var signal = float4(0.0);
        let fy = float(y) - top_margin;
        if (fy >= 0.0) {
            let band = uint(fy / band_stride);
            let local_y = fy - float(band) * band_stride;
            if (band < CHANNELS && local_y <= band_height) {
                let t = (band_height - local_y) / band_height;
                let h = curve[band];
                let dh = slope[band];
                let color = PRIMARY_RGB[band];

                let fill_mask = 1.0 - smoothstep(h - 0.5 / band_height, h + 1.0 / band_height, t);
                let fill_alpha = fill_mask * lerp(0.24, 0.46, saturate(t));
                let edge_half = max(1.1 / band_height, dh);
                let stroke = 1.0 - smoothstep(0.0, edge_half * 1.35, abs(t - h));
                let stroke_alpha = stroke * (h > 0.002 ? 0.95 : 0.36);
                let baseline = abs(local_y - band_height) < 0.75 ? 0.32 : 0.0;
                let alpha = max(max(fill_alpha, stroke_alpha), baseline);
                signal = premul(color, alpha);
            }
        }
        plot.Store(int2(group.x, y), over(signal, grid_guide));
    }
}

[shader("compute")]
[numthreads(ACCUM_GROUP, ACCUM_GROUP, 1)]
void accumulate_chroma(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex) {
    let cie = (parameters.flags & 8) != 0;
    if (lane == 0u) {
        counts[0].store(0u);
    }
    GroupMemoryBarrierWithGroupSync();

    float3 rgb;
    if (sample_grid(id.xy, rgb)) {
        var uv = float2(-1.0);
        if (cie) {
            float2 xy;
            if (srgb_to_cie_xy(rgb, xy)) {
                uv = (xy - CIE_MIN) / CIE_SPAN;
            }
        } else {
            uv = rgb_to_cbcr(rgb) / VECTOR_RADIUS * 0.5 + 0.5;
        }
        if (all(uv >= 0.0) && all(uv <= 1.0)) {
            counts[0].add(1u);
            let bx = min(VECTOR_MAX, uint(round(uv.x * float(VECTOR_MAX))));
            let by = min(VECTOR_MAX, uint(round(uv.y * float(VECTOR_MAX))));
            bins[by * VECTOR_STRIDE + bx].add(1u);
        }
    }
    GroupMemoryBarrierWithGroupSync();

    if (lane == 0u) {
        let valid = counts[0].load();
        if (valid > 0u) {
            bins[VECTOR_TOTAL_SLOT].add(valid);
        }
    }
}

[shader("compute")]
[numthreads(ACCUM_GROUP, ACCUM_GROUP, 1)]
void draw_vectorscope(uint3 id : SV_DispatchThreadID) {
    uint plot_width, plot_height;
    plot.GetDimensions(plot_width, plot_height);
    if (id.x >= plot_width || id.y >= plot_height) {
        return;
    }

    let px = 2.0 / float(plot_width);
    let ndc = float2(
        (float(id.x) + 0.5) / float(plot_width) * 2.0 - 1.0,
        1.0 - (float(id.y) + 0.5) / float(plot_height) * 2.0
    );
    let radius = length(ndc);
    let r_norm = radius / CIRCLE_EXTENT;
    let cbcr = (ndc / CIRCLE_EXTENT) * VECTOR_RADIUS;

    var signal = float4(0.0);
    if (r_norm <= 1.02) {
        let trace = sample_chroma_density(
            cbcr / VECTOR_RADIUS * 0.5 + 0.5,
            bins[VECTOR_TOTAL_SLOT].load()
        );
        if (trace > 0.002) {
            let alpha = saturate(trace * 1.15);
            signal = premul(cbcr_to_pure_rgb(cbcr), alpha);
        }
    }

    var guide = float4(0.0);
    let graticule = adw::LIGHT5.rgb;

    let outer = aa_line(abs(radius - CIRCLE_EXTENT), px * 0.85) * 0.42;
    guide = max(guide, premul(graticule, outer));

    for (uint ring = 1u; ring <= 3u; ring++) {
        let ring_r = CIRCLE_EXTENT * float(ring) * 0.25;
        let cov = aa_line(abs(radius - ring_r), px * 0.6) * 0.14;
        guide = max(guide, premul(graticule, cov));
    }

    if (r_norm <= 1.0) {
        let axis = max(aa_line(abs(ndc.x), px * 0.6), aa_line(abs(ndc.y), px * 0.6)) * 0.20;
        guide = max(guide, premul(graticule, axis));

        if (r_norm >= 0.93) {
            var deg = atan2(ndc.y, ndc.x) * (180.0 / PI);
            if (deg < 0.0) {
                deg += 360.0;
            }
            let d2 = abs(fmod(deg + 1.0, 2.0) - 1.0) * (PI / 180.0) * radius;
            let d10 = abs(fmod(deg + 5.0, 10.0) - 5.0) * (PI / 180.0) * radius;
            let d30 = abs(fmod(deg + 15.0, 30.0) - 15.0) * (PI / 180.0) * radius;
            var tick = 0.0;
            if (r_norm >= 0.975) {
                tick = max(tick, aa_line(d2, px * 0.5) * 0.22);
            }
            if (r_norm >= 0.958) {
                tick = max(tick, aa_line(d10, px * 0.6) * 0.34);
            }
            if (r_norm >= 0.935) {
                tick = max(tick, aa_line(d30, px * 0.7) * 0.45);
            }
            guide = max(guide, premul(graticule, tick));
        }

        // Skin tone indicator (I-axis at 123 degrees from +Cb).
        let i_dir = float2(-0.544639, 0.838671);
        let along = dot(ndc, i_dir);
        if (along >= 0.0) {
            let perp = abs(dot(ndc, float2(-i_dir.y, i_dir.x)));
            let skin = aa_line(perp, px * 0.7) * 0.45;
            guide = max(guide, premul(adw::ORANGE2.rgb, skin));
        }
    }

    for (uint k = 0u; k < 6u; k++) {
        let target_cbcr = 0.75 * rgb_to_cbcr(TARGET_COLORS[k]);
        let target_ndc = (target_cbcr / VECTOR_RADIUS) * CIRCLE_EXTENT;
        let box_cov = bracket_box(ndc - target_ndc, 0.048, 0.018, px) * 0.65;
        if (box_cov > 0.0) {
            guide = max(guide, premul(TARGET_COLORS[k], box_cov));
        }
    }

    plot.Store(int2(id.x, id.y), over(signal, guide));
}

[shader("compute")]
[numthreads(ACCUM_GROUP, ACCUM_GROUP, 1)]
void draw_cie(uint3 id : SV_DispatchThreadID) {
    uint plot_width, plot_height;
    plot.GetDimensions(plot_width, plot_height);
    if (id.x >= plot_width || id.y >= plot_height) {
        return;
    }

    let uv = float2(
        (float(id.x) + 0.5) / float(plot_width),
        1.0 - (float(id.y) + 0.5) / float(plot_height)
    );
    let xy = float2(CIE_MIN) + uv * CIE_SPAN;
    let px = CIE_SPAN / float(plot_width);

    var inside = false;
    var min_edge = 1e6;
    for (uint i = 0u; i < CIE_LOCUS_COUNT; i++) {
        let a = CIE_LOCUS[i];
        let b = CIE_LOCUS[(i + 1u) % CIE_LOCUS_COUNT];
        min_edge = min(min_edge, segment_distance(xy, a, b));
        if ((a.y > xy.y) != (b.y > xy.y)) {
            let x_int = a.x + (xy.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if (xy.x < x_int) {
                inside = !inside;
            }
        }
    }

    var bg = float4(0.0);
    if (xy.x >= -px && xy.x <= 0.8 + px && xy.y >= -px && xy.y <= 0.85 + px) {
        let gx = abs(xy.x - round(xy.x * 10.0) * 0.1);
        let gy = abs(xy.y - round(xy.y * 10.0) * 0.1);
        let grid = max(aa_line(gx, px * 0.55), aa_line(gy, px * 0.55)) * 0.16;
        bg = premul(adw::LIGHT5.rgb, grid);
    }

    let locus_rgb = cie_xy_to_srgb(xy);
    if (inside) {
        bg = over(premul(locus_rgb, 0.20), bg);
    }

    let locus_line = aa_line(min_edge, px * 0.85) * 0.55;
    if (locus_line > 0.0) {
        bg = over(premul(adw::LIGHT4.rgb, locus_line), bg);
    }

    let r709 = float2(0.64, 0.33);
    let g709 = float2(0.30, 0.60);
    let b709 = float2(0.15, 0.06);
    let tri_dist = min(
        segment_distance(xy, r709, g709),
        min(segment_distance(xy, g709, b709), segment_distance(xy, b709, r709))
    );
    let tri_cov = aa_line(tri_dist, px * 0.9) * 0.85;
    if (tri_cov > 0.0) {
        bg = over(premul(adw::LIGHT2.rgb, tri_cov), bg);
    }

    let d65 = float2(0.3127, 0.3290);
    let d65_delta = abs(xy - d65);
    let d65_cross = (d65_delta.x <= 0.016 ? aa_line(d65_delta.y, px * 0.6) : 0.0)
        + (d65_delta.y <= 0.016 ? aa_line(d65_delta.x, px * 0.6) : 0.0);
    let d65_cov = saturate(d65_cross) * 0.65;
    if (d65_cov > 0.0) {
        bg = over(premul(adw::LIGHT1.rgb, d65_cov), bg);
    }

    let trace = sample_chroma_density(uv, bins[VECTOR_TOTAL_SLOT].load());
    var signal = float4(0.0);
    if (trace > 0.002) {
        let alpha = saturate(trace * 1.18);
        signal = premul(locus_rgb, alpha);
    }

    plot.Store(int2(id.x, id.y), over(signal, bg));
}
