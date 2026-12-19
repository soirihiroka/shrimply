import adw;

[[vk::binding(0, 0)]] Texture2D<float4> image;
[[vk::binding(1, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> plot;

struct WaveformParameters {
    uint flags;
    float scale;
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
static const float TAU = 6.28318530718;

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

// Smooth polar representation of the CIE 1931 2-degree spectral locus (380nm..700nm)
// around equal-energy white (1/3, 1/3), uniformly sampled in clockwise angle for C1 Catmull-Rom SDF.
static const uint CIE_RADII_COUNT = 128;
static const float2 CIE_CENTER = float2(1.0 / 3.0, 1.0 / 3.0);
static const float2 CIE_P380 = float2(0.17411, 0.00496);
static const float2 CIE_P700 = float2(0.73469, 0.26531);
static const float2 CIE_PURPLE_NORMAL = float2(0.4212187, -0.9069591);
static const float CIE_START_ANGLE = -2.0222791;
static const float CIE_END_ANGLE = 4.4287944;
static const float CIE_RADII[CIE_RADII_COUNT] = {
    0.364940, 0.363688, 0.360909, 0.358002, 0.354190, 0.349421, 0.344273, 0.339031,
    0.333859, 0.328839, 0.324043, 0.319541, 0.315373, 0.311570, 0.308139, 0.305047,
    0.302267, 0.299773, 0.297547, 0.295571, 0.293853, 0.292406, 0.291236, 0.290347,
    0.289743, 0.289427, 0.289404, 0.289678, 0.290254, 0.291137, 0.292332, 0.293844,
    0.295682, 0.297853, 0.300367, 0.303236, 0.306472, 0.310088, 0.314101, 0.318525,
    0.323389, 0.328739, 0.334603, 0.341007, 0.347981, 0.355552, 0.363750, 0.372599,
    0.382117, 0.392377, 0.403521, 0.415555, 0.428449, 0.442123, 0.456427, 0.471356,
    0.487198, 0.503469, 0.519345, 0.534134, 0.548239, 0.559518, 0.565118, 0.565390,
    0.558218, 0.541919, 0.522236, 0.500440, 0.478979, 0.458020, 0.437779, 0.418682,
    0.400781, 0.384273, 0.369043, 0.355159, 0.342463, 0.330886, 0.320365, 0.310768,
    0.302027, 0.294082, 0.286860, 0.280288, 0.274316, 0.268900, 0.263997, 0.259566,
    0.255576, 0.252000, 0.248816, 0.246003, 0.243539, 0.241408, 0.239599, 0.238103,
    0.236910, 0.236013, 0.235404, 0.235082, 0.235045, 0.235295, 0.235836, 0.236669,
    0.237800, 0.239235, 0.240984, 0.243056, 0.245467, 0.248234, 0.251375, 0.254907,
    0.258852, 0.263237, 0.268097, 0.273480, 0.279439, 0.286029, 0.293306, 0.301338,
    0.310212, 0.320044, 0.330958, 0.343031, 0.356416, 0.371442, 0.388218, 0.407080,
};

// Each workgroup accumulates one plot column (waveform) or local histogram bins.
groupshared Atomic<uint> counts[LEVELS * CHANNELS];

float4 over(float4 src, float4 dst) {
    return src + dst * (1.0 - src.a);
}

float4 premul(float3 rgb, float alpha) {
    return float4(rgb * alpha, alpha);
}

float dpi_scale() {
    return max(1.0, parameters.scale);
}

// Crisp line coverage with a constant 1-physical-pixel antialiasing transition.
float aa_line(float dist, float half_width, float px) {
    return 1.0 - smoothstep(max(0.0, half_width - 0.5 * px), half_width + 0.5 * px, dist);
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

float segment_distance(float2 p, float2 a, float2 b) {
    let ab = b - a;
    let denom = dot(ab, ab);
    let t = denom > 0.0 ? saturate(dot(p - a, ab) / denom) : 0.0;
    return length(p - (a + ab * t));
}

float cie_horseshoe_sdf(float2 xy) {
    let d_purple = dot(xy - CIE_P700, CIE_PURPLE_NORMAL);
    let rel = xy - CIE_CENTER;
    let r = length(rel);
    if (r < 1e-5) {
        return d_purple;
    }
    var th = CIE_START_ANGLE - atan2(rel.y, rel.x);
    if (th < 0.0) {
        th += TAU;
    }
    if (th >= CIE_END_ANGLE) {
        return d_purple <= 0.0 ? d_purple : segment_distance(xy, CIE_P700, CIE_P380);
    }
    let step_scale = float(CIE_RADII_COUNT - 1u) / CIE_END_ANGLE;
    let s = th * step_scale;
    let i = min(CIE_RADII_COUNT - 2u, uint(floor(s)));
    let t = s - float(i);
    let r1 = CIE_RADII[i];
    let r2 = CIE_RADII[i + 1u];
    let r0 = i > 0u ? CIE_RADII[i - 1u] : (2.0 * r1 - r2);
    let r3 = i + 2u < CIE_RADII_COUNT ? CIE_RADII[i + 2u] : (2.0 * r2 - r1);
    let a = -0.5 * r0 + 1.5 * r1 - 1.5 * r2 + 0.5 * r3;
    let b = r0 - 2.5 * r1 + 2.0 * r2 - 0.5 * r3;
    let c = -0.5 * r0 + 0.5 * r2;
    let R = ((a * t + b) * t + c) * t + r1;
    let dR = ((3.0 * a * t + 2.0 * b) * t + c) * step_scale;
    let grad = length(float2(1.0, dR / max(R, 1e-4)));
    let d_curve = (r - R) / grad;
    if (d_curve > 0.0 || d_purple > 0.0) {
        return length(max(float2(d_curve, d_purple), float2(0.0)));
    }
    return max(d_curve, d_purple);
}

float bracket_box(float2 delta, float half_size, float corner_len, float px, float dpi) {
    let a = abs(delta);
    let stroke_hw = 0.65 * px * dpi;
    let on_x = abs(a.x - half_size);
    let on_y = abs(a.y - half_size);
    let near_corner_y = a.y <= half_size + stroke_hw && a.y >= half_size - corner_len;
    let near_corner_x = a.x <= half_size + stroke_hw && a.x >= half_size - corner_len;
    var cov = 0.0;
    if (near_corner_y) {
        cov = max(cov, aa_line(on_x, stroke_hw, px));
    }
    if (near_corner_x) {
        cov = max(cov, aa_line(on_y, stroke_hw, px));
    }
    let inner = 0.012;
    if (a.y <= inner) {
        cov = max(cov, aa_line(a.x, 0.5 * px * dpi, px) * 0.7);
    }
    if (a.x <= inner) {
        cov = max(cov, aa_line(a.y, 0.5 * px * dpi, px) * 0.7);
    }
    return cov;
}

float3 waveform_level_density(uint level, float exposure) {
    let hits = float3(
        counts[level].load(),
        counts[LEVELS + level].load(),
        counts[2 * LEVELS + level].load()
    );
    return log2(1.0 + hits) * exposure;
}

[shader("compute")]
[numthreads(LANES, 1, 1)]
void waveform(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    let parade = (parameters.flags & 1) != 0;
    uint width, height, plot_width, plot_height;
    image.GetDimensions(width, height);
    plot.GetDimensions(plot_width, plot_height);
    if (group.x >= plot_width) {
        return;
    }

    let b1 = plot_width / CHANNELS;
    let b2 = (2u * plot_width) / CHANNELS;
    var channel = 0u;
    var column = group.x;
    var columns = plot_width;
    if (parade) {
        var band_start = 0u;
        var band_end = plot_width;
        if (group.x < b1) {
            channel = 0u;
            band_start = 0u;
            band_end = b1;
        } else if (group.x < b2) {
            channel = 1u;
            band_start = b1;
            band_end = b2;
        } else {
            channel = 2u;
            band_start = b2;
            band_end = plot_width;
        }
        columns = max(1u, band_end - band_start);
        column = min(group.x - band_start, columns - 1u);
    }

    let first = column * width / columns;
    let end = min(width, max(first + 1u, (column + 1u) * width / columns));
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

    let dpi = dpi_scale();
    let exposure = 1.0 / log2(1.0 + float(samples));
    let grid_hw = 0.55 * dpi;
    let max_y = float(max(1u, plot_height - 1u));
    let div_dist = min(abs(float(group.x) - float(b1)), abs(float(group.x) - float(b2)));
    let parade_div = parade && plot_width >= CHANNELS
        ? aa_line(div_dist, grid_hw, 1.0)
        : 0.0;

    for (uint y = lane; y < plot_height; y += LANES) {
        let y_norm = float(plot_height - 1u - y) / max_y;
        let level_f = y_norm * float(LEVELS - 1u);
        var density = float3(0.0);
        if (plot_height >= LEVELS) {
            let b0 = min(LEVELS - 1u, uint(floor(level_f)));
            let b1 = min(b0 + 1u, LEVELS - 1u);
            density = lerp(
                waveform_level_density(b0, exposure),
                waveform_level_density(b1, exposure),
                level_f - float(b0)
            );
        } else {
            let span = float(LEVELS) / float(plot_height);
            let lo = min(LEVELS - 1u, uint(floor(float(plot_height - 1u - y) * span)));
            let hi = min(LEVELS - 1u, uint(ceil(float(plot_height - y) * span)));
            for (uint b = lo; b <= hi; b++) {
                density = max(density, waveform_level_density(b, exposure));
            }
        }
        let trace = lerp(density * density, density, 0.72);
        let alpha = max(trace.r, max(trace.g, trace.b));
        let signal = float4(trace, alpha);

        let nearest_tick = clamp(round(y_norm * 8.0), 1.0, 7.0);
        let tick_y = (1.0 - nearest_tick / 8.0) * max_y;
        let grid_cov = max(aa_line(abs(float(y) - tick_y), grid_hw, 1.0), parade_div) * 0.18;
        let guide = premul(adw::LIGHT5.rgb, grid_cov);
        plot.Store(int2(group.x, y), over(signal, guide));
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
    if (group.x >= plot_width) {
        return;
    }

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

    let dpi = dpi_scale();
    let max_x = float(max(1u, plot_width - 1u));
    let step = float(LEVELS - 1) / max_x;
    let pos = float(group.x) * step;
    float curve[CHANNELS];
    float slope[CHANNELS];
    for (uint c = 0u; c < CHANNELS; c++) {
        curve[c] = histogram_curve(c, pos, peak);
        slope[c] = abs(histogram_curve(c, pos + step, peak) - histogram_curve(c, pos - step, peak)) * 0.5;
    }

    let x_norm = float(group.x) / max_x;
    let nearest_tick = clamp(round(x_norm * 8.0), 1.0, 7.0);
    let tick_x = nearest_tick / 8.0 * max_x;
    let grid_cov = aa_line(abs(float(group.x) - tick_x), 0.55 * dpi, 1.0) * 0.18;
    let grid_guide = premul(adw::LIGHT5.rgb, grid_cov);

    let margin = round(6.0 * dpi);
    let gap = round(8.0 * dpi);
    let band_height = max(1.0, (float(plot_height) - 2.0 * margin - 2.0 * gap) / 3.0);
    let band_stride = band_height + gap;
    let stroke_hw = 0.85 * dpi;
    let baseline_hw = 0.6 * dpi;

    for (uint y = lane; y < plot_height; y += LANES) {
        var signal = float4(0.0);
        let fy = float(y) - margin;
        if (fy >= 0.0) {
            let band = uint(fy / band_stride);
            let local_y = fy - float(band) * band_stride;
            if (band < CHANNELS && local_y <= band_height + baseline_hw + 1.0) {
                let h_px = curve[band] * band_height;
                let dy_from_bottom = band_height - local_y;
                let dh_px = slope[band] * band_height;
                let color = PRIMARY_RGB[band];

                let fill_mask = (1.0 - smoothstep(h_px - 0.5, h_px + 0.5, dy_from_bottom))
                    * smoothstep(-0.5, 0.5, dy_from_bottom);
                let t = saturate(dy_from_bottom / band_height);
                let fill_alpha = fill_mask * lerp(0.24, 0.46, t);

                let edge_hw = max(stroke_hw, dh_px);
                let stroke = aa_line(abs(dy_from_bottom - h_px), edge_hw, 1.0);
                let stroke_alpha = stroke * (curve[band] > 0.002 ? 0.95 : 0.36);

                let baseline = aa_line(abs(dy_from_bottom), baseline_hw, 1.0) * 0.36;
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

    let dpi = dpi_scale();
    let px = 2.0 / float(min(plot_width, plot_height));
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

    let outer = aa_line(abs(radius - CIRCLE_EXTENT), 0.75 * px * dpi, px) * 0.45;
    guide = max(guide, premul(graticule, outer));

    for (uint ring = 1u; ring <= 3u; ring++) {
        let ring_r = CIRCLE_EXTENT * float(ring) * 0.25;
        let cov = aa_line(abs(radius - ring_r), 0.55 * px * dpi, px) * 0.16;
        guide = max(guide, premul(graticule, cov));
    }

    if (r_norm <= 1.0) {
        let axis = max(
            aa_line(abs(ndc.x), 0.55 * px * dpi, px),
            aa_line(abs(ndc.y), 0.55 * px * dpi, px)
        ) * 0.22;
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
                tick = max(tick, aa_line(d2, 0.45 * px * dpi, px) * 0.24);
            }
            if (r_norm >= 0.958) {
                tick = max(tick, aa_line(d10, 0.55 * px * dpi, px) * 0.36);
            }
            if (r_norm >= 0.935) {
                tick = max(tick, aa_line(d30, 0.65 * px * dpi, px) * 0.48);
            }
            guide = max(guide, premul(graticule, tick));
        }

        // Skin tone indicator (I-axis at 123 degrees from +Cb).
        let i_dir = float2(-0.544639, 0.838671);
        let along = dot(ndc, i_dir);
        if (along >= 0.0) {
            let perp = abs(dot(ndc, float2(-i_dir.y, i_dir.x)));
            let skin = aa_line(perp, 0.65 * px * dpi, px) * 0.48;
            guide = max(guide, premul(adw::ORANGE2.rgb, skin));
        }
    }

    for (uint k = 0u; k < 6u; k++) {
        let target_cbcr = 0.75 * rgb_to_cbcr(TARGET_COLORS[k]);
        let target_ndc = (target_cbcr / VECTOR_RADIUS) * CIRCLE_EXTENT;
        let box_cov = bracket_box(ndc - target_ndc, 0.048, 0.018, px, dpi) * 0.68;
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

    let dpi = dpi_scale();
    let uv = float2(
        (float(id.x) + 0.5) / float(plot_width),
        1.0 - (float(id.y) + 0.5) / float(plot_height)
    );
    let xy = float2(CIE_MIN) + uv * CIE_SPAN;
    let px = CIE_SPAN / float(min(plot_width, plot_height));

    var bg = float4(0.0);
    let grid_pad = 0.5 * px * (dpi + 1.0);
    if (xy.x >= -grid_pad && xy.x <= 0.8 + grid_pad && xy.y >= -grid_pad && xy.y <= 0.85 + grid_pad) {
        let gx = abs(xy.x - round(xy.x * 10.0) * 0.1);
        let gy = abs(xy.y - round(xy.y * 10.0) * 0.1);
        let grid = max(
            aa_line(gx, 0.5 * px * dpi, px),
            aa_line(gy, 0.5 * px * dpi, px)
        ) * 0.18;
        bg = premul(adw::LIGHT5.rgb, grid);
    }

    let sdf = cie_horseshoe_sdf(xy);
    let locus_rgb = cie_xy_to_srgb(xy);
    let inside_cov = 1.0 - smoothstep(-0.5 * px, 0.5 * px, sdf);
    if (inside_cov > 0.0) {
        bg = over(premul(locus_rgb, 0.20 * inside_cov), bg);
    }

    let locus_line = aa_line(abs(sdf), 0.75 * px * dpi, px) * 0.58;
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
    let tri_cov = aa_line(tri_dist, 0.85 * px * dpi, px) * 0.88;
    if (tri_cov > 0.0) {
        bg = over(premul(adw::LIGHT2.rgb, tri_cov), bg);
    }

    let d65 = float2(0.3127, 0.3290);
    let d65_delta = abs(xy - d65);
    let d65_cross = (d65_delta.x <= 0.016 ? aa_line(d65_delta.y, 0.6 * px * dpi, px) : 0.0)
        + (d65_delta.y <= 0.016 ? aa_line(d65_delta.x, 0.6 * px * dpi, px) : 0.0);
    let d65_cov = saturate(d65_cross) * 0.72;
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
