import abi;
import color;
import common;
import math;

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
  float3 src_rgb = float3(value.r, value.g, value.b);
  float3 key_rgb = float3(params.key.r, params.key.g, params.key.b);
  float keep = smoothstep_exact(
      params.similarity, params.similarity + max(params.softness, 0.00001f),
      length(src_rgb - key_rgb) / 1.7320508f);
  float key_max = max(key_rgb.x, max(key_rgb.y, key_rgb.z));
  float key_min = min(key_rgb.x, min(key_rgb.y, key_rgb.z));
  float3 key = (key_rgb - key_min) / max(key_max - key_min, 0.00001f);
  float proj = dot(src_rgb, key) / max(dot(key, key), 0.00001f);
  float removal = max(proj, 0.0f) * clamp(params.spill, 0.0f, 1.0f) * (1.0f - keep);
  float3 rgb = max(src_rgb - key * removal, float3(0.0f));
  output[i] = color_to_rgba(color(rgb.x, rgb.y, rgb.z, value.a * keep));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void luma_key(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
              RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
              uniform float threshold, uniform float softness, uniform uint invert) {
  uint i = id.x;
  if (i >= output_count) return;
  Color value = color_from_rgba(input[i]);
  float half_soft = max(softness, 0.00001f) * 0.5f;
  float keep = smoothstep_exact(threshold - half_soft, threshold + half_soft, rec709_luma(value));
  if (invert != 0u) keep = 1.0f - keep;
  output[i] = color_to_rgba(color_with_alpha(value, value.a * keep));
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
  uint byte = load_byte(mask_bits, y * params.stride + x / 8u);
  output[i] = (byte & (0x80u >> (x % 8u))) != 0u ? 0u : input[i];
}

// Edge sweeping from 0 to extent as visibility goes 0 to 1, fully past both
// ends so softness never leaves partial alpha at the endpoints.
float reveal_alpha(float position, float extent, float visibility, float softness) {
  float edge = visibility * (extent + softness * 2.0f) - softness;
  return 1.0f - smoothstep_exact(edge - softness, edge + softness + 0.00001f, position);
}

float sweep_position(float2 p, float2 size, float angle_degrees) {
  float rad = angle_degrees * (PI / 180.0f);
  float2 dir = float2(sin_f32(rad + PI * 0.5f), sin_f32(rad));
  return dot(p / size - 0.5f, dir) / max(abs(dir.x) + abs(dir.y), 0.00001f) + 0.5f;
}

float wipe_alpha(float x, float y, uint width, uint height, float visibility,
                 float angle_degrees, float softness) {
  float pos = sweep_position(float2(x, y), float2(max(width, 1u), max(height, 1u)), angle_degrees);
  return reveal_alpha(pos, 1.0f, visibility, clamp(softness, 0.0f, 0.5f));
}

float iris_alpha(float x, float y, uint width_u, uint height_u, float visibility,
                 float center_x, float center_y, float softness, bool from_inside) {
  float2 size = float2(max(width_u, 1u), max(height_u, 1u));
  float2 center = clamp(float2(center_x, center_y), float2(0.0f), size);
  float maximum = max(length(max(center, size - center)), 0.00001f);
  float dist = length(float2(x, y) - center) / maximum;
  if (!from_inside) dist = 1.0f - dist;
  return reveal_alpha(dist, 1.0f, visibility, clamp(softness, 0.0f, 0.5f));
}

float dissolve_alpha(uint x, uint y, float visibility, uint grain_size) {
  uint grain = max(grain_size, 1u);
  uint hash = (x / grain) * 0x8da6b343u ^ (y / grain) * 0xd8163841u ^ 19u;
  hash ^= hash >> 13;
  hash *= 0x85ebca6bu;
  hash ^= hash >> 16;
  return float(hash & 0x00ffffffu) / float(0x00ffffffu) <= visibility ? 1.0f : 0.0f;
}

float clock_wipe_alpha(float x, float y, float visibility, float start_degrees,
                       float softness, float center_x, float center_y, bool clockwise) {
  float tau = PI * 2.0f;
  float angle = fmod(atan2_f32(y - center_y, x - center_x) - start_degrees * (PI / 180.0f), tau);
  if (angle < 0.0f) angle += tau;
  if (!clockwise && angle > 0.0f) angle = tau - angle;
  return reveal_alpha(angle / tau, 1.0f, visibility, clamp(softness, 0.0f, 0.25f));
}

float circles_alpha(float2 point, float2 size, float visibility, VisualTransitionMaskParams params) {
  if (visibility <= 0.0f || visibility >= 1.0f) return visibility;
  float spacing = float(params.grain_size);
  float2 origin = vec2_value(params.center);
  float2 position = (point - origin) / spacing;
  float2 middle = (size * 0.5f - origin) / spacing;
  float2 projection = float2(0.0f, 0.0f);
  float stagger = 0.0f;
  float2 direction = vec2_value(params.circle_direction);
  float strength = length(direction);
  if (strength > 0.0f) {
    float span = dot(size / spacing, abs(direction));
    projection = direction / span;
    // At full strength a circle still spends about one grid cell of the sweep resizing.
    stagger = strength * span / (span + abs(direction.x) + abs(direction.y));
  }
  float row_offset = params.line_variation;
  // The circumradius of a triangle between adjacent rows is the radius needed
  // to cover the grid. It is below one cell, so only the four adjacent centers matter.
  float circum_y = (1.0f - row_offset * (1.0f - row_offset)) * 0.5f;
  float max_r2 = 0.25f + circum_y * circum_y;
  int row = int(floor_f32(position.y));
  for (int r = row; r <= row + 1; r++) {
    float shift = (r & 1) != 0 ? row_offset : 0.0f;
    float column = floor_f32(position.x - shift) + shift;
    for (int c = 0; c < 2; c++) {
      float2 center = float2(column + float(c), float(r));
      float2 delta = position - center;
      float phase = clamp(dot(center - middle, projection) + 0.5f, 0.0f, 1.0f);
      float progress = clamp((visibility - stagger * phase) / (1.0f - stagger), 0.0f, 1.0f);
      float growth = lerp(progress, smoothstep_exact(0.0f, 1.0f, progress), params.circle_growth_feather);
      if (progress > 0.0f && dot(delta, delta) <= max_r2 * growth * growth) return 1.0f;
    }
  }
  return 0.0f;
}

