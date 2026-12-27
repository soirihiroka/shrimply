import abi;
import color;
import common;
import math;
import transitions;
import pixel_effects;

float closest_segment_distance(float2 point, float2 start, float2 end) {
  float2 segment = end - start;
  float len2 = dot(segment, segment);
  float2 nearest = len2 <= F32_EPSILON
      ? start
      : start + segment * clamp(dot(point - start, segment) / len2, 0.0f, 1.0f);
  return length(point - nearest);
}

float polygon_signed_distance(float2 point, StructuredBuffer<Vec2> vertices, uint count) {
  if (count < 3u) return 3.402823466e38f;
  bool inside = false;
  float dist = 3.402823466e38f;
  float2 prev = vec2_value(vertices[count - 1u]);
  for (uint i = 0u; i < count; ++i) {
    float2 cur = vec2_value(vertices[i]);
    dist = min(dist, closest_segment_distance(point, prev, cur));
    if ((prev.y > point.y) != (cur.y > point.y) &&
        point.x < (cur.x - prev.x) * (point.y - prev.y) / (cur.y - prev.y) + prev.x)
      inside = !inside;
    prev = cur;
  }
  return inside ? -dist : dist;
}

float shape_alpha_mask_amount(float2 point, ShapeAlphaMaskParams params, StructuredBuffer<Vec2> vertices) {
  float2 center = vec2_value(params.center), size = vec2_value(params.size);
  float2 half_size = max(size, float2(0.0f)) * 0.5f;
  float amount = 0.0f;
  if (min(half_size.x, half_size.y) > F32_EPSILON) {
    point = rotate_degrees(point - center, -params.rotation_degrees);
    float dist;
    if (params.shape == ShapeAlphaMaskKind::Rectangle) {
      float radius = min(half_size.x, half_size.y) * clamp(params.rounding, 0.0f, 1.0f);
      float2 edge = abs(point) - half_size + radius;
      dist = length(max(edge, float2(0.0f))) + min(max(edge.x, edge.y), 0.0f) - radius;
    } else if (params.shape == ShapeAlphaMaskKind::Ellipse) {
      dist = (length(point / half_size) - 1.0f) * min(half_size.x, half_size.y);
    } else {
      dist = polygon_signed_distance(point, vertices, params.vertex_count);
    }
    float softness = min(max(size.x, 0.0f), max(size.y, 0.0f)) * clamp(params.feather, 0.0f, 1.0f) * 0.5f;
    if (softness <= F32_EPSILON) {
      amount = dist <= 0.0f ? 1.0f : 0.0f;
    } else {
      float v = clamp(0.5f - dist / softness, 0.0f, 1.0f);
      amount = v * v * (3.0f - 2.0f * v);
    }
  }
  return params.invert != 0u ? 1.0f - amount : amount;
}

