import ika_types;
import color;
import pixel_effects;
import raster;

[shader("vertex")]
float4 full_screen(uint index : SV_VertexID) : SV_Position {
  let position = fullscreen_triangle_uv(index);
  return float4(position * 2.0f - 1.0f, 0.0f, 1.0f);
}

struct BlitVarying {
  float4 position : SV_Position;
  [[vk::location(0)]] float2 uv : TEXCOORD0;
};

Texture2D<float4> foreground;
SamplerState linear_filter;
ByteAddressBuffer packed_rgba;

struct BufferParameters {
  uint width;
};
ConstantBuffer<BufferParameters> buffer_params;
RWStructuredBuffer<uint> aligned_output;
enum PixelEffectKind : uint {
  ColorCorrection,
  Invert,
  Posterize,
  Duotone,
  Threshold,
  ChannelMixer,
};
struct PixelParameters {
  PixelEffectKind mode;
  float amount;
  float4 values[3];
};
ConstantBuffer<PixelParameters> pixel_params;

[shader("vertex")]
BlitVarying blit_vertex(uint index : SV_VertexID) {
  let uv = fullscreen_triangle_uv(index);
  return {float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0), uv};
}

[shader("fragment")]
float4 blit_linear(BlitVarying input) : SV_Target0 {
  return foreground.Sample(linear_filter, input.uv);
}

Color straight_color(int2 pixel) {
  let sample = foreground.Load(int3(pixel, 0));
  return color_unpremultiply(color(sample.r, sample.g, sample.b, sample.a));
}

[shader("fragment")]
float4 apply_pixel_effect(float4 position : SV_Position) : SV_Target {
  let sample = foreground.Load(int3(int2(position.xy), 0));
  if (sample.a <= 0.0f) {
    return float4(0.0f);
  }
  Color result = color_unpremultiply(color(sample.r, sample.g, sample.b, sample.a));
  let first = pixel_params.values[0];
  let second = pixel_params.values[1];
  let third = pixel_params.values[2];
  switch (pixel_params.mode) {
  case PixelEffectKind::ColorCorrection: {
    ColorCorrectionParams grade = {first.x, first.y, first.z, first.w,
                                   second.x, second.y, second.z, second.w, third.x};
    result = color_corrected(result, grade);
    break;
  }
  case PixelEffectKind::Invert: result = invert_color(result, pixel_params.amount); break;
  case PixelEffectKind::Posterize: result = posterize_color(result, pixel_params.amount); break;
  case PixelEffectKind::Duotone: result = duotone_color(result, color(first.x, first.y, first.z, first.w),
                                                               color(second.x, second.y, second.z, second.w)); break;
  case PixelEffectKind::Threshold: result = threshold_color(result, pixel_params.amount,
      color(first.x, first.y, first.z, first.w), color(second.x, second.y, second.z, second.w)); break;
  case PixelEffectKind::ChannelMixer: {
    Mat3 channels = {first.xyz, second.xyz, third.xyz};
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
  let sample = foreground.Load(int3(int2(id.xy), 0));
  uint packed = 0u;
  if (sample.a >= 1.0f) {
    uint r = uint(clamp(sample.r, 0.0f, 1.0f) * 255.0f + 0.5f);
    uint g = uint(clamp(sample.g, 0.0f, 1.0f) * 255.0f + 0.5f);
    uint b = uint(clamp(sample.b, 0.0f, 1.0f) * 255.0f + 0.5f);
    packed = r | (g << 8u) | (b << 16u) | 0xff000000u;
  } else if (sample.a > 0.0f) {
    float inv_a = 1.0f / sample.a;
    uint r = uint(clamp(sample.r * inv_a, 0.0f, 1.0f) * 255.0f + 0.5f);
    uint g = uint(clamp(sample.g * inv_a, 0.0f, 1.0f) * 255.0f + 0.5f);
    uint b = uint(clamp(sample.b * inv_a, 0.0f, 1.0f) * 255.0f + 0.5f);
    uint a = uint(clamp(sample.a, 0.0f, 1.0f) * 255.0f + 0.5f);
    packed = r | (g << 8u) | (b << 16u) | (a << 24u);
  }
  aligned_output[id.y * width + id.x] = packed;
}

[shader("fragment")]
float4 buffer_rgba(float4 position : SV_Position) : SV_Target {
  let pixel = uint2(position.xy);
  let result = color_premultiply(
      color_from_rgba(packed_rgba.Load(4u * (pixel.y * buffer_params.width + pixel.x))));
  return float4(result.r, result.g, result.b, result.a);
}