uint triangular_fold_pixel(StructuredBuffer<uint> input, float x, float y, uint width, uint height,
                           float visibility, float angle_degrees, float depth, uint fold_size) {
  float2 size = float2(max(width, 1u), max(height, 1u));
  if (visibility >= 0.9999f) return input[uint(y) * width + uint(x)];
  float cell_size = float(clamp(fold_size, 32u, 512u));
  int2 cell = int2(floor_f32(x / cell_size), floor_f32(y / cell_size));
  float2 origin = float2(cell) * cell_size;
  float2 uv = clamp((float2(x, y) - origin) / cell_size, float2(0.0f), float2(1.0f));
  float sweep = sweep_position(origin + cell_size * 0.5f, size, angle_degrees);
  bool backslash = ((cell.x + cell.y) & 1) == 0;
  float diagonal = backslash ? uv.x - uv.y : uv.x + uv.y - 1.0f;
  float delay = min(clamp(sweep, 0.0f, 1.0f) * 0.55f + hash_unit(cell.x, cell.y, 29u) * 0.14f +
                        (diagonal >= 0.0f ? 0.07f : 0.0f), 0.82f);
  float progress = clamp((visibility - delay) / max(1.0f - delay, 0.00001f), 0.0f, 1.0f);
  if (progress <= 0.0f) return 0u;
  float fold = smoothstep_exact(0.0f, 1.0f, progress);
  float dist = abs(diagonal);
  if (dist > fold) return 0u;
  float adj = (diagonal / max(fold, 0.0001f) - diagonal) * 0.5f;
  float2 src_uv = clamp(float2(uv.x + adj, backslash ? uv.y - adj : uv.y + adj), float2(0.0f), float2(1.0f));
  uint2 src = uint2(clamp(origin + src_uv * cell_size, float2(0.0f), size - 1.0f));
  Color source = color_from_rgba(input[src.y * width + src.x]);
  float fh = max(sin_f32(fold * PI), 0.0f) * clamp(depth, 0.0f, 1.0f);
  float crease = 1.0f - smoothstep_exact(0.0f, 0.045f, dist);
  float moving = smoothstep_exact(max(fold - 0.08f, 0.0f), fold, dist);
  float shade = clamp(1.0f + ((diagonal >= 0.0f ? 0.34f : -0.221f) + crease * 0.22f - moving * 0.42f) * fh,
                      0.28f, 1.55f);
  float coverage = 1.0f - smoothstep_exact(max(fold - 0.025f, 0.0f), fold + 0.00001f, dist);
  return color_to_rgba(color(source.r * shade, source.g * shade, source.b * shade, source.a * coverage));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void visual_transition_mask(uint3 id : SV_DispatchThreadID, StructuredBuffer<uint> input,
                            uniform uint width, uniform uint height,
                            RWStructuredBuffer<uint> output, uniform BufferIndex output_count,
                            uniform VisualTransitionMaskParams params) {
  uint i = id.x;
  if (i >= output_count) return;
  float x = float(i % width), y = float(i / width);
  float visibility = clamp(params.visibility, 0.0f, 1.0f), alpha;
  if (params.kind == VisualTransitionMaskKind::Wipe)
    alpha = wipe_alpha(x, y, width, height, visibility, params.angle_degrees, params.softness);
  else if (params.kind == VisualTransitionMaskKind::Iris)
    alpha = iris_alpha(x, y, width, height, visibility, params.center.x, params.center.y,
                       params.softness, params.grain_size != 0u);
  else if (params.kind == VisualTransitionMaskKind::Dissolve)
    alpha = dissolve_alpha(uint(x), uint(y), visibility, params.grain_size);
  else if (params.kind == VisualTransitionMaskKind::ClockWipe)
    alpha = clock_wipe_alpha(x, y, visibility, params.angle_degrees, params.softness,
                             params.center.x, params.center.y, params.grain_size != 0u);
  else if (params.kind == VisualTransitionMaskKind::Circles)
    alpha = circles_alpha(float2(x + 0.5f, y + 0.5f), float2(float(width), float(height)), visibility, params);
  else if (params.kind == VisualTransitionMaskKind::TriangularFold) {
    output[i] = triangular_fold_pixel(input, x, y, width, height, visibility,
                                      params.angle_degrees, params.softness, params.grain_size);
    return;
  } else
    alpha = streak_wipe_alpha(
        float2(x + 0.5f, y + 0.5f), float2(float(max(width, 1u)), float(max(height, 1u))),
        visibility, params.angle_degrees, float(params.grain_size), params.line_variation, params.softness);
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