float2 scaled_pixel_coord(uint x, uint y, float2 src_size, float2 dst_size) {
  return clamp((float2(x, y) + 0.5f) * dst_size / src_size - 0.5f, float2(0.0f), dst_size - 1.0f);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void alpha_mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                StructuredBuffer<uint> mask_pixels,
                uniform AlphaMaskParams params, RWStructuredBuffer<uint> output,
                uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  Color source = color_from_rgba(input[i]);
  if (params.has_mask == 0u) {
    output[i] = color_to_rgba(color_with_alpha(source, 0.0f));
    return;
  }
  uint x = i % params.input_width, y = i / params.input_width;
  uint mx = min(uint((float(x) + 0.5f) * float(params.mask_width) / float(params.input_width)), params.mask_width - 1u);
  uint my = min(uint((float(y) + 0.5f) * float(params.mask_height) / float(params.input_height)), params.mask_height - 1u);
  Color mask = color_from_rgba(mask_pixels[my * params.mask_width + mx]);
  output[i] = color_to_rgba(color_with_alpha(source, source.a * rec709_luma(mask) * mask.a));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void shape_alpha_mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                      StructuredBuffer<uint> base, StructuredBuffer<Vec2> vertices,
                      uniform ShapeAlphaMaskParams params, RWStructuredBuffer<uint> output,
                      uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  float2 local = transform_point2(
      params.canvas_to_local,
      float2(float(i % params.input_width) + 0.5f, float(i / params.input_width) + 0.5f));
  float amount = shape_alpha_mask_amount(
      local / float2(max(params.local_width, 1.0f), max(params.local_height, 1.0f)), params, vertices);
  Color source = color_from_rgba(input[i]);
  if (params.has_base == 0u) {
    output[i] = color_to_rgba(color_with_alpha(source, source.a * amount));
    return;
  }
  Color bg = color_from_rgba(base[i]);
  float alpha = bg.a + (source.a - bg.a) * amount;
  if (alpha <= F32_EPSILON) {
    output[i] = 0u;
    return;
  }
  float keep = 1.0f - amount;
  float3 rgb = (float3(bg.r, bg.g, bg.b) * bg.a * keep +
                float3(source.r, source.g, source.b) * source.a * amount) / alpha;
  output[i] = color_to_rgba(color(rgb.x, rgb.y, rgb.z, alpha));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void chroma_key(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
                uniform ChromaKeyParams params) {
  uint i = id.x;
  if (i >= output_count) return;
  Color value = color_from_rgba(input[i]);
  output[i] = color_to_rgba(chroma_key_color(value, params.key, params.similarity, params.softness, params.spill));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void luma_key(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
              RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
              uniform float threshold, uniform float softness, uniform uint invert) {
  uint i = id.x;
  if (i >= output_count) return;
  Color value = color_from_rgba(input[i]);
  output[i] = color_to_rgba(luma_key_color(value, threshold, softness, invert));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
          StructuredBuffer<uint> pixels,
          uniform MaskParams params, RWStructuredBuffer<uint> output,
          uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  Color source = color_from_rgba(input[i]);
  float amount = 0.0f;
  if (params.has_mask != 0u) {
    float2 canvas = transform_point2(
        params.transform,
        float2(float(i % params.input_width) + 0.5f, float(i / params.input_width) + 0.5f));
    if (canvas.x < 0.0f || canvas.y < 0.0f ||
        canvas.x >= float(params.mask_width) || canvas.y >= float(params.mask_height)) {
      output[i] = color_to_rgba(color_with_alpha(source, params.invert != 0u ? source.a : 0.0f));
      return;
    }
    Color m = color_from_rgba(pixels[uint(canvas.y) * params.mask_width + uint(canvas.x)]);
    amount = params.luminance != 0u ? rec709_luma(m) * m.a : m.a;
  }
  if (params.invert != 0u) amount = 1.0f - amount;
  output[i] = color_to_rgba(color_with_alpha(source, source.a * amount));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void sam2_proxy(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                RWStructuredBuffer<uint> output, uniform Sam2ProxyParams params) {
  uint i = id.x;
  if (i >= params.model_size * params.model_size || params.input_width == 0u || params.input_height == 0u)
    return;
  float2 s = scaled_pixel_coord(
      i % params.model_size, i / params.model_size,
      float2(params.model_size, params.model_size),
      float2(params.input_width, params.input_height));
  Color v = color_from_rgba(sample_bilinear_rgba(input, params.input_width, params.input_height, s.x, s.y));
  output[i] = color_to_rgba(color(v.r * v.a, v.g * v.a, v.b * v.a, 1.0f));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void sam2_apply_mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                     StructuredBuffer<uint> masks, RWStructuredBuffer<uint> output,
                     uniform BufferIndex output_count, uniform Sam2MaskParams params) {
  uint i = id.x;
  if (i >= output_count) return;
  float2 m = scaled_pixel_coord(
      i % params.output_width, i / params.output_width,
      float2(params.output_width, params.output_height),
      float2(params.mask_size, params.mask_size));
  uint x0 = uint(floor_f32(m.x)), y0 = uint(floor_f32(m.y));
  uint x1 = min(x0 + 1u, params.mask_size - 1u), y1 = min(y0 + 1u, params.mask_size - 1u);
  float top = lerp(float(load_signed_byte(masks, y0 * params.mask_size + x0)),
                   float(load_signed_byte(masks, y0 * params.mask_size + x1)), m.x - float(x0));
  float bottom = lerp(float(load_signed_byte(masks, y1 * params.mask_size + x0)),
                      float(load_signed_byte(masks, y1 * params.mask_size + x1)), m.x - float(x0));
  float logit = lerp(top, bottom, m.y - float(y0)) / params.quantization_scale;
  float half_soft = max(params.softness, 0.0f) * 0.5f;
  float selected = half_soft > 0.0f
      ? smoothstep_exact(params.threshold - half_soft, params.threshold + half_soft, logit)
      : (logit > params.threshold ? 1.0f : 0.0f);
  float keep = params.invert != 0u ? 1.0f - selected : selected;
  Color value = color_from_rgba(input[i]);
  output[i] = color_to_rgba(color_with_alpha(value, value.a * keep));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void transparent_fill_apply_mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                                 StructuredBuffer<uint> mask_bits, RWStructuredBuffer<uint> output,
                                 uniform BufferIndex output_count,
                                 uniform TransparentFillMaskParams params) {
  uint i = id.x;
  if (i >= output_count) return;
  uint x = i % params.width, y = i / params.width;
  if (y >= params.height) return;
  output[i] = transparent_fill_pixel(input[i],mask_bits,params.stride,x,y);
}

uint transparent_fill_pixel(uint value, StructuredBuffer<uint> bits,uint stride,uint x,uint y) {
  uint byte = load_byte(bits,y * stride + x / 8u);
  return (byte & (0x80u >> (x % 8u))) != 0u ? 0u : value;
}

// Edge sweeping from 0 to extent as visibility goes 0 to 1, fully past both
// ends so softness never leaves partial alpha at the endpoints.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void visual_transition_mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                            uniform uint width, uniform uint height,
                            RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
                            uniform VisualTransitionMaskParams params) {
  uint i = id.x;
  if (i >= output_count) return;
  float x = float(i % width), y = float(i / width);
  if (params.kind == VisualTransitionMaskKind::TriangularFold) {
    let sample = triangular_fold(x, y, width, height, saturate(params.visibility),
                                 params.angle_degrees, params.softness, params.grain_size);
    Color source = color_from_rgba(input[sample.pixel.y * width + sample.pixel.x]);
    output[i] = color_to_rgba(color(source.r * sample.shade, source.g * sample.shade,
                                    source.b * sample.shade, source.a * sample.coverage));
    return;
  }
  float alpha = transition_alpha(x, y, width, height, params);
  Color value = color_from_rgba(input[i]);
  output[i] = color_to_rgba(color_with_alpha(value, value.a * alpha));
}

float4 vertex(StructuredBuffer<float> vertices, uint index) {
  uint o = index * 3u;
  return float4(vertices[o], vertices[o + 1u], vertices[o + 2u], 0.0f);
}

float4 triangle_hit(float2 point, float4 a, float4 b, float4 c,
                    float2 uv_a, float2 uv_b, float2 uv_c, float visibility) {
  float denom = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
  if (abs(denom) < 0.00001f) return float4(-3.402823466e38f, 0.0f, 0.0f, 1.0f);
  float wa = ((b.y - c.y) * (point.x - c.x) + (c.x - b.x) * (point.y - c.y)) / denom;
  float wb = ((c.y - a.y) * (point.x - c.x) + (a.x - c.x) * (point.y - c.y)) / denom;
  float wc = 1.0f - wa - wb;
  if (wa < -0.0005f || wb < -0.0005f || wc < -0.0005f)
    return float4(-3.402823466e38f, 0.0f, 0.0f, 1.0f);
  float3 normal = cross(b.xyz - a.xyz, c.xyz - a.xyz);
  float light = dot(normal, float3(0.32f, -0.38f, 0.87f)) / max(length(normal), 0.00001f);
  float crease = 1.0f - smoothstep_exact(0.0f, 0.035f, min(wa, min(wb, wc)));
  float folded = 0.84f + abs(light) * 0.16f;
  folded += (1.0f - folded) * crease * 0.7f;
  if (normal.z < 0.0f) folded *= 0.92f;
  float shade = 1.0f - (1.0f - folded) * (1.0f - visibility);
  float2 uv = wa * uv_a + wb * uv_b + wc * uv_c;
  return float4(wa * a.z + wb * b.z + wc * c.z, uv.x, uv.y, clamp(shade, 0.78f, 1.0f));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void origami_transition(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                        uniform uint width, uniform uint height,
                        RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
                        StructuredBuffer<float> vertices, uniform uint grid, uniform float visibility) {
  uint i = id.x;
  if (i >= output_count) return;
  if (visibility >= 0.9999f) { output[i] = input[i]; return; }
  if (visibility <= 0.0f) { output[i] = 0u; return; }
  float2 point = float2(float(i % width) + 0.5f, float(i / width) + 0.5f);
  grid = clamp(grid, 2u, 6u);
  uint stride = grid + 1u;
  float4 best = float4(-3.402823466e38f, 0.0f, 0.0f, 1.0f);
  for (uint row = 0u; row < grid; ++row)
    for (uint col = 0u; col < grid; ++col) {
      uint i00 = row * stride + col, i10 = i00 + 1u, i01 = i00 + stride, i11 = i01 + 1u;
      float u0 = float(col) / float(grid), u1 = float(col + 1u) / float(grid);
      float v0 = float(row) / float(grid), v1 = float(row + 1u) / float(grid);
      float4 v00 = vertex(vertices, i00), v11 = vertex(vertices, i11);
      float4 hit = triangle_hit(point, v00, vertex(vertices, i10), v11,
                                float2(u0, v0), float2(u1, v0), float2(u1, v1), visibility);
      if (hit.x > best.x) best = hit;
      hit = triangle_hit(point, v00, v11, vertex(vertices, i01),
                         float2(u0, v0), float2(u1, v1), float2(u0, v1), visibility);
      if (hit.x > best.x) best = hit;
    }
  if (best.x == -3.402823466e38f) { output[i] = 0u; return; }
  Color source = color_from_rgba(sample_bilinear_rgba(
      input, width, height,
      clamp(best.y, 0.0f, 1.0f) * float(width - 1u),
      clamp(best.z, 0.0f, 1.0f) * float(height - 1u)));
  output[i] = color_to_rgba(color(source.r * best.w, source.g * best.w, source.b * best.w, source.a));
}

// Two-input passes consume full-size straight RGBA. Interpolate premultiplied
// values so transparent pixels never leak their hidden RGB into a trail.
uint blend_frames(uint a, uint b, float weight) {
  if (weight <= 0.0f) return a;
  if (weight >= 1.0f) return b;
  Color mixed = color_lerp(color_premultiply(color_from_rgba(a)),
                           color_premultiply(color_from_rgba(b)), weight);
  return color_to_rgba(color_unpremultiply(mixed));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void frame_echo(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                StructuredBuffer<uint> reference, RWStructuredBuffer<uint> output,
                uniform uint width, uniform uint height, uniform float4 params,
                uniform BufferIndex output_count) {
  if (id.x < output_count && id.x < width * height)
    output[id.x] = blend_frames(input[id.x], reference[id.x], params.x);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void time_displacement(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                       StructuredBuffer<uint> reference, RWStructuredBuffer<uint> output,
                       uniform uint width, uniform uint height, uniform float4 params,
                       uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  float2 extent = float2(width - 1u, height - 1u);
  float2 p = float2(i % width, i / width) - extent * 0.5f;
  float ramp = 0.5f + dot(p, params.xy) / max(dot(extent, abs(params.xy)), F32_EPSILON);
  // Visit older frames in order. Only the two bracketing times contribute.
  output[i] = blend_frames(input[i], reference[i], ramp * params.z - (params.w - 1.0f));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void clip_displacement(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                       StructuredBuffer<uint> reference, RWStructuredBuffer<uint> output,
                       uniform uint width, uniform uint height, uniform float4 params,
                       uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  float2 p = float2(i % width, i / width);
  float2 center = float2(width - 1u, height - 1u) * 0.5f;
  float2 uv = center + (p - center) / params.y;
  Color map = sample_premultiplied(reference, width, height, uv.x, uv.y);
  // Center the signed range on 8-bit gray (128) without losing alpha coverage.
  float2 value = 255.0f * float2(map.r, map.g) - 128.0f * map.a;
  float2 delta = min(value, 0.0f) / 128.0f + max(value, 0.0f) / 127.0f;
  float c = cos(params.z), s = sin(params.z);
  float2 q = p + float2(c * delta.x - s * delta.y, s * delta.x + c * delta.y) * (params.x * float(width));
  output[i] = sample_bilinear_rgba(input, width, height, q.x, q.y);
}

Color neighbor(StructuredBuffer<uint> image, uint width, uint height, int2 p) {
  return color_from_rgba(image[clamp_index(p.y, height) * width + clamp_index(p.x, width)]);
}

// WebGPU canvas passes have only the two images. Estimate a local translation
// on a cross-shaped patch when no precomputed motion field is available.
Color local_history(StructuredBuffer<uint> input, StructuredBuffer<uint> reference,
                    uint width, uint height, int2 p) {
  int2 best = int2(0);
  float cost = 1e30f;
  for (int y = -1; y <= 1; ++y) {
    for (int x = -1; x <= 1; ++x) {
      int2 offset = int2(x, y);
      float score = 0.0001f * float(x * x + y * y);
      for (int j = -2; j <= 2; ++j) {
        int2 q = p + (abs(j) == 2 ? int2(0, j / 2) : int2(j, 0));
        float diff = rec709_luma(neighbor(input, width, height, q))
                   - rec709_luma(neighbor(reference, width, height, q + offset));
        score += diff * diff;
      }
      if (score < cost) {
        cost = score;
        best = offset;
      }
    }
  }
  return neighbor(reference, width, height, p + best);
}

float range_weight(Color a, Color b, float variance) {
  float3 diff = color_rgb(a) - color_rgb(b);
  float alpha = a.a - b.a;
  return (1.0f - smoothstep(0.0f, variance, dot(diff, diff) / 3.0f + alpha * alpha)) * b.a;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void video_denoise(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                   StructuredBuffer<uint> reference, RWStructuredBuffer<uint> output,
                   uniform uint width, uniform uint height, uniform float4 params,
                   uniform BufferIndex output_count) {
  uint i = id.x;
  if (i >= output_count) return;
  int2 p = int2(i % width, i / width);
  Color base = color_from_rgba(input[i]);
  float3 rgb = color_rgb(base);
  float variance = max(params.y * params.y, F32_EPSILON);
  if (params.z > 0.0f) {
    Color history = color_from_rgba(reference[i]);
    if (params.w > 0.0f) history = local_history(input, reference, width, height, p);
    // Reject cuts, moving edges and changes in coverage after alignment.
    rgb = lerp(rgb, color_rgb(history), params.x * range_weight(base, history, variance));
  } else {
    float3 sum = float3(0.0f);
    float total = 0.0f;
    for (int y = -2; y <= 2; ++y) {
      for (int x = -2; x <= 2; ++x) {
        Color tap = neighbor(input, width, height, p + int2(x, y));
        float w = range_weight(base, tap, variance) * gaussian_weight(x, 2u) * gaussian_weight(y, 2u);
        sum += w * color_rgb(tap);
        total += w;
      }
    }
    if (total > 0.0f) rgb = lerp(rgb, sum / total, params.x);
  }
  output[i] = color_to_rgba(color_from_rgb(rgb, base.a));
}
