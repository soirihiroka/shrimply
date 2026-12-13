import abi;
import color;

static const uint ACTIVATION_POSITIVE = 1u, ACTIVATION_NEGATIVE = 2u;

float4 image_load(ImageDescriptor image, int x, int y) {
  return ((float4 *)image.pixels)[uint(clamp(y, 0, int(image.height) - 1)) * image.width +
                                  uint(clamp(x, 0, int(image.width) - 1))];
}

float4 image_sample(ImageDescriptor image, uint x, uint y, uint out_w, uint out_h,
                    float offset_x, float offset_y) {
  float2 s = (float2(x, y) + 0.5f) * float2(image.width, image.height) / float2(out_w, out_h) -
             0.5f + float2(offset_x, offset_y);
  int2 i0 = int2(floor(s));
  float2 f = s - float2(i0);
  return lerp(lerp(image_load(image, i0.x, i0.y), image_load(image, i0.x + 1, i0.y), f.x),
              lerp(image_load(image, i0.x, i0.y + 1), image_load(image, i0.x + 1, i0.y + 1), f.x), f.y);
}

float2 chroma_load(ByteStorage *src, BufferIndex pitch, uint w, uint h, int x, int y) {
  BufferIndex a = BufferIndex(clamp(y, 0, int(h) - 1)) * pitch + BufferIndex(clamp(x, 0, int(w) - 1)) * 2u;
  return float2(load_byte(src, a), load_byte(src, a + 1u)) / 255.0f - 0.5f;
}

