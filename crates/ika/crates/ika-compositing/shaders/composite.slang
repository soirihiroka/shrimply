import ika_types;
import color;
import pixel_effects;

[shader("vertex")]
float4 full_screen(uint index : SV_VertexID) : SV_Position {
  let position = float2(float((index << 1u) & 2u), float(index & 2u));
  return float4(position * 2.0f - 1.0f, 0.0f, 1.0f);
}

[[vk::binding(0, 0)]] Texture2D<float4> foreground;
[[vk::binding(3, 0)]] ByteAddressBuffer packed_rgba;

struct BufferParameters {
  uint width;
};
[[vk::binding(4, 0)]] ConstantBuffer<BufferParameters> buffer_params;

struct AlignedLayer {
  uint width;
  uint height;
  uint mode;
  float opacity;
  uint background;
  uint first;
};
[[vk::binding(5, 0)]] ConstantBuffer<AlignedLayer> aligned_layer;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> aligned_output;
struct PixelParameters {
  float4 values[4];
};
[[vk::binding(7, 0)]] ConstantBuffer<PixelParameters> pixel_params;

Color straight_color(int2 pixel) {
  let sample = foreground.Load(int3(pixel, 0));
  return color_unpremultiply(color(sample.r, sample.g, sample.b, sample.a));
}

[shader("fragment")]
float4 apply_pixel_effect(float4 position : SV_Position) : SV_Target {
  Color result = straight_color(int2(position.xy));
  let first = pixel_params.values[0];
  let second = pixel_params.values[1];
  let third = pixel_params.values[2];
  let fourth = pixel_params.values[3];
  switch (uint(first.x)) {
  case 0u: {
    ColorCorrectionParams grade = {second.x, second.y, second.z, second.w,
                                   third.x, third.y, third.z, third.w, fourth.x};
    result = color_corrected(result, grade);
    break;
  }
  case 1u: result = invert_color(result, first.y); break;
  case 2u: result = posterize_color(result, first.y); break;
  case 3u: result = duotone_color(result, color(second.x, second.y, second.z, second.w),
                                         color(third.x, third.y, third.z, third.w)); break;
  case 4u: result = threshold_color(result, first.y, color(second.x, second.y, second.z, second.w),
                                                     color(third.x, third.y, third.z, third.w)); break;
  case 5u: {
    Mat3 channels = {second.xyz, third.xyz, fourth.xyz};
    result = mix_channels(result, channels);
    break;
  }
  }
  result = color_premultiply(result);
  return float4(result.r, result.g, result.b, result.a);
}

[shader("fragment")]
float4 straight_alpha(float4 position : SV_Position) : SV_Target {
  let result = straight_color(int2(position.xy));
  return float4(result.r, result.g, result.b, result.a);
}

[shader("compute")][numthreads(16, 16, 1)]
void pack_straight_rgba(uint3 id : SV_DispatchThreadID) {
  uint width, height;
  foreground.GetDimensions(width, height);
  if (id.x >= width || id.y >= height)
    return;
  aligned_output[id.y * width + id.x] = color_to_rgba(straight_color(int2(id.xy)));
}

[shader("fragment")]
float4 buffer_rgba(float4 position : SV_Position) : SV_Target {
  let pixel = uint2(position.xy);
  let result = color_from_rgba(packed_rgba.Load(4u * (pixel.y * buffer_params.width + pixel.x)));
  return float4(result.r, result.g, result.b, result.a);
}

[shader("compute")][numthreads(16, 16, 1)]
void composite_aligned(uint3 id : SV_DispatchThreadID) {
  if (id.x >= aligned_layer.width || id.y >= aligned_layer.height)
    return;
  let index = id.y * aligned_layer.width + id.x;
  let source = color_from_rgba(packed_rgba.Load(4u * index));
  uint bottom = aligned_layer.background;
  if (aligned_layer.first == 0u) bottom = aligned_output[index];
  let result = blend_over(source, color_from_rgba(bottom), LayerBlendMode(aligned_layer.mode),
                          source.a * aligned_layer.opacity, true);
  aligned_output[index] = color_to_rgba(result);
}
