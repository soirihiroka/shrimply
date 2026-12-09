// Decimation in time. Call from every lane after loading bit-reversed input.
static const uint FFT_LOG_SIZE = 11;
static const uint FFT_SIZE = 1u << FFT_LOG_SIZE;
static const uint FFT_LANES = 256;
static const float TAU = 6.28318530718;
groupshared float2 coefficients[FFT_SIZE];

uint fft_input_index(uint index) {
    return reversebits(index) >> (32u - FFT_LOG_SIZE);
}

void fft_forward(uint lane) {
    GroupMemoryBarrierWithGroupSync();
    for (uint half_size = 1u; half_size < FFT_SIZE; half_size *= 2u) {
        for (uint i = lane; i < FFT_SIZE / 2u; i += FFT_LANES) {
            let offset = i % half_size;
            let first = (i - offset) * 2u + offset;
            let second = first + half_size;
            let angle = -TAU * float(offset) / float(half_size * 2u);
            let twiddle = float2(cos(angle), sin(angle));
            let a = coefficients[first];
            let b = coefficients[second];
            let product = float2(
                b.x * twiddle.x - b.y * twiddle.y,
                b.x * twiddle.y + b.y * twiddle.x
            );
            coefficients[first] = a + product;
            coefficients[second] = a - product;
        }
        GroupMemoryBarrierWithGroupSync();
    }
}
