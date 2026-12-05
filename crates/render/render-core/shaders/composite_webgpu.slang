import abi;
import color;

[shader("vertex")]
float4 full_screen(uint index : SV_VertexID) : SV_Position {
  let position = float2(float((index << 1u) & 2u), float(index & 2u));
  return float4(position * 2.0f - 1.0f, 0.0f, 1.0f);
}

[[vk::binding(0, 0)]] Texture2D<float4> foreground;
[[vk::binding(1, 0)]] Texture2D<float4> background;
[[vk::binding(3, 0)]] ByteAddressBuffer packed_rgba;

struct BlendParameters {
  float opacity;
  uint mode;
  uint noise_seed;
  uint canvas_width;
};
[[vk::binding(2, 0)]] ConstantBuffer<BlendParameters> blend;

struct BufferParameters {
  uint width;
};
[[vk::binding(4, 0)]] ConstantBuffer<BufferParameters> buffer_params;

struct AlignedLayer {
  uint width;
  uint height;
  uint pitch;
  uint mode;
  float opacity;
  uint background;
  uint first;
};
[[vk::binding(5, 0)]] ConstantBuffer<AlignedLayer> aligned_layer;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> aligned_output;

[shader("fragment")]
float4 straight_alpha(float4 position : SV_Position) : SV_Target {
  let sample = foreground.Load(int3(int2(position.xy), 0));
  let result = color_unpremultiply(color(sample.r, sample.g, sample.b, sample.a));
  return float4(result.r, result.g, result.b, result.a);
}

[shader("fragment")]
float4 buffer_rgba(float4 position : SV_Position) : SV_Target {
  let pixel = uint2(position.xy);
  let result = color_from_rgba(packed_rgba.Load(4u * (pixel.y * buffer_params.width + pixel.x)));
  return float4(result.r, result.g, result.b, result.a);
}

[shader("fragment")]
float4 composite_layer(float4 position : SV_Position) : SV_Target {
  let pixel = int2(position.xy);
  let front = foreground.Load(int3(pixel, 0));
  let back = background.Load(int3(pixel, 0));
  let source = color(front.r, front.g, front.b, front.a);
  let destination = color(back.r, back.g, back.b, back.a);
  let index = uint(pixel.y) * blend.canvas_width + uint(pixel.x);
  let mode = LayerBlendMode(blend.mode);
  let result = blend_over(source, destination, mode, layer_opacity(source.a, blend.opacity, mode, blend.noise_seed, index), false);
  return float4(result.r, result.g, result.b, result.a);
}

[shader("compute")][numthreads(16, 16, 1)]
void composite_aligned(uint3 id : SV_DispatchThreadID) {
  if (id.x >= aligned_layer.width || id.y >= aligned_layer.height)
    return;
  let index = id.y * aligned_layer.width + id.x;
  let source = color_from_rgba(packed_rgba.Load(4u * (id.y * aligned_layer.pitch + id.x)));
  uint bottom = aligned_layer.background;
  if (aligned_layer.first == 0u) bottom = aligned_output[index];
  let result = blend_over(source, color_from_rgba(bottom), LayerBlendMode(aligned_layer.mode),
                          source.a * aligned_layer.opacity, true);
  aligned_output[index] = color_to_rgba(result);
}
