import abi;
import color;
import math;

float2 video_chroma(StructuredBuffer<uint> plane, BufferIndex pitch, uint width, uint height, int x, int y) {
  BufferIndex offset = BufferIndex(clamp(y, 0, int((height + 1u) / 2u) - 1)) * pitch +
                       BufferIndex(clamp(x, 0, int((width + 1u) / 2u) - 1)) * 2u;
  return float2(load_byte(plane, offset), load_byte(plane, offset + 1u)) / 255.0f;
}

float2 sample_grid_bilinear(StructuredBuffer<float2> grid, uint gw, uint gh, float2 uv) {
  float2 pos = uv * float2(gw - 1, gh - 1);
  uint2 low = uint2(floor(pos));
  uint2 high = min(low + 1, uint2(gw - 1, gh - 1));
  float2 f = pos - float2(low);
  return lerp(lerp(grid[low.y * gw + low.x], grid[low.y * gw + high.x], f.x),
              lerp(grid[high.y * gw + low.x], grid[high.y * gw + high.x], f.x), f.y);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void nv12_to_rgba(uint3 id : SV_DispatchThreadID,
                  StructuredBuffer<uint> y_plane, StructuredBuffer<uint> uv_plane,
                  uniform BufferIndex y_pitch, uniform BufferIndex uv_pitch,
                  uniform uint width, uniform uint height, RWStructuredBuffer<uint> output,
                  uniform int4 coefficients, uniform uint full_range,
                  uniform float2 chroma_offset) {
  uint i = id.x;
  if (i >= width * height) return;
  uint x = i % width, y = i / width;
  float2 pos = (float2(x, y) - chroma_offset) * 0.5f;
  int2 low = int2(floor(pos));
  float2 f = pos - float2(low);
  float2 chroma = lerp(
      lerp(video_chroma(uv_plane, uv_pitch, width, height, low.x, low.y),
           video_chroma(uv_plane, uv_pitch, width, height, low.x + 1, low.y), f.x),
      lerp(video_chroma(uv_plane, uv_pitch, width, height, low.x, low.y + 1),
           video_chroma(uv_plane, uv_pitch, width, height, low.x + 1, low.y + 1), f.x), f.y);
  output[i] = color_to_rgba(from_ycbcr(
      float(load_byte(y_plane, BufferIndex(y) * y_pitch + x)) / 255.0f,
      chroma, coefficients, full_range != 0u));
}

// Pack 4 NV12 bytes per invocation (coalesced 32-bit writes, zero atomics).
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void p010_to_nv12(uint3 id : SV_DispatchThreadID,
                  StructuredBuffer<uint> input, RWStructuredBuffer<uint> output,
                  uniform BufferIndex count, uniform BufferIndex y_count,
                  uniform BufferIndex uv_offset) {
  uint base = id.x * 4u;
  if (base >= count) return;
  uint word = 0u;
  for (uint k = 0u; k < 4u; ++k) {
    uint idx = base + k;
    if (idx < count) {
      uint src = idx < y_count ? idx : uv_offset + idx - y_count;
      word |= ((load_half(input, src) >> 8u) & 255u) << (k * 8u);
    }
  }
  output[id.x] = word;
}

[shader("compute")][numthreads(16, 16, 1)]
void rgba16_to_rgba8(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                     RWStructuredBuffer<uint> output, uniform uint width, uniform uint height) {
  if (id.x >= width || id.y >= height) return;
  BufferIndex index = BufferIndex(id.y) * width + id.x, o = index * 4u;
  uint r = (load_half(input, o) + 128u) / 257u;
  uint g = (load_half(input, o + 1u) + 128u) / 257u;
  uint b = (load_half(input, o + 2u) + 128u) / 257u;
  uint a = (load_half(input, o + 3u) + 128u) / 257u;
  output[index] = r | (g << 8u) | (b << 16u) | (a << 24u);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void unpremultiply_rgba(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                        RWStructuredBuffer<uint> output, uniform BufferIndex count) {
  if (id.x < count)
    output[id.x] = color_to_rgba(color_unpremultiply(color_from_rgba(input[id.x])));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void unpremultiply_rgba_f16(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint2> input,
                            RWStructuredBuffer<uint> output, uniform BufferIndex count) {
  if (id.x < count) {
    float4 v = unpack_rgba_f16(input[id.x]);
    output[id.x] = color_to_rgba(color_unpremultiply(color(v.x, v.y, v.z, v.w)));
  }
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void mesh_flow_warp(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                    StructuredBuffer<float2> offsets, RWStructuredBuffer<uint> output,
                    uniform uint width, uniform uint height,
                    uniform uint grid_width, uniform uint grid_height,
                    uniform float offset_scale) {
  uint i = id.x;
  if (i >= width * height) return;
  float2 pos = float2(i % width, i / width);
  float2 uv = pos / float2(max(width - 1, 1), max(height - 1, 1));
  float2 src = pos + sample_grid_bilinear(offsets, grid_width, grid_height, uv) * offset_scale;
  output[i] = src.x < 0 || src.y < 0 || src.x > width - 1 || src.y > height - 1
      ? 0 : sample_bilinear_rgba(input, width, height, src.x, src.y);
}

static const int FLOW_PATCH_RADIUS = 2;
static const int FLOW_SEARCH_RADIUS = 3;

float4 flow_pixel(StructuredBuffer<uint> pixels, uint width, uint height, int2 position) {
  int2 p = clamp(position, int2(0), int2(width - 1, height - 1));
  Color v = color_premultiply(color_from_rgba(pixels[p.y * width + p.x]));
  return float4(v.r, v.g, v.b, v.a);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void flow_downsample(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                     RWStructuredBuffer<uint> output, uniform uint width, uniform uint height,
                     uniform uint output_width, uniform uint output_height) {
  if (id.x >= output_width * output_height) return;
  int2 p = int2(id.x % output_width, id.x / output_width) * 2;
  float4 v = (flow_pixel(input, width, height, p) + flow_pixel(input, width, height, p + int2(1, 0)) +
              flow_pixel(input, width, height, p + int2(0, 1)) + flow_pixel(input, width, height, p + 1)) * 0.25;
  output[id.x] = color_to_rgba(color_unpremultiply(color(v.x, v.y, v.z, v.w)));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void estimate_flow(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> source,
                   StructuredBuffer<uint> target, StructuredBuffer<float2> previous,
                   RWStructuredBuffer<float2> output,
                   uniform uint width, uniform uint height,
                   uniform uint grid_width, uniform uint grid_height,
                   uniform uint previous_width, uniform uint previous_height,
                   uniform uint has_previous) {
  uint i = id.x;
  if (i >= grid_width * grid_height) return;
  float2 uv = float2(i % grid_width, i / grid_width) / float2(grid_width - 1, grid_height - 1);
  int margin = FLOW_PATCH_RADIUS + FLOW_SEARCH_RADIUS;
  int2 extent = int2(width - 1, height - 1), low_pos = min(int2(margin), extent / 2);
  int2 position = clamp(int2(round(uv * float2(extent))), low_pos, max(extent - margin, low_pos));
  float2 estimate = has_previous != 0u
      ? 2.0 * sample_grid_bilinear(previous, previous_width, previous_height, uv)
      : float2(0.0);
  int2 center = int2(round(estimate)), best = center;
  float best_cost = 1e30;
  for (int dy = -FLOW_SEARCH_RADIUS; dy <= FLOW_SEARCH_RADIUS; ++dy)
    for (int dx = -FLOW_SEARCH_RADIUS; dx <= FLOW_SEARCH_RADIUS; ++dx) {
      int2 offset = center + int2(dx, dy);
      float cost = 0.000001 * dot(float2(offset), float2(offset));
      for (int y = -FLOW_PATCH_RADIUS; y <= FLOW_PATCH_RADIUS; ++y)
        for (int x = -FLOW_PATCH_RADIUS; x <= FLOW_PATCH_RADIUS; ++x) {
          int2 p = position + int2(x, y);
          float4 d = flow_pixel(source, width, height, p) - flow_pixel(target, width, height, p + offset);
          cost += dot(d, d);
        }
      if (cost < best_cost) { best_cost = cost; best = offset; }
    }
  output[i] = float2(best);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void packed_rgba_to_float(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                          RWStructuredBuffer<float4> output, uniform BufferIndex count) {
  if (id.x >= count) return;
  Color v = color_from_rgba(input[id.x]);
  output[id.x] = float4(v.r, v.g, v.b, v.a);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void float_mip(uint3 id : SV_DispatchThreadID, StructuredBuffer<float4> input,
               RWStructuredBuffer<float4> output,
               uniform uint width, uniform uint height,
               uniform uint output_width, uniform uint output_height) {
  if (id.x >= output_width * output_height) return;
  uint2 p = uint2(id.x % output_width, id.x / output_width) * 2;
  uint2 q = min(p + 1, uint2(width - 1, height - 1));
  output[id.x] = (input[p.y * width + p.x] + input[p.y * width + q.x] +
                  input[q.y * width + p.x] + input[q.y * width + q.x]) * 0.25;
}
