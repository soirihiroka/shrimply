module noise_bits;

// Floor of 2^32 / phi and the two MurmurHash3 finalizer multipliers.
// Distinct odd strides keep coordinate and sample axes independent.
public static const uint GOLDEN_RATIO_32 = 0x9e3779b9u;
public static const uint MURMUR3_FIRST_MULTIPLIER = 0x85ebca6bu;
public static const uint MURMUR3_SECOND_MULTIPLIER = 0xc2b2ae35u;
// Existing wipe and dissolve patterns use a separate set of spatial strides.
public static const uint PIXEL_X_STRIDE = 0x8da6b343u;
public static const uint PIXEL_Y_STRIDE = 0xd8163841u;
public static const uint PIXEL_SEED_STRIDE = 0xcb1ab31fu;
public static const float UINT32_TO_UNIT = 1.0 / 4294967296.0;

public uint coordinate_seed(uint x, uint y, uint z) {
    return x * GOLDEN_RATIO_32 ^ y * MURMUR3_FIRST_MULTIPLIER ^ z * MURMUR3_SECOND_MULTIPLIER;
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
