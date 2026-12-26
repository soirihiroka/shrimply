module noise_bits;

// Floor of 2^32 / phi and the two MurmurHash3 finalizer multipliers.
// Distinct odd strides keep coordinate and sample axes independent.
public static const uint GOLDEN_RATIO_32 = 0x9e3779b9u;
public static const uint HASH_Y_STRIDE = 0x85ebca6bu;
static const uint HASH_Z_STRIDE = 0xc2b2ae35u;
public static const float UINT32_TO_UNIT = 1.0 / 4294967296.0;

public uint coordinate_seed(uint x, uint y, uint z) {
    return x * GOLDEN_RATIO_32 ^ y * HASH_Y_STRIDE ^ z * HASH_Z_STRIDE;
}

// Map exactly 24 bits into [0, 1) using the precision of binary32.
public float unit_float24(uint bits) {
    static const uint RANGE = 1u << 24u;
    return float(bits & (RANGE - 1u)) / float(RANGE);
}

// lowbias32 finalizer, matched by panko::math::noise::mix_bits.
// Unsigned overflow is intentional. Changing the multipliers changes seeded artwork.
static const uint LOWBIAS32_FIRST_MULTIPLIER = 0x7feb352du;
static const uint LOWBIAS32_SECOND_MULTIPLIER = 0x846ca68bu;

// Toon shading uses only the first round.
public uint mix_bits_first_round(uint bits) {
    bits = (bits ^ (bits >> 16u)) * LOWBIAS32_FIRST_MULTIPLIER;
    return bits ^ (bits >> 15u);
}

public uint mix_bits(uint bits) {
    bits = mix_bits_first_round(bits) * LOWBIAS32_SECOND_MULTIPLIER;
    return bits ^ (bits >> 16u);
}
