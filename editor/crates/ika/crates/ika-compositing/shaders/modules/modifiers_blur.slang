import abi;
import color;
import common;
import math;

static const uint MAX_GAUSSIAN_RADIUS = 100u;

uint gaussian_output(float4 value, uint original, bool blur_rgb, bool blur_alpha) {
  let source = color_from_rgba(original);
  let rgb = value.xyz / max(value.w, 0.00001f);
  return color_to_rgba(color(
      blur_rgb ? rgb.r : source.r, blur_rgb ? rgb.g : source.g,
      blur_rgb ? rgb.b : source.b, blur_alpha ? value.w : source.a));
}

#include "gaussian_fft.slang"

uint gaussian_horizontal(StructuredBuffer<uint> input, uint index, uint width, uint radius_u) {
  int x = int(index % width);
  uint y = index / width;
  int radius = int(min(radius_u, MAX_GAUSSIAN_RADIUS));
  float4 sum = float4(0.0f);
  float total = 0.0f;
  for (int d = -radius; d <= radius; ++d) {
    uint sx = uint(clamp(x + d, 0, int(width) - 1));
    Color c = color_from_rgba(input[y * width + sx]);
    float w = gaussian_weight(d, uint(radius));
    sum += float4(c.r * c.a, c.g * c.a, c.b * c.a, c.a) * w;
    total += w;
  }
  return color_to_rgba(
      color(sum.x / total, sum.y / total, sum.z / total, sum.w / total));
}
float4 gaussian_vertical(StructuredBuffer<uint> input, uint index, uint width, uint height,
                       uint radius_u) {
  uint x = index % width;
  int y = int(index / width), radius = int(min(radius_u, MAX_GAUSSIAN_RADIUS));
  float4 sum = float4(0.0f);
  float total = 0.0f;
  for (int d = -radius; d <= radius; ++d) {
    uint sy = uint(clamp(y + d, 0, int(height) - 1));
    Color c = color_from_rgba(input[sy * width + x]);
    float w = gaussian_weight(d, uint(radius));
    sum += float4(c.r, c.g, c.b, c.a) * w;
    total += w;
  }
  return sum / total;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void directional_blur(uint3 id : SV_DispatchThreadID,
                                   StructuredBuffer<uint> input, uniform uint width,
                                   uniform uint height, RWStructuredBuffer<uint> output,
                                   uniform BufferIndex output_count,
                                   uniform uint radius, uniform float angle) {
  uint i = id.x;
  if (i >= output_count)
    return;
  int x = int(i % width), y = int(i / width);
  float dx = sin_f32(angle + PI * 0.5f), dy = sin_f32(angle);
  float4 sum = float4(0.0f);
  for (int d = -int(radius); d <= int(radius); ++d) {
    uint sx = uint(clamp(rust_round(float(x) + dx * float(d)), 0.0f,
                         float(width - 1u))),
         sy = uint(clamp(rust_round(float(y) + dy * float(d)), 0.0f,
                         float(height - 1u)));
    Color p = color_from_rgba(input[sy * width + sx]);
    sum += float4(p.r * p.a, p.g * p.a, p.b * p.a, p.a);
  }
  float inverse = sum.w > 0.0f ? 1.0f / sum.w : 0.0f;
  output[i] =
      color_to_rgba(color(sum.x * inverse, sum.y * inverse, sum.z * inverse,
                          sum.w / float(radius * 2u + 1u)));
}

void morphology_horizontal(uint3 id, StructuredBuffer<uint> input, uint width, RWStructuredBuffer<float> output,
                           BufferIndex output_count, uint radius_u, bool erode) {
  uint i = id.x;
  if (i >= output_count)
    return;
  int x = int(i % width);
  uint y = i / width;
  int radius = int(min(radius_u, 100u));
  float alpha = erode ? 1.0f : 0.0f;
  for (int d = -radius; d <= radius; ++d) {
    float sample = color_from_rgba(
                       input[y * width + uint(clamp(x + d, 0, int(width) - 1))])
                       .a;
    alpha = erode ? min(alpha, sample) : max(alpha, sample);
  }
  output[i] = alpha;
}
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void erode_horizontal(uint3 id : SV_DispatchThreadID,
                                   StructuredBuffer<uint> input, uniform uint width,
                                   RWStructuredBuffer<float> output,
                                   uniform BufferIndex output_count,
                                   uniform uint radius) {
  morphology_horizontal(id, input, width, output, output_count, radius, true);
}[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void dilate_horizontal(uint3 id : SV_DispatchThreadID,
                                     StructuredBuffer<uint> input, uniform uint width,
                                     RWStructuredBuffer<float> output,
                                     uniform BufferIndex output_count,
                                     uniform uint radius) {
  morphology_horizontal(id, input, width, output, output_count, radius, false);
}
void morphology_vertical(uint3 id, StructuredBuffer<uint> source, StructuredBuffer<float> horizontal, uint width,
                         uint height, RWStructuredBuffer<uint> output, BufferIndex output_count,
                         uint radius_u, bool erode) {
  uint i = id.x;
  if (i >= output_count)
    return;
  uint x = i % width;
  int y = int(i / width), radius = int(min(radius_u, 100u));
  float alpha = erode ? 1.0f : 0.0f;
  for (int d = -radius; d <= radius; ++d) {
    float sample =
        horizontal[uint(clamp(y + d, 0, int(height) - 1)) * width + x];
    alpha = erode ? min(alpha, sample) : max(alpha, sample);
  }
  Color value = color_from_rgba(source[i]);
  output[i] = color_to_rgba(color(value.r, value.g, value.b, alpha));
}
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void erode_vertical(uint3 id : SV_DispatchThreadID,
                                 StructuredBuffer<uint> source,
                                 StructuredBuffer<float> horizontal, uniform uint width,
                                 uniform uint height, RWStructuredBuffer<uint> output,
                                 uniform BufferIndex output_count,
                                 uniform uint radius) {
  morphology_vertical(id, source, horizontal, width, height, output,
                      output_count, radius, true);
}[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void dilate_vertical(uint3 id : SV_DispatchThreadID,
                                   StructuredBuffer<uint> source,
                                   StructuredBuffer<float> horizontal,
                                   uniform uint width, uniform uint height,
                                   RWStructuredBuffer<uint> output,
                                   uniform BufferIndex output_count,
                                   uniform uint radius) {
  morphology_vertical(id, source, horizontal, width, height, output,
                      output_count, radius, false);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void
gaussian_blur_horizontal(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                         uniform uint width, RWStructuredBuffer<uint> output,
                         uniform BufferIndex output_count, uniform uint radius) {
  uint i = id.x;
  if (i < output_count)
    output[i] = gaussian_horizontal(input, i, width, radius);
}[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void gaussian_blur_vertical(uint3 id : SV_DispatchThreadID,
                                          StructuredBuffer<uint> input,
                                          StructuredBuffer<uint> original,
                                          uniform uint width,
                                          uniform uint height,
                                          RWStructuredBuffer<uint> output,
                                          uniform BufferIndex output_count,
                                          uniform uint radius,
                                          uniform uint blur_rgb,
                                          uniform uint blur_alpha) {
  uint i = id.x;
  if (i >= output_count)
    return;
  output[i] = gaussian_output(
      gaussian_vertical(input, i, width, height, radius), original[i], blur_rgb != 0u, blur_alpha != 0u);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void glow_bloom_horizontal(uint3 id : SV_DispatchThreadID,
                                        StructuredBuffer<uint> input, uniform uint width,
                                        RWStructuredBuffer<Color> output,
                                        uniform BufferIndex output_count,
                                        uniform float threshold,
                                        uniform uint radius_u, uniform uint halation) {
  uint i = id.x;
  if (i >= output_count)
    return;
  uint x = i % width, row = i - x;
  int radius = int(radius_u);
  float4 glow = float4(0.0f);
  float total = 0.0f;
  for (int dx = -radius; dx <= radius; ++dx) {
    uint sx = uint(clamp(int(x) + dx, 0, int(width) - 1));
    Color p = color_from_rgba(input[row + sx]);
    float weight = halation != 0u ? gaussian_weight(dx, radius_u) : 1.0f;
    float bright = halation != 0u ? highlight_weight(p, threshold)
        : ((p.r + p.g + p.b) / 3.0f * p.a >= threshold ? 1.0f : 0.0f);
    glow += float4(color_rgb(p), 1.0f) * (p.a * bright * weight);
    total += weight;
  }
  output[i] = color_from_rgb(glow.xyz / total, glow.w / total);
}[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void glow_bloom_vertical(uint3 id : SV_DispatchThreadID,
                                       StructuredBuffer<uint> input,
                                       StructuredBuffer<Color> horizontal,
                                       uniform uint width, uniform uint height,
                                       RWStructuredBuffer<uint> output,
                                       uniform BufferIndex output_count,
                                       uniform uint radius_u,
                                       uniform float intensity, uniform uint halation,
                                       uniform uint tint) {
  uint i = id.x;
  if (i >= output_count)
    return;
  uint x = i % width, y = i / width;
  int radius = int(radius_u);
  float4 sum = float4(0.0f);
  float total = 0.0f;
  for (int dy = -radius; dy <= radius; ++dy) {
    Color p = horizontal[uint(clamp(int(y) + dy, 0, int(height) - 1)) * width + x];
    float weight = halation != 0u ? gaussian_weight(dy, radius_u) : 1.0f;
    sum += float4(color_rgb(p), p.a) * weight;
    total += weight;
  }
  Color base = color_from_rgba(input[i]);
  if (halation != 0u) {
    // Only expose the darker side of a bright edge, leaving flat highlights neutral.
    float scattered = rec709_luma(color_from_rgb(sum.xyz / total, 1.0f));
    float spill = max(scattered - base.a * rec709_luma(base), 0.0f);
    output[i] = optical_light(base, float3(spill), tint, intensity);
    return;
  }
  Color glow = color_from_rgb(sum.xyz, sum.w);
  float scale = intensity / total;
  float ga = clamp(glow.a * scale, 0.0f, 1.0f),
        alpha = base.a + ga * (1.0f - base.a),
        inverse = alpha > 0.0f ? 1.0f / alpha : 0.0f;
  output[i] =
      color_to_rgba(color((base.r * base.a + glow.r * scale) * inverse,
                          (base.g * base.a + glow.g * scale) * inverse,
                          (base.b * base.a + glow.b * scale) * inverse, alpha));
}

void accumulate(inout float4 value, uint pixel) {
  Color c = color_from_rgba(pixel);
  value += float4(c.r, c.g, c.b, rec709_luma(c) * rec709_luma(c));
}
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void kuwahara_horizontal_statistics(
    uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input, uniform uint width,
    RWStructuredBuffer<float> output, uniform BufferIndex output_count, uniform uint radius) {
  uint i = id.x;
  if (i >= output_count)
    return;
  int x = int(i % width);
  uint row = i / width;
  float4 left = float4(0.0f), right = float4(0.0f);
  for (int d = 0; d <= int(radius); ++d) {
    accumulate(left,
               input[row * width + uint(clamp(x - d, 0, int(width) - 1))]);
    accumulate(right,
               input[row * width + uint(clamp(x + d, 0, int(width) - 1))]);
  }
  uint offset = i * 8u;
  output[offset] = left.x;
  output[offset + 1u] = left.y;
  output[offset + 2u] = left.z;
  output[offset + 3u] = left.w;
  output[offset + 4u] = right.x;
  output[offset + 5u] = right.y;
  output[offset + 6u] = right.z;
  output[offset + 7u] = right.w;
} float region_variance(float4 region, float area) {
  float3 rgb = region.xyz / area;
  float mean = 0.2126f * rgb.x + 0.7152f * rgb.y + 0.0722f * rgb.z;
  return max(region.w / area - mean * mean, 0.0f);
}
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void
kuwahara_vertical(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                  StructuredBuffer<float> statistics, uniform uint width,
                  uniform uint height, RWStructuredBuffer<uint> output,
                  uniform BufferIndex output_count, uniform uint radius,
                  uniform uint generalized) {
  uint i = id.x;
  if (i >= output_count)
    return;
  uint x = i % width;
  int y = int(i / width);
  float4 regions[4] = {float4(0.0f), float4(0.0f), float4(0.0f), float4(0.0f)};
  for (int d = 0; d <= int(radius); ++d) {
    uint top = uint(clamp(y - d, 0, int(height) - 1)),
         bottom = uint(clamp(y + d, 0, int(height) - 1)),
         to = (top * width + x) * 8u, bo = (bottom * width + x) * 8u;
    regions[0] += float4(statistics[to], statistics[to + 1u],
                         statistics[to + 2u], statistics[to + 3u]);
    regions[1] += float4(statistics[to + 4u], statistics[to + 5u],
                         statistics[to + 6u], statistics[to + 7u]);
    regions[2] += float4(statistics[bo], statistics[bo + 1u],
                         statistics[bo + 2u], statistics[bo + 3u]);
    regions[3] += float4(statistics[bo + 4u], statistics[bo + 5u],
                         statistics[bo + 6u], statistics[bo + 7u]);
  }
  float area = float(radius + 1u) * float(radius + 1u),
        alpha = color_from_rgba(input[i]).a;
  float3 rgb = float3(0.0f);
  if (generalized != 0u) {
    float total = 0.0f;
    for (uint r = 0u; r < 4u; ++r) {
      float inverse = 1.0f / (region_variance(regions[r], area) + 0.0001f),
            weight = inverse * inverse;
      rgb += regions[r].xyz / area * weight;
      total += weight;
    }
    rgb /= total;
  } else {
    uint best = 0u;
    float variance = region_variance(regions[0], area);
    for (uint r = 1u; r < 4u; ++r) {
      float candidate = region_variance(regions[r], area);
      if (candidate < variance) {
        best = r;
        variance = candidate;
      }
    }
    rgb = regions[best].xyz / area;
  }
  output[i] = color_to_rgba(color(rgb.x, rgb.y, rgb.z, alpha));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void radial_blur(uint3 id : SV_DispatchThreadID,
                                  StructuredBuffer<uint> input, uniform uint width,
                                  uniform uint height, RWStructuredBuffer<uint> output,
                                  uniform BufferIndex output_count,
                                  uniform RadialBlurParams params) {
  uint i = id.x;
  if (i >= output_count)
    return;
  float x = float(i % width), y = float(i / width),
        cx = params.center.x * float(width - 1u),
        cy = params.center.y * float(height - 1u), dx = x - cx, dy = y - cy;
  uint count = clamp(params.samples, 1u, 128u);
  float4 sum = float4(0.0f);
  for (uint sample = 0u; sample < count; ++sample) {
    float fraction = count == 1u ? 0.5f : float(sample) / float(count - 1u),
          angle = params.angle * (fraction - 0.5f), sine = sin_f32(angle),
          cosine = sin_f32(angle + PI * 0.5f);
    Color c =
        sample_premultiplied(input, width, height, cx + dx * cosine - dy * sine,
                             cy + dx * sine + dy * cosine);
    sum += float4(c.r, c.g, c.b, c.a);
  }
  float alpha = sum.w / float(count), divisor = max(sum.w, 0.00001f);
  output[i] = color_to_rgba(
      color(sum.x / divisor, sum.y / divisor, sum.z / divisor, alpha));
}
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void zoom_blur(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                            uniform uint width, uniform uint height,
                            RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
                            uniform ZoomBlurParams params) {
  uint i = id.x;
  if (i >= output_count)
    return;
  float x = float(i % width), y = float(i / width),
        cx = params.center.x * float(width - 1u),
        cy = params.center.y * float(height - 1u);
  uint count = clamp(params.samples, 1u, 128u);
  float4 sum = float4(0.0f);
  for (uint sample = 0u; sample < count; ++sample) {
    float fraction = count == 1u ? 0.0f : float(sample) / float(count - 1u),
          scale = params.strength * fraction;
    Color c = sample_premultiplied(input, width, height, x + (cx - x) * scale,
                                   y + (cy - y) * scale);
    // Split the streak into equal RGB thirds, sharing boundary samples so
    // each channel keeps the same total weight for any sample count.
    float red = clamp(float(count) - 3.0f * float(sample), 0.0f, 3.0f);
    float blue = clamp(float(count) - 3.0f * float(count - 1u - sample), 0.0f, 3.0f);
    float3 weights = lerp(float3(1.0f), float3(red, 3.0f - red - blue, blue), params.color_split);
    sum += float4(color_rgb(c) * weights, c.a);
  }
  float alpha = sum.w / float(count), divisor = max(sum.w, 0.00001f);
  output[i] = color_to_rgba(
      color(sum.x / divisor, sum.y / divisor, sum.z / divisor, alpha));
}[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void sharpen_blur_horizontal(uint3 id : SV_DispatchThreadID,
                                           StructuredBuffer<uint> input,
                                           uniform uint width,
                                           RWStructuredBuffer<uint> output,
                                           uniform BufferIndex output_count,
                                           uniform uint radius) {
  uint i = id.x;
  if (i < output_count)
    output[i] = gaussian_horizontal(input, i, width, radius);
}
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void sharpen_blur_vertical(uint3 id : SV_DispatchThreadID,
                                        StructuredBuffer<uint> input, uniform uint width,
                                        uniform uint height,
                                        RWStructuredBuffer<uint> output,
                                        uniform BufferIndex output_count,
                                        uniform uint radius) {
  uint i = id.x;
  if (i < output_count)
    output[i] = gaussian_output(
        gaussian_vertical(input, i, width, height, radius), input[i], true, true);
}[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)] void unsharp_mask(uint3 id : SV_DispatchThreadID,
                                StructuredBuffer<uint> original, StructuredBuffer<uint> blurred,
                                RWStructuredBuffer<uint> output,
                                uniform BufferIndex output_count,
                                uniform float amount) {
  uint i = id.x;
  if (i >= output_count)
    return;
  Color a = color_from_rgba(original[i]), b = color_from_rgba(blurred[i]);
  output[i] = color_to_rgba(color(a.r + (a.r - b.r) * amount,
                                  a.g + (a.g - b.g) * amount,
                                  a.b + (a.b - b.b) * amount, a.a));
}
