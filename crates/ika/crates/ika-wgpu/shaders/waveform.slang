[[vk::binding(0, 0)]] Texture2D<float4> image;
[[vk::binding(1, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> plot;

struct WaveformParameters {
    uint flags;
};
[[vk::binding(2, 0)]] ConstantBuffer<WaveformParameters> parameters;

static const uint LEVELS = 256;
static const uint CHANNELS = 3;
static const uint LANES = 64;

// Each workgroup accumulates one plot column in shared memory.
groupshared Atomic<uint> counts[LEVELS * CHANNELS];

float3 srgb(float3 linear) {
    return select(linear > 0.0031308, 1.055 * pow(linear, 1.0 / 2.4) - 0.055, 12.92 * linear);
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
        let pixel = image.Load(int3(x, y, 0));
        if (pixel.a > 0.0) {
            float3 rgb = pixel.rgb;
            if ((parameters.flags & 4) != 0) {
                rgb /= pixel.a;
            }
            rgb = saturate(rgb);
            if ((parameters.flags & 2) != 0) {
                rgb = srgb(rgb);
            }
            let bins = uint3(round(rgb * float(LEVELS - 1)));
            if (parade) {
                counts[channel * LEVELS + bins[channel]].add(1u);
            } else {
                counts[bins.r].add(1u);
                counts[LEVELS + bins.g].add(1u);
                counts[2 * LEVELS + bins.b].add(1u);
            }
        }
    }
    GroupMemoryBarrierWithGroupSync();

    let exposure = 1.0 / log2(1.0 + float(samples));
    for (uint level = lane; level < LEVELS; level += LANES) {
        let hits = float3(counts[level].load(), counts[LEVELS + level].load(), counts[2 * LEVELS + level].load());
        let density = log2(1.0 + hits) * exposure;
        let trace = lerp(density * density, density, 0.72);
        let alpha = max(trace.r, max(trace.g, trace.b));
        let signal = float4(0.82 * trace + 0.06 * alpha, alpha);
        let grid = (level > 0 && level % (LEVELS / 8) == 0)
            || (parade && column == 0 && group.x > 0);
        let guide = grid ? float4(0.08, 0.08, 0.08, 0.16) : float4(0.0);
        plot.Store(int2(group.x, LEVELS - 1 - level), signal + guide * (1.0 - alpha));
    }
}
