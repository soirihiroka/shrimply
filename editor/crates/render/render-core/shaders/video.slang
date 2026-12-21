import abi;
import color;
import math;

// P010 holds each 10-bit sample in the high bits of a little-endian word.
// Keep fractional 8-bit code values until after chroma interpolation.
float video_sample(StructuredBuffer<uint> plane, BufferIndex index, uint p010) {
  if (p010 != 0u)
    return float(load_half(plane, index) >> 6u) / 1020.0f;
  return float(load_byte(plane, index)) / 255.0f;
}

float2 video_chroma(StructuredBuffer<uint> plane, BufferIndex pitch, uint width, uint height,
                    int x, int y, uint p010, uint planar) {
  uint rows = (height + 1u) / 2u;
  BufferIndex offset = BufferIndex(clamp(y, 0, int(rows) - 1)) * pitch +
                       BufferIndex(clamp(x, 0, int((width + 1u) / 2u) - 1)) * (planar != 0u ? 1u : 2u);
  BufferIndex v = offset + (planar != 0u ? rows * pitch : 1u);
  return float2(video_sample(plane, offset, p010), video_sample(plane, v, p010));
}

float2 sample_grid_bilinear(StructuredBuffer<float2> grid, uint gw, uint gh, float2 uv) {
  float2 pos = uv * float2(gw - 1, gh - 1);
  uint2 low = uint2(floor(pos));
  uint2 high = min(low + 1, uint2(gw - 1, gh - 1));
  float2 f = pos - float2(low);
  return lerp(lerp(grid[low.y * gw + low.x], grid[low.y * gw + high.x], f.x),
              lerp(grid[high.y * gw + low.x], grid[high.y * gw + high.x], f.x), f.y);
}

// One U Y0 V Y1 word per horizontal pair. Chroma is full height, so
// interpolate only along the row and clamp at the edges of each scanline.
[shader("compute")][numthreads(16, 16, 1)]
void video_uyvy_to_rgba(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                        RWStructuredBuffer<uint> output, uniform uint width, uniform uint height,
                        uniform int4 coefficients, uniform uint full_range, uniform float chroma_x) {
  uint x = id.x, y = id.y;
  if (x >= width || y >= height) return;
  uint pairs = (width + 1u) / 2u;
  uint pair = x / 2u;
  bool odd = (x & 1u) != 0u;
  uint neighbor = odd ? min(pair + 1u, pairs - 1u) : max(pair, 1u) - 1u;
  Color src = color_from_rgba(input[y * pairs + pair]);
  Color adj = color_from_rgba(input[y * pairs + neighbor]);
  float weight = (odd ? 1.0f - chroma_x : chroma_x) * 0.5f;
  float2 uv = lerp(float2(src.r, src.b), float2(adj.r, adj.b), weight);
  output[y * width + x] = color_to_rgba(from_ycbcr(odd ? src.a : src.g, uv, coefficients, full_range != 0u));
}

[shader("compute")][numthreads(16, 16, 1)]
void video_420_to_rgba(uint3 id : SV_DispatchThreadID,
                  StructuredBuffer<uint> y_plane, StructuredBuffer<uint> uv_plane,
                  uniform BufferIndex y_pitch, uniform BufferIndex uv_pitch,
                  uniform uint width, uniform uint height, RWStructuredBuffer<uint> output,
                  uniform int4 coefficients, uniform uint full_range,
                  uniform float2 chroma_offset, uniform uint p010, uniform uint planar) {
  uint x = id.x, y = id.y;
  if (x >= width || y >= height) return;
  uint chroma_pitch = uv_pitch >> p010;
  float2 pos = (float2(x, y) - chroma_offset) * 0.5f;
  int2 low = int2(floor(pos));
  float2 f = pos - float2(low);
  float2 chroma = lerp(
      lerp(video_chroma(uv_plane, chroma_pitch, width, height, low.x, low.y, p010, planar),
           video_chroma(uv_plane, chroma_pitch, width, height, low.x + 1, low.y, p010, planar), f.x),
      lerp(video_chroma(uv_plane, chroma_pitch, width, height, low.x, low.y + 1, p010, planar),
           video_chroma(uv_plane, chroma_pitch, width, height, low.x + 1, low.y + 1, p010, planar), f.x), f.y);
  float luma = video_sample(y_plane, BufferIndex(y) * (y_pitch >> p010) + x, p010);
  if (p010 != 0u && full_range != 0u) {
    luma *= 1020.0f / 1023.0f;
    chroma = (chroma - 128.0f / 255.0f) * (1020.0f / 1023.0f) + 128.0f / 255.0f;
  }
  output[y * width + x] = color_to_rgba(from_ycbcr(luma, chroma, coefficients, full_range != 0u));
}

