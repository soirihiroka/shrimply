import abi;
import color;
import math;

float2 video_chroma(ByteStorage *plane, BufferIndex pitch, uint width, uint height,
                    int x, int y) {
  BufferIndex offset = BufferIndex(clamp(y, 0, int((height + 1u) / 2u) - 1)) * pitch +
                    BufferIndex(clamp(x, 0, int((width + 1u) / 2u) - 1)) * 2u;
  return float2(load_byte(plane, offset), load_byte(plane, offset + 1u)) / 255.0f;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void nv12_to_rgba(uint3 id : SV_DispatchThreadID,
                  uniform ByteStorage *y_plane, uniform ByteStorage *uv_plane,
                  uniform BufferIndex y_pitch, uniform BufferIndex uv_pitch,
                  uniform uint width, uniform uint height, uniform uint *output,
                  uniform int4 coefficients, uniform bool full_range,
                  uniform float2 chroma_offset) {
  uint i = id.x;
  if (i >= width * height)
    return;
  uint x = i % width, y = i / width;
  float2 position = (float2(x, y) - chroma_offset) * 0.5f;
  int2 low = int2(floor(position));
  float2 amount = position - float2(low);
  float2 chroma = lerp(
      lerp(video_chroma(uv_plane, uv_pitch, width, height, low.x, low.y),
           video_chroma(uv_plane, uv_pitch, width, height, low.x + 1, low.y), amount.x),
      lerp(video_chroma(uv_plane, uv_pitch, width, height, low.x, low.y + 1),
           video_chroma(uv_plane, uv_pitch, width, height, low.x + 1, low.y + 1), amount.x),
      amount.y);
  output[i] = color_to_rgba(from_ycbcr(
      float(load_byte(y_plane, BufferIndex(y) * y_pitch + x)) / 255.0f,
      chroma, coefficients, full_range));
}

// The current compositor produces eight-bit RGBA. Reduce P010 only on the GPU,
// retaining its original limited/full range coding for the shared YUV sampler.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void p010_to_nv12(uint3 id : SV_DispatchThreadID,
                  uniform HalfStorage *input, uniform ByteStorage *output,
                  uniform BufferIndex count, uniform BufferIndex y_count,
                  uniform BufferIndex uv_offset) {
  if (id.x < count)
    store_byte(output, id.x, load_half(input, id.x < y_count ? id.x : uv_offset + id.x - y_count) >> 8u);
}

