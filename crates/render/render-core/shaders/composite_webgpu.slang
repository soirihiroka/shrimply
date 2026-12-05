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
  uint height;
  uint rotation;
  uint reserved;
};
[[vk::binding(4, 0)]] ConstantBuffer<BufferParameters> buffer_params;

[shader("fragment")]
float4 straight_alpha(float4 position : SV_Position) : SV_Target {
  let sample = foreground.Load(int3(int2(position.xy), 0));
  let result = color_unpremultiply(color(sample.r, sample.g, sample.b, sample.a));
  return float4(result.r, result.g, result.b, result.a);
}

[shader("fragment")]
float4 buffer_rgba(float4 position : SV_Position) : SV_Target {
  uint2 pixel = uint2(position.xy);
  switch (buffer_params.rotation) {
  case 90u: pixel = uint2(pixel.y, buffer_params.height - 1u - pixel.x); break;
  case 180u: pixel = uint2(buffer_params.width - 1u - pixel.x, buffer_params.height - 1u - pixel.y); break;
  case 270u: pixel = uint2(buffer_params.width - 1u - pixel.y, pixel.x); break;
  default: break;
  }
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
