@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var plot: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> flags: u32;

const levels = 256u;
const channels = 3u;
const lanes = 64u;

// Each workgroup owns a plot column. No atomics or clears touch device memory.
var<workgroup> counts: array<atomic<u32>, levels * channels>;

fn srgb(linear: vec3f) -> vec3f {
    return select(12.92 * linear, 1.055 * pow(linear, vec3f(1.0 / 2.4)) - 0.055,
                  linear > vec3f(0.0031308));
}

@compute @workgroup_size(lanes)
fn waveform(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let parade = (flags & 1u) != 0u;
    let dimensions = textureDimensions(image);
    let width = textureDimensions(plot).x;
    let columns = select(width, width / channels, parade);
    let column = group.x % columns;
    let channel = group.x / columns;
    let first = column * dimensions.x / columns;
    let end = min(dimensions.x, max(first + 1u, (column + 1u) * dimensions.x / columns));
    let samples_x = min(3u, end - first);
    let samples_y = min(512u, dimensions.y);
    let samples = samples_x * samples_y;

    for (var bin = lane; bin < levels * channels; bin += lanes) {
        atomicStore(&counts[bin], 0u);
    }
    workgroupBarrier();
    for (var sample = lane; sample < samples; sample += lanes) {
        let x = first + ((sample % samples_x) * 2u + 1u) * (end - first) / (2u * samples_x);
        let y = ((sample / samples_x) * 2u + 1u) * dimensions.y / (2u * samples_y);
        let pixel = textureLoad(image, vec2u(x, y), 0);
        if (pixel.a > 0.0) {
            var rgb = pixel.rgb;
            if ((flags & 4u) != 0u) {
                rgb /= pixel.a;
            }
            rgb = clamp(rgb, vec3f(0.0), vec3f(1.0));
            if ((flags & 2u) != 0u) {
                rgb = srgb(rgb);
            }
            let bins = vec3u(round(rgb * f32(levels - 1u)));
            if (parade) {
                atomicAdd(&counts[channel * levels + bins[channel]], 1u);
            } else {
                atomicAdd(&counts[bins.r], 1u);
                atomicAdd(&counts[levels + bins.g], 1u);
                atomicAdd(&counts[2u * levels + bins.b], 1u);
            }
        }
    }
    workgroupBarrier();

    let exposure = 1.0 / log2(1.0 + f32(samples));
    for (var level = lane; level < levels; level += lanes) {
        let hits = vec3f(f32(atomicLoad(&counts[level])),
                        f32(atomicLoad(&counts[levels + level])),
                        f32(atomicLoad(&counts[2u * levels + level])));
        let trace = log2(vec3f(1.0) + hits) * exposure;
        let grid = (level % (levels / 8u) == 0u) || (level == levels - 1u)
                   || (parade && column == 0u && group.x > 0u);
        let background = select(vec3f(0.025, 0.029, 0.035), vec3f(0.14, 0.15, 0.17), grid);
        textureStore(plot, vec2u(group.x, levels - 1u - level),
                     vec4f(background + (1.0 - background) * trace, 1.0));
    }
}