[shader("compute")][numthreads(16, 16, 1)]
void rgba16_to_rgba8(uint3 id : SV_DispatchThreadID,
                     uniform HalfStorage *input, uniform uint *output,
                     uniform uint width, uniform uint height) {
  if (id.x >= width || id.y >= height)
    return;
  BufferIndex index = BufferIndex(id.y) * width + id.x;
  BufferIndex offset = index * 4u;
  uint red = (load_half(input, offset) + 128u) / 257u;
  uint green = (load_half(input, offset + 1u) + 128u) / 257u;
  uint blue = (load_half(input, offset + 2u) + 128u) / 257u;
  uint alpha = (load_half(input, offset + 3u) + 128u) / 257u;
  output[index] = red | (green << 8u) | (blue << 16u) | (alpha << 24u);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void unpremultiply_rgba(uint3 id : SV_DispatchThreadID,
                        uniform uint *input, uniform uint *output,
                        uniform BufferIndex count) {
  if (id.x < count)
    output[id.x] = color_to_rgba(color_unpremultiply(color_from_rgba(input[id.x])));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void unpremultiply_rgba_f16(uint3 id : SV_DispatchThreadID,
                            uniform uint2 *input, uniform uint *output,
                            uniform BufferIndex count) {
  if (id.x < count) {
    float4 value = unpack_rgba_f16(input[id.x]);
    output[id.x] = color_to_rgba(color_unpremultiply(color(value.x, value.y, value.z, value.w)));
  }
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void mesh_flow_warp(uint3 id : SV_DispatchThreadID,
                    uniform uint *input, uniform float2 *offsets,
                    uniform uint *output, uniform uint width,
                    uniform uint height, uniform uint grid_width,
                    uniform uint grid_height, uniform float offset_scale) {
  uint index = id.x;
  if (index >= width * height)
    return;
  float2 position = float2(index % width, index / width);
  float2 grid = position * float2(grid_width - 1, grid_height - 1) /
                float2(max(width - 1, 1), max(height - 1, 1));
  uint2 low = uint2(floor(grid));
  uint2 high = min(low + 1, uint2(grid_width - 1, grid_height - 1));
  float2 amount = grid - float2(low);
  float2 top = lerp(offsets[low.y * grid_width + low.x],
                    offsets[low.y * grid_width + high.x], amount.x);
  float2 bottom = lerp(offsets[high.y * grid_width + low.x],
                       offsets[high.y * grid_width + high.x], amount.x);
  float2 source = position + lerp(top, bottom, amount.y) * offset_scale;
  output[index] = source.x < 0 || source.y < 0 ||
                  source.x > width - 1 || source.y > height - 1
                      ? 0 : sample_bilinear_rgba(input, width, height, source.x, source.y);
}

// Pyramidal patch matching keeps both endpoint images and displacement fields on the GPU.
static const int FLOW_PATCH_RADIUS = 2;
static const int FLOW_SEARCH_RADIUS = 3;

float4 flow_pixel(uint *pixels, uint width, uint height, int2 position) {
  int2 p = clamp(position, int2(0), int2(width - 1, height - 1));
  Color value = color_premultiply(color_from_rgba(pixels[p.y * width + p.x]));
  return float4(value.r, value.g, value.b, value.a);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void flow_downsample(uint3 id : SV_DispatchThreadID,
                     uniform uint *input, uniform uint *output,
                     uniform uint width, uniform uint height,
                     uniform uint output_width, uniform uint output_height) {
  if (id.x >= output_width * output_height) return;
  int2 p = int2(id.x % output_width, id.x / output_width) * 2;
  float4 value = (flow_pixel(input, width, height, p) + flow_pixel(input, width, height, p + int2(1, 0)) +
                 flow_pixel(input, width, height, p + int2(0, 1)) + flow_pixel(input, width, height, p + 1)) * 0.25;
  output[id.x] = color_to_rgba(color_unpremultiply(color(value.x, value.y, value.z, value.w)));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void estimate_flow(uint3 id : SV_DispatchThreadID,
                    uniform uint *source, uniform uint *target,
                    uniform float2 *previous, uniform float2 *output,
                    uniform uint width, uniform uint height,
                    uniform uint grid_width, uniform uint grid_height,
                    uniform uint previous_width, uniform uint previous_height,
                    uniform bool has_previous) {
  uint i = id.x;
  if (i >= grid_width * grid_height) return;
  float2 uv = float2(i % grid_width, i / grid_width) / float2(grid_width - 1, grid_height - 1);
  int2 position = int2(round(uv * float2(width - 1, height - 1)));
  // Corner-only grids on coarse levels otherwise compare mostly clamped border
  // pixels, and their bad matches propagate into every finer level.
  int margin = FLOW_PATCH_RADIUS + FLOW_SEARCH_RADIUS;
  int2 extent = int2(width - 1, height - 1);
  int2 low_position = min(int2(margin), extent / 2);
  position = clamp(position, low_position, max(extent - margin, low_position));
  float2 estimate = 0;
  if (has_previous) {
    float2 grid = uv * float2(previous_width - 1, previous_height - 1);
    uint2 low = uint2(floor(grid));
    uint2 high = min(low + 1, uint2(previous_width - 1, previous_height - 1));
    float2 amount = frac(grid);
    estimate = 2.0 * lerp(lerp(previous[low.y * previous_width + low.x], previous[low.y * previous_width + high.x], amount.x),
                          lerp(previous[high.y * previous_width + low.x], previous[high.y * previous_width + high.x], amount.x), amount.y);
  }
  int2 center = int2(round(estimate));
  float best_cost = 1e30;
  int2 best = center;
  for (int dy = -FLOW_SEARCH_RADIUS; dy <= FLOW_SEARCH_RADIUS; ++dy) {
    for (int dx = -FLOW_SEARCH_RADIUS; dx <= FLOW_SEARCH_RADIUS; ++dx) {
      int2 offset = center + int2(dx, dy);
      float cost = 0.000001 * dot(float2(offset), float2(offset));
      for (int y = -FLOW_PATCH_RADIUS; y <= FLOW_PATCH_RADIUS; ++y) {
        for (int x = -FLOW_PATCH_RADIUS; x <= FLOW_PATCH_RADIUS; ++x) {
          int2 p = position + int2(x, y);
          float4 difference = flow_pixel(source, width, height, p) - flow_pixel(target, width, height, p + offset);
          cost += dot(difference, difference);
        }
      }
      if (cost < best_cost) { best_cost = cost; best = offset; }
    }
  }
  output[i] = float2(best);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void packed_rgba_to_float(uint3 id : SV_DispatchThreadID, uniform uint* input, uniform float4* output, uniform BufferIndex count) {
  if (id.x >= count) return;
  Color value = color_from_rgba(input[id.x]);
  output[id.x] = float4(value.r, value.g, value.b, value.a);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void float_mip(uint3 id : SV_DispatchThreadID, uniform float4* input, uniform float4* output,
               uniform uint width, uniform uint height, uniform uint output_width, uniform uint output_height) {
  if (id.x >= output_width * output_height) return;
  uint2 p = uint2(id.x % output_width, id.x / output_width) * 2;
  uint2 q = min(p + 1, uint2(width - 1, height - 1));
  output[id.x] = (input[p.y * width + p.x] + input[p.y * width + q.x] +
                  input[q.y * width + p.x] + input[q.y * width + q.x]) * 0.25;
}
