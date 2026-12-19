#define IKA_FFT_LOG_SIZE 11
#include "fft.slang"
import adw;

struct AudioScopeParameters {
    uint frames;
    uint sample_rate;
    uint columns;
    uint mode;
    float scale;
};

[[vk::binding(0, 0)]] StructuredBuffer<float2> samples;
[[vk::binding(1, 0)]] RWStructuredBuffer<float> powers;
[[vk::binding(2, 0)]] ConstantBuffer<AudioScopeParameters> parameters;
[[vk::binding(3, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> plot;

static const uint BANDS = 192;
static const uint DRAW_LANES = 64;
static const float LOW_HZ = 48.0;
static const float FLOOR_DB = -84.0;

float level(float power) {
    return saturate((10.0 * log10(max(power, 1e-12)) - FLOOR_DB) / -FLOOR_DB);
}

uint frequency_bin(uint band) {
    let nyquist = float(parameters.sample_rate) * 0.5;
    let hz = nyquist * pow(LOW_HZ / nyquist, float(band) / float(BANDS));
    return uint(round(hz * float(FFT_SIZE) / float(parameters.sample_rate)));
}

[shader("compute")]
[numthreads(FFT_LANES, 1, 1)]
void analyze_audio(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    let center = (2u * group.x + 1u) * parameters.frames / (2u * parameters.columns);
    for (uint sample = lane; sample < FFT_SIZE; sample += FFT_LANES) {
        let index = int(center) + int(sample) - int(FFT_SIZE / 2u);
        let window = 0.5 - 0.5 * cos(TAU * float(sample) / float(FFT_SIZE - 1u));
        float2 value = float2(0.0);
        if (index >= 0 && uint(index) < parameters.frames) {
            value = samples[uint(index)] * window;
        }
        coefficients[fft_input_index(sample)] = value;
    }
    fft_transform(lane, -1.0);

    if (lane < BANDS) {
        float peak = 0.0;
        for (uint bin = frequency_bin(lane + 1u); bin <= frequency_bin(lane); ++bin) {
            // A complex transform packs L as real and R as imaginary. Averaging
            // their powers is equivalent to summing the conjugate bin pair / 4.
            let a = coefficients[bin];
            let b = coefficients[(FFT_SIZE - bin) % FFT_SIZE];
            peak = max(peak, dot(a, a) + dot(b, b));
        }
        let window_sum = float(FFT_SIZE - 1u) * 0.5;
        powers[group.x * BANDS + lane] = peak / (window_sum * window_sum);
    }
}

float3 heat(float value) {
    float3 colors[5] = {
        float3(9.0, 9.0, 18.0), float3(59.0, 32.0, 109.0),
        float3(167.0, 46.0, 107.0), float3(244.0, 118.0, 66.0),
        float3(252.0, 245.0, 164.0)
    };
    let stop = value * 4.0;
    let index = min(uint(stop), 3u);
    return lerp(colors[index], colors[index + 1u], stop - float(index)) / 255.0;
}

float band_average_power(uint band) {
    float sum = 0.0;
    for (uint i = 0u; i < parameters.columns; ++i) {
        sum += powers[i * BANDS + band];
    }
    return sum / float(parameters.columns);
}

groupshared float spectrum_level;
groupshared float2 waveform_min;
groupshared float2 waveform_max;

[shader("compute")]
[numthreads(DRAW_LANES, 1, 1)]
void draw_audio(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    uint plot_width, plot_height;
    plot.GetDimensions(plot_width, plot_height);
    if (group.x >= plot_width) {
        return;
    }

    let column = group.x;
    let max_x = float(max(1u, plot_width - 1u));
    if (lane == 0u) {
        if (parameters.mode == 1u) {
            let band_f = float(BANDS - 1u) * (1.0 - float(column) / max_x);
            let b0 = min(BANDS - 1u, uint(floor(band_f)));
            let b1 = min(b0 + 1u, BANDS - 1u);
            let p0 = band_average_power(b0);
            let p1 = b1 == b0 ? p0 : band_average_power(b1);
            spectrum_level = lerp(level(p0), level(p1), band_f - float(b0));
        } else if (parameters.mode == 2u) {
            let q = parameters.frames / plot_width;
            let r = parameters.frames % plot_width;
            let first = q * column + (r * column) / plot_width;
            let next = q * (column + 1u) + (r * (column + 1u)) / plot_width;
            let end = min(parameters.frames, max(first + 1u, next));
            let clamped_first = min(first, parameters.frames - 1u);
            float2 minimum = samples[clamped_first];
            float2 maximum = minimum;
            for (uint i = clamped_first + 1u; i < end; ++i) {
                minimum = min(minimum, samples[i]);
                maximum = max(maximum, samples[i]);
            }
            waveform_min = clamp(minimum, -1.0, 1.0);
            waveform_max = clamp(maximum, -1.0, 1.0);
        }
    }
    GroupMemoryBarrierWithGroupSync();

    let dpi = max(1.0, parameters.scale);
    let max_y = float(max(1u, plot_height - 1u));
    let bg = float3(0.035, 0.035, 0.07);

    for (uint row = lane; row < plot_height; row += DRAW_LANES) {
        float3 color = bg;
        if (parameters.mode == 0u) {
            let u = float(column) / max_x * float(parameters.columns - 1u);
            let v = float(row) / max_y * float(BANDS - 1u);
            let x0 = min(parameters.columns - 1u, uint(floor(u)));
            let y0 = min(BANDS - 1u, uint(floor(v)));
            let x1 = min(x0 + 1u, parameters.columns - 1u);
            let y1 = min(y0 + 1u, BANDS - 1u);
            let fx = u - float(x0);
            let fy = v - float(y0);
            let l00 = level(powers[x0 * BANDS + y0]);
            let l10 = level(powers[x1 * BANDS + y0]);
            let l01 = level(powers[x0 * BANDS + y1]);
            let l11 = level(powers[x1 * BANDS + y1]);
            color = heat(lerp(lerp(l00, l10, fx), lerp(l01, l11, fx), fy));
        } else if (parameters.mode == 1u) {
            let y_px = float(plot_height - 1u - row);
            let top_px = spectrum_level * max_y;
            let cov = spectrum_level > 0.0
                ? (1.0 - smoothstep(top_px - 0.5, top_px + 0.5, y_px))
                : 0.0;
            let y_norm = y_px / max_y;
            color = lerp(bg, heat(0.45 + y_norm * 0.55), cov);
        } else {
            let y_center = float(row) + 0.5;
            let half_h = float(plot_height) * 0.5;
            let lane_idx = y_center < half_h ? 0u : 1u;
            let lane_top = lane_idx == 0u ? 0.0 : half_h;
            let lane_h = max(1.0, half_h);
            let lane_center = lane_top + lane_h * 0.5;
            let y_hi = lane_center - waveform_max[lane_idx] * (lane_h * 0.46);
            let y_lo = lane_center - waveform_min[lane_idx] * (lane_h * 0.46);
            let min_hw = 0.65 * dpi;
            let dist_wave = max(0.0, max(y_hi - y_center, y_center - y_lo));
            let wave_cov = 1.0 - smoothstep(max(0.0, min_hw - 0.5), min_hw + 0.5, dist_wave);
            let wave_rgb = lane_idx == 0u ? adw::BLUE2.rgb : adw::GREEN2.rgb;

            let div_hw = 0.55 * dpi;
            let div_cov = (1.0 - smoothstep(max(0.0, div_hw - 0.5), div_hw + 0.5, abs(y_center - half_h))) * 0.28;
            color = lerp(bg, adw::LIGHT5.rgb, div_cov);
            color = lerp(color, wave_rgb, wave_cov);
        }
        plot.Store(int2(column, row), float4(color, 1.0));
    }
}
