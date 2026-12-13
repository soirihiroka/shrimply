import abi;
import color;
import video_pixels;

// Each invocation packs one 32-bit word (4 luma bytes, 2 NV12 chroma pairs,
// 2 P010 luma samples, or 1 P010 chroma pair) so writes are coalesced and atomic-free.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void rgba_to_nv12_luma(uint3 id : SV_DispatchThreadID,
                       StructuredBuffer<uint> rgba,
                       uniform uint width, uniform uint height,
                       RWStructuredBuffer<uint> y_plane, uniform uint y_pitch,
                       uniform uint has_rgba) {
  uint words_per_row = y_pitch >> 2u;
  uint total_words = words_per_row * height;
  if (id.x >= total_words)
    return;
  uint y = id.x / words_per_row;
  uint bx = (id.x % words_per_row) * 4u;
  uint word = 0u;
  for (uint k = 0u; k < 4u; ++k) {
    uint x = bx + k;
    if (x < width)
      word |= (to_bt709_ycbcr(load_pixel(rgba, width, x, y, has_rgba)).x & 255u) << (k * 8u);
  }
  y_plane[id.x] = word;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void rgba_to_nv12_chroma(uint3 id : SV_DispatchThreadID,
                         StructuredBuffer<uint> rgba,
                         uniform uint width, uniform uint height,
                         RWStructuredBuffer<uint> uv_plane, uniform uint uv_pitch,
                         uniform uint has_rgba) {
  uint cw = max((width + 1u) / 2u, 1u), ch = max((height + 1u) / 2u, 1u);
  uint words_per_row = uv_pitch >> 2u;
  if (id.x >= words_per_row * ch)
    return;
  uint cy = id.x / words_per_row;
  uint cx = (id.x % words_per_row) * 2u;
  uint word = 0u;
  if (cx < cw) {
    uint3 v0 = to_bt709_ycbcr(average_block(rgba, width, height, cx, cy, has_rgba));
    word |= (v0.y & 255u) | ((v0.z & 255u) << 8u);
  }
  if (cx + 1u < cw) {
    uint3 v1 = to_bt709_ycbcr(average_block(rgba, width, height, cx + 1u, cy, has_rgba));
    word |= ((v1.y & 255u) << 16u) | ((v1.z & 255u) << 24u);
  }
  uv_plane[id.x] = word;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void rgba_to_p010_luma(uint3 id : SV_DispatchThreadID,
                       StructuredBuffer<uint> rgba,
                       uniform uint width, uniform uint height,
                       RWStructuredBuffer<uint> y_plane, uniform uint y_pitch,
                       uniform uint has_rgba) {
  uint words_per_row = y_pitch >> 2u;
  if (id.x >= words_per_row * height)
    return;
  uint y = id.x / words_per_row;
  uint bx = (id.x % words_per_row) * 2u;
  uint word = 0u;
  if (bx < width)
    word |= (to_bt709_ycbcr(load_pixel(rgba, width, bx, y, has_rgba)).x << 8u) & 65535u;
  if (bx + 1u < width)
    word |= ((to_bt709_ycbcr(load_pixel(rgba, width, bx + 1u, y, has_rgba)).x << 8u) & 65535u) << 16u;
  y_plane[id.x] = word;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void rgba_to_p010_chroma(uint3 id : SV_DispatchThreadID,
                         StructuredBuffer<uint> rgba,
                         uniform uint width, uniform uint height,
                         RWStructuredBuffer<uint> uv_plane, uniform uint uv_pitch,
                         uniform uint has_rgba) {
  uint cw = max((width + 1u) / 2u, 1u), ch = max((height + 1u) / 2u, 1u);
  uint words_per_row = uv_pitch >> 2u;
  if (id.x >= words_per_row * ch)
    return;
  uint cy = id.x / words_per_row;
  uint cx = id.x % words_per_row;
  uint word = 0u;
  if (cx < cw) {
    uint3 value = to_bt709_ycbcr(average_block(rgba, width, height, cx, cy, has_rgba));
    word = ((value.y << 8u) & 65535u) | (((value.z << 8u) & 65535u) << 16u);
  }
  uv_plane[id.x] = word;
}