float alpha_load(ByteStorage *src, BufferIndex pitch, uint w, uint h, int x, int y) {
  return float(load_byte(src, BufferIndex(clamp(y, 0, int(h) - 1)) * pitch +
                              BufferIndex(clamp(x, 0, int(w) - 1)) * 4u + 3u)) / 255.0f;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void rgba_to_float(uint3 id : SV_DispatchThreadID, uniform ByteStorage *source,
                   uniform BufferIndex pitch, uniform uint width,
                   uniform float4 *output, uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  BufferIndex a = BufferIndex(i / width) * pitch + BufferIndex(i % width) * 4u;
  uint pixel = uint(load_byte(source, a)) | (uint(load_byte(source, a + 1u)) << 8) |
               (uint(load_byte(source, a + 2u)) << 16) | (uint(load_byte(source, a + 3u)) << 24);
  Color c = color_premultiply(color_from_rgba(pixel));
  output[i] = float4(c.r, c.g, c.b, c.a);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void nv12_to_float(uint3 id : SV_DispatchThreadID, uniform ByteStorage *y_plane,
                   uniform ByteStorage *uv_plane, uniform BufferIndex y_pitch,
                   uniform BufferIndex uv_pitch, uniform uint width, uniform uint height,
                   uniform float4 *output, uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  uint x = i % width, y = i / width;
  uint cw = (width + 1u) / 2u, ch = (height + 1u) / 2u;
  float2 s = (float2(x, y) - 0.5f) * 0.5f;
  int2 i0 = int2(floor(s));
  float2 f = s - float2(i0);
  float2 chroma = lerp(
      lerp(chroma_load(uv_plane, uv_pitch, cw, ch, i0.x, i0.y),
           chroma_load(uv_plane, uv_pitch, cw, ch, i0.x + 1, i0.y), f.x),
      lerp(chroma_load(uv_plane, uv_pitch, cw, ch, i0.x, i0.y + 1),
           chroma_load(uv_plane, uv_pitch, cw, ch, i0.x + 1, i0.y + 1), f.x), f.y);
  float yy = max(float(load_byte(y_plane, BufferIndex(y) * y_pitch + x)) / 255.0f - 0.0625f, 0.0f) * 1.1643835f;
  output[i] = float4(
      clamp(yy + 1.7927411f * chroma.y, 0.0f, 1.0f),
      clamp(yy - 0.21324861f * chroma.x - 0.53290933f * chroma.y, 0.0f, 1.0f),
      clamp(yy + 2.1124017f * chroma.x, 0.0f, 1.0f), 1.0f);
}

void convolve_pixel(uint3 id, ConvolutionParams params, ConvolutionTerm *terms,
                    BufferIndex term_count, float4 *output, BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  uint x = i % params.width, y = i / params.width;
  float4 result = float4(params.bias[0], params.bias[1], params.bias[2], params.bias[3]);
  for (BufferIndex t = 0; t < term_count; ++t) {
    ConvolutionTerm term = terms[t];
    float4 v = image_sample(params.images[term.input], x, y, params.width, params.height, term.offset_x, term.offset_y);
    if (term.activation == ACTIVATION_POSITIVE) v = max(v, float4(0.0f));
    else if (term.activation == ACTIVATION_NEGATIVE) v = max(-v, float4(0.0f));
    for (uint row = 0u; row < 4u; ++row)
      result[row] += term.weights[row] * v.x + term.weights[4u + row] * v.y +
                     term.weights[8u + row] * v.z + term.weights[12u + row] * v.w;
  }
  result *= params.result_scale;
  if (!buffer_is_null(params.residual.pixels))
    result += image_sample(params.residual, x, y, params.width, params.height, 0.0f, 0.0f) * params.residual_scale;
  output[i] = result;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void convolution(uint3 id : SV_DispatchThreadID, uniform ConvolutionParams params,
                 uniform ConvolutionTerm *terms, uniform BufferIndex term_count,
                 uniform float4 *output, uniform BufferIndex output_count) {
  convolve_pixel(id, params, terms, term_count, output, output_count);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void depth_to_space_x2(uint3 id : SV_DispatchThreadID, uniform ImageDescriptor convolution,
                       uniform ImageDescriptor residual, uniform uint width,
                       uniform float4 *output, uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  uint height = uint(output_count) / width, x = i % width, y = i / width;
  float v = ((float4 *)convolution.pixels)[(y / 2u) * convolution.width + (x / 2u)][(y % 2u) * 2u + x % 2u];
  output[i] = v + image_sample(residual, x, y, width, height, 0.0f, 0.0f);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void float_to_rgba_opaque(uint3 id : SV_DispatchThreadID, uniform float4 *source,
                          uniform uint *output, uniform BufferIndex output_count) {
  if (id.x < output_count)
    output[id.x] = color_to_rgba(color(source[id.x].x, source[id.x].y, source[id.x].z, 1.0f));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void float_to_rgba_alpha(uint3 id : SV_DispatchThreadID, uniform AlphaParams params,
                         uniform uint *output, uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  float4 v = ((float4 *)params.source)[i];
  ByteStorage *asrc = (ByteStorage *)params.alpha_source;
  BufferIndex apitch = buffer_pitch(params.alpha_pitch);
  float2 s = (float2(i % params.width, i / params.width) + 0.5f) *
             float2(params.alpha_width, params.alpha_height) / float2(params.width, params.height) - 0.5f;
  int2 i0 = int2(floor(s));
  float2 f = s - float2(i0);
  float alpha = lerp(
      lerp(alpha_load(asrc, apitch, params.alpha_width, params.alpha_height, i0.x, i0.y),
           alpha_load(asrc, apitch, params.alpha_width, params.alpha_height, i0.x + 1, i0.y), f.x),
      lerp(alpha_load(asrc, apitch, params.alpha_width, params.alpha_height, i0.x, i0.y + 1),
           alpha_load(asrc, apitch, params.alpha_width, params.alpha_height, i0.x + 1, i0.y + 1), f.x), f.y);
  output[i] = color_to_rgba(color_unpremultiply(
      color(clamp(v.x, 0.0f, alpha), clamp(v.y, 0.0f, alpha), clamp(v.z, 0.0f, alpha), alpha)));
}
