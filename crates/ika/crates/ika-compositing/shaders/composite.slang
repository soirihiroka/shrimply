import ika_types;
import color;
import pixel_effects;
import raster;

[shader("vertex")]
float4 full_screen(uint index : SV_VertexID) : SV_Position {
  let position = fullscreen_triangle_uv(index);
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
  uint left;
  uint top;
  uint source_width;
  uint source_height;
};
[[vk::binding(5, 0)]] ConstantBuffer<AlignedLayer> aligned_layer;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> aligned_output;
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
[[vk::binding(7, 0)]] ConstantBuffer<PixelParameters> pixel_params;
[[vk::binding(8, 0)]] StructuredBuffer<float4> lut_buffer;
[[vk::binding(9, 0)]] ConstantBuffer<ColorGradingSettings> grading_params;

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
float4 apply_color_grading(float4 position : SV_Position) : SV_Target {
  Color src = straight_color(int2(position.xy));
  ColorGradingSettings s = grading_params;
  float3 rgb = color_grade_pre_lut(src, s);
  if (s.lut_size >= 2u && s.lut_intensity > 0.0001f) {
    float3 u = normalize_lut_domain(rgb, s);
    float3 lut_rgb;
    if (s.lut_is_3d != 0u) {
      uint idx0, idx1, idx2, idx3;
      float4 w;
      tetrahedral_lut_coords(u, s.lut_size, idx0, idx1, idx2, idx3, w);
      lut_rgb = lut_buffer[idx0].xyz * w.x +
                lut_buffer[idx1].xyz * w.y +
                lut_buffer[idx2].xyz * w.z +
                lut_buffer[idx3].xyz * w.w;
    } else {
      uint3 i0, i1;
      float3 frac;
      lut_1d_coords(u, s.lut_size, i0, i1, frac);
      lut_rgb = float3(
          lerp(lut_buffer[i0.x].x, lut_buffer[i1.x].x, frac.x),
          lerp(lut_buffer[i0.y].y, lut_buffer[i1.y].y, frac.y),
          lerp(lut_buffer[i0.z].z, lut_buffer[i1.z].z, frac.z));
    }
    rgb = lerp(rgb, lut_rgb, clamp(s.lut_intensity, 0.0f, 1.0f));
  }
  Color graded = color_premultiply(color(clamp(rgb.x, 0.0f, 1.0f),
                                         clamp(rgb.y, 0.0f, 1.0f),
                                         clamp(rgb.z, 0.0f, 1.0f), src.a));
  return float4(graded.r, graded.g, graded.b, graded.a);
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
  let origin = uint2(aligned_layer.left, aligned_layer.top);
  let extent = uint2(aligned_layer.source_width, aligned_layer.source_height);
  bool first = aligned_layer.first != 0u;
  let pixel = first ? id.xy : origin + id.xy;
  if (pixel.x >= aligned_layer.width || pixel.y >= aligned_layer.height)
    return;
  let local = pixel - origin;
  let index = pixel.y * aligned_layer.width + pixel.x;
  if (any(local >= extent)) {
    if (first)
      aligned_output[index] = aligned_layer.background;
    return;
  }
  let source_index = local.y * aligned_layer.source_width + local.x;
  let source = color_from_rgba(packed_rgba.Load(4u * source_index));
  uint bottom = aligned_layer.background;
  if (!first) bottom = aligned_output[index];
  let result = blend_over(source, color_from_rgba(bottom), LayerBlendMode(aligned_layer.mode),
                          source.a * aligned_layer.opacity, true);
  aligned_output[index] = color_to_rgba(result);
}