[shader("compute")][numthreads(16, 16, 1)]
void video_nv12_texture_to_rgba(uint3 id : SV_DispatchThreadID,
                                Texture2D<float4> y_tex, Texture2D<float4> uv_tex,
                                SamplerState uv_sampler, RWStructuredBuffer<uint> output,
                                uniform uint2 crop_origin, uniform uint width, uniform uint height,
                                uniform int4 coefficients, uniform uint full_range,
                                uniform float2 chroma_offset, uniform float2 uv_size,
                                uniform uint p010) {
  uint x = id.x, y = id.y;
  if (x >= width || y >= height) return;
  uint2 src = uint2(x, y) + crop_origin;
  float luma = y_tex.Load(int3(int2(src), 0)).x;
  float2 uv_min = float2(crop_origin) * 0.5f + 0.5f;
  float2 uv_max = max(uv_min, float2(crop_origin + uint2(width, height)) * 0.5f - 0.5f);
  float2 uv_pos = clamp((float2(src) - chroma_offset) * 0.5f + 0.5f, uv_min, uv_max);
  float2 chroma = uv_tex.SampleLevel(uv_sampler, uv_pos / uv_size, 0.0f).xy;
  if (p010 != 0u) {
    // R16Unorm / Rg16Unorm divides 16-bit P010 (10-bit << 6) by 65535; rescale to match
    // video_420_to_rgba fractional 8-bit code values (1020 narrow / 1023 full).
    float scale = 65535.0f / 65280.0f;
    luma *= scale;
    chroma *= scale;
    if (full_range != 0u) {
      luma *= 1020.0f / 1023.0f;
      chroma = (chroma - 128.0f / 255.0f) * (1020.0f / 1023.0f) + 128.0f / 255.0f;
    }
  }
  output[y * width + x] = color_to_rgba(from_ycbcr(luma, chroma, coefficients, full_range != 0u));
}

[shader("compute")][numthreads(16, 16, 1)]
void video_external_rgba(uint3 id : SV_DispatchThreadID,
                         Texture2D<float4> source, SamplerState source_sampler,
                         RWStructuredBuffer<uint> output,
                         uniform uint2 crop_origin, uniform float2 buffer_size,
                         uniform uint width, uniform uint height) {
  uint x = id.x, y = id.y;
  if (x >= width || y >= height) return;
  float2 uv = (float2(crop_origin + uint2(x, y)) + 0.5f) / buffer_size;
  float4 rgb = source.SampleLevel(source_sampler, uv, 0.0f);
  output[y * width + x] = color_to_rgba(color(rgb.r, rgb.g, rgb.b, 1.0f));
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

// Flat regions have no reliable motion vector. Fall back to the same pixel
// in the earlier frame and let video_denoise reject color or alpha changes.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void align_history(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> reference,
                   StructuredBuffer<float2> forward, StructuredBuffer<float2> backward,
                   RWStructuredBuffer<uint> output,
                   uniform uint width, uniform uint height, uniform uint grid_width, uniform uint grid_height) {
  uint i = id.x;
  if (i >= width * height) return;
  float2 extent = float2(width - 1u, height - 1u);
  float2 p = float2(i % width, i / width);
  float2 motion = sample_grid_bilinear(forward, grid_width, grid_height, p / extent);
  float2 q = p + motion;
  if (any(q < 0.0f) || any(q > extent)) {
    output[i] = reference[i];
    return;
  }
  float2 reverse = sample_grid_bilinear(backward, grid_width, grid_height, q / extent);
  float2 error = motion + reverse;
  // Allow a pixel of sub-grid rounding and a small relative flow error.
  output[i] = dot(error, error) > 1.0f + 0.01f * (dot(motion, motion) + dot(reverse, reverse))
      ? reference[i] : sample_bilinear_rgba(reference, width, height, q.x, q.y);
}
