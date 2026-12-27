import abi;
import preview;
import color;
import modifiers_matte;

// This pass has a single RGBA source. Keep the NV12 kernels out of the
// browser pipeline so the driver only has to compile RGBA sampling.
void sample_spatial<let SamplerKind : int>(uint3 id, StructuredBuffer<uint> input,
             RWStructuredBuffer<uint> output, Nv12LayerParams params,
             uint height) {
  if (id.x >= params.canvas_width || id.y >= height) return;
  float2 source = transform_point2(params.inverse, float2(id.xy) + 0.5f);
  Color value = color(0.0f, 0.0f, 0.0f, 0.0f);
  if (layer_contains(params, source))
    value = sample_rgba_layer<SamplerKind>(input, input, input, params, source.x, source.y);
  value.a *= params.opacity;
  output[id.y * params.canvas_width + id.x] = color_to_rgba(value);
}

// Specialize the expensive reconstruction kernels separately. Compiling all
// branches into one pipeline can exceed the browser GPU watchdog deadline.
#define SPATIAL_ENTRY(name, method) \
[shader("compute")][numthreads(16, 16, 1)] \
void name(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input, \
          RWStructuredBuffer<uint> output, uniform Nv12LayerParams params, uniform uint height) { \
  sample_spatial<int(VideoSampleMethod::method)>(id, input, output, params, height); \
}

SPATIAL_ENTRY(spatial, Bilinear)
SPATIAL_ENTRY(spatial_easu, Fsr1Easu)
SPATIAL_ENTRY(spatial_nis, NvidiaImageScaling)
SPATIAL_ENTRY(spatial_xbrz, Xbrz)

struct ScaledMask {
  uint width;
  uint height;
  uint stride;
  uint source_width;
  uint source_height;
};

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void transparent_fill_scaled(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                             StructuredBuffer<uint> mask_bits, RWStructuredBuffer<uint> output,
                             uniform uint output_count, uniform ScaledMask params) {
  uint i = id.x;
  if (i >= output_count) return;
  uint x = ((i % params.width) * 2u + 1u) * params.source_width / (2u * params.width);
  uint y = ((i / params.width) * 2u + 1u) * params.source_height / (2u * params.height);
  output[i] = transparent_fill_pixel(input[i],mask_bits,params.stride,x,y);
}
