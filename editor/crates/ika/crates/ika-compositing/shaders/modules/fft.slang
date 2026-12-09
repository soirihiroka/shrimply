// Decimation in time. Call from every lane after loading bit-reversed input.
static const uint FFT_LOG_SIZE = IKA_FFT_LOG_SIZE;
static const uint FFT_SIZE = 1u << FFT_LOG_SIZE;
static const uint FFT_LANES = 256;
static const float TAU = 6.28318530718;

#ifdef IKA_FFT_TWO_PAIRS
typedef float4 FftValue;
FftValue fft_rotate(FftValue value, float2 twiddle) {
    return value * twiddle.x + value.yxwz * float4(-twiddle.y, twiddle.y, -twiddle.y, twiddle.y);
}
#else
typedef float2 FftValue;
FftValue fft_rotate(FftValue value, float2 twiddle) {
    return value * twiddle.x + value.yx * float2(-twiddle.y, twiddle.y);
}
#endif

groupshared FftValue coefficients[FFT_SIZE];

uint fft_input_index(uint index) {
    return reversebits(index) >> (32u - FFT_LOG_SIZE);
}

void fft_transform(uint lane, float sign) {
    GroupMemoryBarrierWithGroupSync();
    for (uint half_size = 1u; half_size < FFT_SIZE; half_size *= 2u) {
        for (uint i = lane; i < FFT_SIZE / 2u; i += FFT_LANES) {
            let offset = i % half_size;
            let first = (i - offset) * 2u + offset;
            let second = first + half_size;
            let angle = sign * TAU * float(offset) / float(half_size * 2u);
            let twiddle = float2(cos(angle), sin(angle));
            let a = coefficients[first];
            let product = fft_rotate(coefficients[second], twiddle);
            coefficients[first] = a + product;
            coefficients[second] = a - product;
        }
        GroupMemoryBarrierWithGroupSync();
    }
}

void fft_inverse(uint lane) {
    for (uint i = lane; i < FFT_SIZE; i += FFT_LANES) {
        let reversed = fft_input_index(i);
        if (i < reversed) {
            let value = coefficients[i];
            coefficients[i] = coefficients[reversed];
            coefficients[reversed] = value;
        }
    }
    fft_transform(lane, 1.0);
}
