import abi;
import color;
import video_pixels;

float2 video_texture_chroma(Texture2D<float2> plane, uint2 size, int2 position,
                            bool p010) {
  float2 value = plane.Load(int3(clamp(position, int2(0), int2(size) - 1), 0));
  return p010 ? floor(value * 65535.0f / 256.0f) / 255.0f : value;
}

// Read decoder-owned Core Video textures directly; no CPU pixels or staging planes.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void video_texture_to_rgba(uint3 id : SV_DispatchThreadID,
                          uniform Texture2D<float> y_texture,
                          uniform Texture2D<float2> uv_texture,
                          uniform uint* output, uniform uint width,
                          uniform uint height, uniform int4 coefficients,
                          uniform bool full_range, uniform bool p010, uniform bool flip_y,
                          uniform float2 chroma_offset) {
  uint i = id.x;
  if (i >= width * height) return;
  uint2 pixel = uint2(i % width, i / width);
  if (flip_y) pixel.y = height - 1u - pixel.y;
  uint2 chroma_size = uint2((width + 1u) / 2u, (height + 1u) / 2u);
  float2 position = (float2(pixel) - chroma_offset) * 0.5f;
  int2 low = int2(floor(position));
  float2 amount = frac(position);
  float2 chroma = lerp(
      lerp(video_texture_chroma(uv_texture, chroma_size, low, p010),
           video_texture_chroma(uv_texture, chroma_size, low + int2(1, 0), p010), amount.x),
      lerp(video_texture_chroma(uv_texture, chroma_size, low + int2(0, 1), p010),
           video_texture_chroma(uv_texture, chroma_size, low + 1, p010), amount.x), amount.y);
  float luma = y_texture.Load(int3(pixel, 0));
  if (p010) luma = floor(luma * 65535.0f / 256.0f) / 255.0f;
  output[i] = color_to_rgba(from_ycbcr(luma, chroma, coefficients, full_range));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void rgba_to_video_textures(uint3 id : SV_DispatchThreadID,
                            uniform uint *rgba, uniform uint width,
                            uniform uint height, uniform bool p010,
                            uniform bool flip_y,
                            uniform RWTexture2D<float> y_texture,
                            uniform RWTexture2D<float2> uv_texture) {
  uint2 size = uint2(width, height);
  uint2 pixel = uint2(id.x % width, id.x / width);
  if (pixel.y >= height) return;
  uint2 out_pixel = uint2(pixel.x, flip_y ? height - 1u - pixel.y : pixel.y);
  float normalization = p010 ? 256.0f / 65535.0f : 1.0f / 255.0f;
  y_texture[out_pixel] = float(to_bt709_ycbcr(load_pixel(rgba, width, pixel.x, pixel.y)).x) * normalization;
  if (((pixel.x | pixel.y) & 1u) == 0u) {
    let uv_pixel = pixel / 2u;
    let uv_height = (size.y + 1u) / 2u;
    let uv_output = uint2(uv_pixel.x, flip_y ? uv_height - 1u - uv_pixel.y : uv_pixel.y);
    let chroma = to_bt709_ycbcr(average_block(rgba, width, height, uv_pixel.x, uv_pixel.y));
    uv_texture[uv_output] = float2(chroma.yz) * normalization;
  }
}
