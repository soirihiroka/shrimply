#define IKA_FFT_LOG_SIZE 11
#include "fft.slang"

struct AudioScopeParameters {
    uint frames;
    uint sample_rate;
    uint columns;
    uint mode;
};

[[vk::binding(0, 0)]] StructuredBuffer<float2> samples;
[[vk::binding(1, 0)]] RWStructuredBuffer<float> powers;
[[vk::binding(2, 0)]] ConstantBuffer<AudioScopeParameters> parameters;
[[vk::binding(3, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> plot;

static const uint BANDS = 192;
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

groupshared float spectrum_level;
groupshared float2 waveform_min;
groupshared float2 waveform_max;

[shader("compute")]
[numthreads(FFT_LANES, 1, 1)]
void draw_audio(uint3 group : SV_GroupID, uint row : SV_GroupIndex) {
    let column = group.x;
    if (row == 0u) {
        if (parameters.mode == 1u) {
            let band = BANDS - 1u - column * BANDS / parameters.columns;
            float sum = 0.0;
            for (uint i = 0u; i < parameters.columns; ++i) {
                sum += powers[i * BANDS + band];
            }
            spectrum_level = level(sum / float(parameters.columns));
        } else if (parameters.mode == 2u) {
            let first = column * parameters.frames / parameters.columns;
            let end = min(parameters.frames, max(first + 1u, (column + 1u) * parameters.frames / parameters.columns));
            float2 minimum = samples[first];
            float2 maximum = minimum;
            for (uint i = first + 1u; i < end; ++i) {
                minimum = min(minimum, samples[i]);
                maximum = max(maximum, samples[i]);
            }
            waveform_min = clamp(minimum, -1.0, 1.0);
            waveform_max = clamp(maximum, -1.0, 1.0);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (row >= BANDS) {
        return;
    }
    float3 color = float3(0.035, 0.035, 0.07);
    if (parameters.mode == 0u) {
        color = heat(level(powers[column * BANDS + row]));
    } else if (parameters.mode == 1u) {
        let y = 1.0 - float(row) / float(BANDS - 1u);
        if (spectrum_level > 0.0 && y <= spectrum_level) {
            color = heat(0.45 + y * 0.55);
        }
    } else {
        let lane = row / (BANDS / 2u);
        let y = 1.0 - 2.0 * float(row % (BANDS / 2u)) / float(BANDS / 2u);
        let tolerance = 2.0 / float(BANDS / 2u);
        if (y >= waveform_min[lane] - tolerance && y <= waveform_max[lane] + tolerance) {
            color = lane == 0u ? float3(0.38, 0.75, 0.99) : float3(0.55, 0.89, 0.66);
        } else if (row == BANDS / 2u) {
            color = float3(0.18, 0.18, 0.24);
        }
    }
    plot.Store(int2(column, row), float4(color, 1.0));
}
