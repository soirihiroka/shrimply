#define IKA_FFT_LOG_SIZE 9
#define IKA_FFT_TWO_PAIRS
#include "fft.slang"

groupshared float gaussian_transfer[FFT_SIZE];

void gaussian_kernel_transform(uint lane, uint radius) {
    for (uint i = lane; i < FFT_SIZE; i += FFT_LANES) {
        int offset = i < FFT_SIZE / 2u ? int(i) : int(i) - int(FFT_SIZE);
        let weight = abs(offset) <= int(radius) ? gaussian_weight(offset, radius) : 0.0f;
        coefficients[fft_input_index(i)] = float4(weight, 0.0f, 0.0f, 0.0f);
    }
    fft_transform(lane, -1.0);
    let normalization = 1.0f / (coefficients[0].x * float(FFT_SIZE));
    for (uint i = lane; i < FFT_SIZE; i += FFT_LANES) {
        gaussian_transfer[i] = coefficients[i].x * normalization;
    }
    GroupMemoryBarrierWithGroupSync();
}

// Each workgroup loads one tile and both halos. Only the central lanes are
// written, discarding the edges that would wrap in a circular convolution.
float4 gaussian_tile(
    StructuredBuffer<uint> input, uint width, uint length, uint2 group, uint lane, uint radius, bool vertical
) {
    uint2 tile = uint2(group.x * FFT_LANES, group.y);
    radius = min(radius, MAX_GAUSSIAN_RADIUS);
    gaussian_kernel_transform(lane, radius);
    for (uint i = lane; i < FFT_SIZE; i += FFT_LANES) {
        uint x = uint(clamp(int(tile.x + i) - int(radius), 0, int(length) - 1));
        let index = vertical ? x * width + tile.y : tile.y * width + x;
        Color sample = color_from_rgba(input[index]);
        if (!vertical) {
            sample = color_premultiply(sample);
        }
        coefficients[fft_input_index(i)] = float4(sample.r, sample.g, sample.b, sample.a);
    }
    fft_transform(lane, -1.0);
    for (uint i = lane; i < FFT_SIZE; i += FFT_LANES) {
        coefficients[i] *= gaussian_transfer[i];
    }
    GroupMemoryBarrierWithGroupSync();
    fft_inverse(lane);
    return coefficients[lane + radius];
}

[shader("compute")]
[numthreads(FFT_LANES, 1, 1)]
void gaussian_fft_horizontal(
    uint3 group : SV_GroupID, uint lane : SV_GroupIndex,
    StructuredBuffer<uint> input, uniform uint width, RWStructuredBuffer<uint> output, uniform uint radius
) {
    let value = gaussian_tile(input, width, width, group.xy, lane, radius, false);
    let x = group.x * FFT_LANES + lane;
    if (x < width) {
        output[group.y * width + x] = color_to_rgba(color(value.x, value.y, value.z, value.w));
    }
}

[shader("compute")]
[numthreads(FFT_LANES, 1, 1)]
void gaussian_fft_vertical(
    uint3 group : SV_GroupID, uint lane : SV_GroupIndex,
    StructuredBuffer<uint> input, StructuredBuffer<uint> original, uniform uint width, uniform uint height,
    RWStructuredBuffer<uint> output, uniform uint radius, uniform uint blur_rgb, uniform uint blur_alpha
) {
    let value = gaussian_tile(input, width, height, group.xy, lane, radius, true);
    let y = group.x * FFT_LANES + lane;
    if (y < height) {
        let index = y * width + group.y;
        output[index] = gaussian_output(value, original[index], blur_rgb != 0u, blur_alpha != 0u);
    }
}
