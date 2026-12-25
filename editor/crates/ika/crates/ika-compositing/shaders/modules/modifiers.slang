import abi;
import color;
import common;
import math;
import pixel_effects;

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void invert(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
            uniform BufferIndex out_len, uniform float amount,
            uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(invert_color(color_from_rgba(input[i]), amount));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void posterize(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
               uniform BufferIndex out_len, uniform float levels,
               uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(posterize_color(color_from_rgba(input[i]), levels));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void channel_mixer(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
                   uniform BufferIndex out_len,
                   uniform ChannelMixerParams params,
                   uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(mix_channels(color_from_rgba(input[i]), params.matrix));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void color_correction(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
                      uniform BufferIndex out_len,
                      uniform ColorCorrectionParams params,
                      uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(color_corrected(color_from_rgba(input[i]), params));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void colorize_duotone(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
                      uniform BufferIndex out_len,
                      uniform ColorizeDuotoneParams params,
                      uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(duotone_color(color_from_rgba(input[i]), params.shadow, params.highlight));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void chromatic_aberration(StructuredBuffer<uint> input, uniform uint width, uniform uint height,
                          RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                          uniform ChromaticAberrationParams params,
                          uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  uint x = i % width;
  uint y = i / width;
  uint r_pixel =
      input[clamp_index(int(y) + int(rust_round(params.offsets.y)), height) *
                width +
            clamp_index(int(x) + int(rust_round(params.offsets.x)), width)];
  uint b_pixel =
      input[clamp_index(int(y) + int(rust_round(params.offsets.w)), height) *
                width +
            clamp_index(int(x) + int(rust_round(params.offsets.z)), width)];
  Color r = color_from_rgba(r_pixel);
  Color center = color_from_rgba(input[i]);
  Color b = color_from_rgba(b_pixel);
  out[i] = color_to_rgba(color(r.r, center.g, b.b, center.a));
}

float input_luminance(StructuredBuffer<uint> input, uint width, uint height, int x, int y) {
  return rec709_luma(color_from_rgba(
      input[clamp_index(y, height) * width + clamp_index(x, width)]));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void edge_detection(StructuredBuffer<uint> input, uniform uint width,
                    uniform uint height, RWStructuredBuffer<uint> out,
                    uniform BufferIndex out_len,
                    uniform EdgeDetectionParams params,
                    uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  int x = int(i % width);
  int y = int(i / width);
  float gx = -input_luminance(input, width, height, x - 1, y - 1) -
             2.0f * input_luminance(input, width, height, x - 1, y) -
             input_luminance(input, width, height, x - 1, y + 1) +
             input_luminance(input, width, height, x + 1, y - 1) +
             2.0f * input_luminance(input, width, height, x + 1, y) +
             input_luminance(input, width, height, x + 1, y + 1);
  float gy = -input_luminance(input, width, height, x - 1, y - 1) -
             2.0f * input_luminance(input, width, height, x, y - 1) -
             input_luminance(input, width, height, x + 1, y - 1) +
             input_luminance(input, width, height, x - 1, y + 1) +
             2.0f * input_luminance(input, width, height, x, y + 1) +
             input_luminance(input, width, height, x + 1, y + 1);
  float edge = clamp(sqrt(gx * gx + gy * gy), 0.0f, 1.0f) * params.amount;
  out[i] = color_to_rgba(
      color_with_alpha(color_lerp(params.background, params.edge, edge),
                       color_from_rgba(input[i]).a));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void emboss(StructuredBuffer<uint> input, uniform uint width,
            uniform uint height, RWStructuredBuffer<uint> out,
            uniform BufferIndex out_len, uniform float direction,
            uniform float depth, uniform float amount,
            uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  uint x = i % width;
  uint y = i / width;
  float radians = direction * (PI / 180.0f);
  int dx = int(rust_round(cos(radians)));
  int dy = int(rust_round(sin(radians)));
  Color previous =
      color_from_rgba(input[clamp_index(int(y) - dy, height) * width +
                            clamp_index(int(x) - dx, width)]);
  Color next = color_from_rgba(input[clamp_index(int(y) + dy, height) * width +
                                     clamp_index(int(x) + dx, width)]);
  Color c = color_from_rgba(input[i]);
  float value = 0.5f + ((previous.r + previous.g + previous.b) -
                        (next.r + next.g + next.b)) /
                           3.0f * depth;
  out[i] = color_to_rgba(color(c.r + (value - c.r) * amount,
                               c.g + (value - c.g) * amount,
                               c.b + (value - c.b) * amount, c.a));
}

float grain_hash(uint x) {
  x ^= x >> 16;
  x *= 0x7feb352du;
  x ^= x >> 15;
  x *= 0x846ca68bu;
  x ^= x >> 16;
  return float(x) / float(0xffffffffu);
}

Color film_grain_color(Color c, uint2 pixel, float amount, float size,
                       float colored, float seed) {
  uint block = uint(max(rust_round(size), 1.0f));
  uint base = pixel.x / block + (pixel.y / block) * 65537u + uint(seed);
  float mono = (grain_hash(base) - 0.5f) * amount;
  float mix_amount = clamp(colored, 0.0f, 1.0f);
  float nr = (grain_hash(base + 17u) - 0.5f) * amount;
  float ng = (grain_hash(base + 31u) - 0.5f) * amount;
  float nb = (grain_hash(base + 47u) - 0.5f) * amount;
  return color(c.r + mono * (1.0f - mix_amount) + nr * mix_amount,
               c.g + mono * (1.0f - mix_amount) + ng * mix_amount,
               c.b + mono * (1.0f - mix_amount) + nb * mix_amount, c.a);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void film_grain(StructuredBuffer<uint> input, uniform uint width,
                RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                uniform float amount, uniform float size,
                uniform float colored, uniform float seed,
                uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(film_grain_color(color_from_rgba(input[i]),
                                          uint2(i % width, i / width), amount,
                                          size, colored, seed));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void scanlines_crt(StructuredBuffer<uint> input, uniform uint width,
                   uniform uint height, RWStructuredBuffer<uint> out,
                   uniform BufferIndex out_len,
                   uniform ScanlinesCrtParams params,
                   uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  uint x = i % width;
  uint y = i / width;
  float nx = float(x) / float(max(width, 2u) - 1u) * 2.0f - 1.0f;
  float ny = float(y) / float(max(height, 2u) - 1u) * 2.0f - 1.0f;
  float bend = 1.0f + params.curvature * (nx * nx + ny * ny);
  int sx = int(rust_round((nx * bend + 1.0f) * 0.5f * float(width - 1u)));
  int sy = int(rust_round((ny * bend + 1.0f) * 0.5f * float(height - 1u)));
  if (sx < 0 || sy < 0 || sx >= int(width) || sy >= int(height)) {
    out[i] = 0;
    return;
  }
  Color c = color_from_rgba(input[uint(sy) * width + uint(sx)]);
  float line = frac(float(y) / max(params.spacing, 1.0f)) > 0.5f
                   ? 1.0f - params.intensity
                   : 1.0f;
  uint phase = x % 3u;
  float mr = phase == 0u ? 1.0f : 1.0f - params.mask;
  float mg = phase == 1u ? 1.0f : 1.0f - params.mask;
  float mb = phase == 2u ? 1.0f : 1.0f - params.mask;
  out[i] = color_to_rgba(
      color(c.r * line * mr, c.g * line * mg, c.b * line * mb, c.a));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void threshold(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
               uniform ThresholdParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  out[i] = color_to_rgba(threshold_color(color_from_rgba(input[i]), params.threshold, params.low, params.high));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void vignette(StructuredBuffer<uint> input, uniform uint width,
              uniform uint height, RWStructuredBuffer<uint> out,
              uniform BufferIndex out_len, uniform float amount,
              uniform float midpoint, uniform float softness,
              uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  Color c = color_from_rgba(input[i]);
  out[i] = color_to_rgba(vignette_color(c, uint2(i % width, i / width), width, height, amount, midpoint, softness));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void alpha_outline_horizontal(StructuredBuffer<uint> input, uniform uint width,
                              RWStructuredBuffer<float> out, uniform BufferIndex out_len,
                              uniform uint radius, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  uint x = i % width;
  uint row = i - x;
  uint start = x > radius ? x - radius : 0u;
  uint end = min(x + radius, width - 1u);
  float alpha = 0.0f;
  for (uint sample_x = start; sample_x <= end; sample_x++)
    alpha = max(alpha, color_from_rgba(input[row + sample_x]).a);
  out[i] = alpha;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void alpha_outline_vertical(StructuredBuffer<uint> input, StructuredBuffer<float> horizontal,
                            uniform uint width, uniform uint height, RWStructuredBuffer<uint> out,
                            uniform BufferIndex out_len, uniform uint radius,
                            uniform uint outline_value, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  Color base = color_from_rgba(input[i]);
  uint x = i % width;
  uint y = i / width;
  uint start = y > radius ? y - radius : 0u;
  uint end = min(y + radius, height - 1u);
  float alpha = 0.0f;
  for (uint sample_y = start; sample_y <= end; sample_y++)
    alpha = max(alpha, horizontal[sample_y * width + x]);
  Color outline = color_from_rgba(outline_value);
  float outline_alpha = outline.a * alpha * (1.0f - base.a);
  float output_alpha = base.a + outline_alpha;
  float inverse_alpha = output_alpha > 0.0f ? 1.0f / output_alpha : 0.0f;
  out[i] = color_to_rgba(
      color((base.r * base.a + outline.r * outline_alpha) * inverse_alpha,
            (base.g * base.a + outline.g * outline_alpha) * inverse_alpha,
            (base.b * base.a + outline.b * outline_alpha) * inverse_alpha,
            output_alpha));
}

float bayer(DitheringPattern pattern, uint x, uint y) {
  static const uint bayer_2[4] = {0, 2, 3, 1};
  static const uint bayer_4[16] = {0, 8,  2, 10, 12, 4, 14, 6,
                                   3, 11, 1, 9,  15, 7, 13, 5};
  static const uint bayer_8[64] = {
      0,  32, 8,  40, 2,  34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26,
      12, 44, 4,  36, 14, 46, 6,  38, 60, 28, 52, 20, 62, 30, 54, 22,
      3,  35, 11, 43, 1,  33, 9,  41, 51, 19, 59, 27, 49, 17, 57, 25,
      15, 47, 7,  39, 13, 45, 5,  37, 63, 31, 55, 23, 61, 29, 53, 21};
  if (pattern == DitheringPattern::Bayer2x2)
    return (float(bayer_2[(y & 1u) * 2u + (x & 1u)]) + 0.5f) / 4.0f;
  if (pattern == DitheringPattern::Bayer4x4)
    return (float(bayer_4[(y & 3u) * 4u + (x & 3u)]) + 0.5f) / 16.0f;
  return (float(bayer_8[(y & 7u) * 8u + (x & 7u)]) + 0.5f) / 64.0f;
}

void nearest_palette_colors(float r, float g, float b, StructuredBuffer<uint> palette,
                            uint palette_len, out uint best, out uint second,
                            out float mix_amount) {
  best = palette[0];
  second = best;
  float best_distance = 3.40282347e38f;
  float second_distance = 3.40282347e38f;
  for (uint index = 0; index < palette_len; index++) {
    uint candidate = palette[index];
    Color c = color_from_rgba(candidate);
    float dr = r - c.r;
    float dg = g - c.g;
    float db = b - c.b;
    float distance = dr * dr + dg * dg + db * db;
    if (distance < best_distance) {
      second = best;
      second_distance = best_distance;
      best = candidate;
      best_distance = distance;
    } else if (distance < second_distance) {
      second = candidate;
      second_distance = distance;
    }
  }
  Color first_color = color_from_rgba(best);
  Color second_color = color_from_rgba(second);
  float dr = second_color.r - first_color.r;
  float dg = second_color.g - first_color.g;
  float db = second_color.b - first_color.b;
  float denominator = dr * dr + dg * dg + db * db;
  mix_amount =
      denominator > 0.000001f
          ? clamp(((r - first_color.r) * dr + (g - first_color.g) * dg +
                   (b - first_color.b) * db) /
                      denominator,
                  0.0f, 1.0f)
          : 0.0f;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void dithering(StructuredBuffer<uint> input, StructuredBuffer<uint> palette,
               uniform uint width, RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
               uniform DitheringParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  Color c = color_from_rgba(input[i]);
  uint x = i % width;
  uint y = i / width;
  float pattern_value = bayer(params.pattern, x, y);
  float threshold_value = pattern_value - 0.5f;
  float steps = max(rust_round(params.levels) - 1.0f, 1.0f);
  float amount = clamp(params.amount, 0.0f, 1.0f);
  float target_r =
      rust_round(clamp(c.r + threshold_value / steps, 0.0f, 1.0f) * steps) /
      steps;
  float target_g =
      rust_round(clamp(c.g + threshold_value / steps, 0.0f, 1.0f) * steps) /
      steps;
  float target_b =
      rust_round(clamp(c.b + threshold_value / steps, 0.0f, 1.0f) * steps) /
      steps;
  if (params.color_mode == DitheringColorMode::Color)
    out[i] = color_to_rgba(color(c.r + (target_r - c.r) * amount,
                                 c.g + (target_g - c.g) * amount,
                                 c.b + (target_b - c.b) * amount, c.a));
  else if (params.color_mode == DitheringColorMode::Grayscale) {
    float v =
        rust_round(clamp(rec709_luma(c) + threshold_value / steps, 0.0f, 1.0f) *
                   steps) /
        steps;
    out[i] =
        color_to_rgba(color(c.r + (v - c.r) * amount, c.g + (v - c.g) * amount,
                            c.b + (v - c.b) * amount, c.a));
  } else if (params.palette_len > 0u) {
    uint first, second;
    float palette_mix;
    nearest_palette_colors(c.r, c.g, c.b, palette, params.palette_len,
                           first, second, palette_mix);
    Color target =
        color_from_rgba(pattern_value < palette_mix ? second : first);
    out[i] = color_to_rgba(color(c.r + (target.r - c.r) * amount,
                                 c.g + (target.g - c.g) * amount,
                                 c.b + (target.b - c.b) * amount, c.a));
  } else
    out[i] = input[i];
}

static const uint POINT_OP_CST = 1u;
static const uint POINT_OP_COLOR_GRADING = 2u;
static const uint POINT_OP_LUT = 3u;
static const uint POINT_OP_INVERT = 4u;
static const uint POINT_OP_POSTERIZE = 5u;
static const uint POINT_OP_CHANNEL_MIXER = 6u;
static const uint POINT_OP_COLOR_CORRECTION = 7u;
static const uint POINT_OP_DUOTONE = 8u;
static const uint POINT_OP_THRESHOLD = 9u;
static const uint POINT_OP_CHROMA_KEY = 10u;
static const uint POINT_OP_LUMA_KEY = 11u;
static const uint POINT_OP_VIGNETTE = 12u;
static const uint POINT_OP_FILM_GRAIN = 13u;
static const uint POINT_OP_COLOR_CURVES = 14u;

// Extend the correction at either endpoint into the HDR range.
[ForceInline]
float curve_lookup(StructuredBuffer<uint> words, uint start, uint intervals, float value) {
  float x = saturate(value) * float(intervals);
  uint j = min(uint(x), intervals - 1u);
  return lerp(asfloat(words[start + j]), asfloat(words[start + j + 1u]), x - float(j))
       + (value - saturate(value));
}

[ForceInline]
Color apply_color_curves(Color source, StructuredBuffer<uint> words, uint p) {
  float mix_value = asfloat(words[p]);
  uint channels = words[p + 1u], intervals = words[p + 2u];
  uint row = p + 3u;
  float3 rgb = color_rgb(source);
  if ((channels & 1u) != 0u) {
    rgb = float3(curve_lookup(words, row, intervals, rgb.r),
                 curve_lookup(words, row, intervals, rgb.g),
                 curve_lookup(words, row, intervals, rgb.b));
    row += intervals + 1u;
  }
  for (uint k = 0u; k < 3u; ++k) {
    if ((channels & (2u << k)) != 0u) {
      rgb[k] = curve_lookup(words, row, intervals, rgb[k]);
      row += intervals + 1u;
    }
  }
  if ((channels >> 4u) != 0u) {
    float3 positive = max(rgb, float3(0.0f));
    float3 hsv = rgb_to_hsv(positive);
    // Evaluate all three corrections against the original hue. Protect
    // neutral tones whose hue is unstable near zero saturation.
    float hue = rem_euclid(hsv.x, 1.0f);
    float chroma = smoothstep_exact(0.0f, 0.1f, hsv.y);
    float3 delta = float3(0.0f);
    for (uint k = 0u; k < 3u; ++k) {
      if ((channels & (16u << k)) != 0u) {
        delta[k] = curve_lookup(words, row, intervals, hue) * chroma;
        row += intervals + 1u;
      }
    }
    hsv.x += delta.x * 0.5f;
    hsv.y = saturate(hsv.y * (1.0f + delta.y));
    hsv.z *= 1.0f + delta.z;
    rgb += hsv_to_rgb(hsv) - positive;
  }
  return color_from_rgb(lerp(color_rgb(source), rgb, mix_value), source.a);
}


Color apply_lut_f32(Color source, StructuredBuffer<uint> op_words,
                    StructuredBuffer<float4> lut_data, uint p) {
  uint lut_offset = op_words[p + 0u];
  uint lut_size = op_words[p + 1u];
  uint lut_is_3d = op_words[p + 2u];
  float intensity = clamp(asfloat(op_words[p + 3u]), 0.0f, 1.0f);
  if (lut_size < 2u || intensity <= 1e-4f) {
    return source;
  }
  float3 dmin = float3(asfloat(op_words[p + 4u]), asfloat(op_words[p + 5u]),
                       asfloat(op_words[p + 6u]));
  float3 dinv = float3(asfloat(op_words[p + 7u]), asfloat(op_words[p + 8u]),
                       asfloat(op_words[p + 9u]));
  float3 rgb = color_rgb(source);
  float3 u = clamp((rgb - dmin) * dinv, 0.0f, 1.0f);
  float3 lut_rgb;
  if (lut_is_3d != 0u) {
    uint idx0, idx1, idx2, idx3;
    float4 w;
    tetrahedral_lut_coords(u, lut_size, idx0, idx1, idx2, idx3, w);
    lut_rgb = lut_data[lut_offset + idx0].xyz * w.x +
              lut_data[lut_offset + idx1].xyz * w.y +
              lut_data[lut_offset + idx2].xyz * w.z +
              lut_data[lut_offset + idx3].xyz * w.w;
  } else {
    uint3 i0, i1;
    float3 frac;
    lut_1d_coords(u, lut_size, i0, i1, frac);
    lut_rgb = float3(
        lerp(lut_data[lut_offset + i0.x].x, lut_data[lut_offset + i1.x].x, frac.x),
        lerp(lut_data[lut_offset + i0.y].y, lut_data[lut_offset + i1.y].y, frac.y),
        lerp(lut_data[lut_offset + i0.z].z, lut_data[lut_offset + i1.z].z, frac.z));
  }
  return color_from_rgb(lerp(rgb, lut_rgb, intensity), source.a);
}

// Single-pass zero-copy 32-bit float point-wise modifier chain (CST, ColorGrading, LUT,
// and non-neighbor pixel effects). Keeps unclamped IEEE-754 float4 values in GPU registers
// across consecutive ops so there is zero 8-bit quantization or [0, 1] clipping between stages.
[shader("compute")][numthreads(16, 16, 1)]
void point_pipeline(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
                    StructuredBuffer<uint> op_words,
                    StructuredBuffer<float4> lut_data,
                    uniform uint width, uniform uint height,
                    uniform uint op_word_count,
                    uint3 id : SV_DispatchThreadID) {
  if (id.x >= width || id.y >= height)
    return;
  uint i = id.y * width + id.x;
  Color c = color_from_rgba(input[i]);

  uint pc = 0u;
  while (pc + 1u < op_word_count) {
    uint opcode = op_words[pc];
    uint payload_len = op_words[pc + 1u];
    uint p = pc + 2u;
    pc = p + payload_len;
    if (pc > op_word_count)
      break;

    switch (opcode) {
    case POINT_OP_CST:
      c = apply_cst_f32(c, ColorGradingTransfer(op_words[p + 0u]),
                        ColorGradingGamut(op_words[p + 1u]),
                        ColorGradingTransfer(op_words[p + 2u]),
                        ColorGradingGamut(op_words[p + 3u]));
      break;
    case POINT_OP_COLOR_CURVES:
      c = apply_color_curves(c, op_words, p);
      break;
    case POINT_OP_COLOR_GRADING:
      c = apply_color_grading_f32(c, op_words, p);
      break;
    case POINT_OP_LUT:
      c = apply_lut_f32(c, op_words, lut_data, p);
      break;
    case POINT_OP_INVERT:
      c = invert_color(c, asfloat(op_words[p]));
      break;
    case POINT_OP_POSTERIZE:
      c = posterize_color(c, asfloat(op_words[p]));
      break;
    case POINT_OP_CHANNEL_MIXER: {
      Mat3 m;
      m.x_axis = float3(asfloat(op_words[p + 0u]), asfloat(op_words[p + 1u]), asfloat(op_words[p + 2u]));
      m.y_axis = float3(asfloat(op_words[p + 3u]), asfloat(op_words[p + 4u]), asfloat(op_words[p + 5u]));
      m.z_axis = float3(asfloat(op_words[p + 6u]), asfloat(op_words[p + 7u]), asfloat(op_words[p + 8u]));
      c = mix_channels(c, m);
      break;
    }
    case POINT_OP_COLOR_CORRECTION: {
      ColorCorrectionParams cp;
      cp.brightness = asfloat(op_words[p + 0u]);
      cp.contrast = asfloat(op_words[p + 1u]);
      cp.saturation = asfloat(op_words[p + 2u]);
      cp.hue_turns = asfloat(op_words[p + 3u]);
      cp.exposure = asfloat(op_words[p + 4u]);
      cp.temperature = asfloat(op_words[p + 5u]);
      cp.tint = asfloat(op_words[p + 6u]);
      cp.gamma = asfloat(op_words[p + 7u]);
      cp.value = asfloat(op_words[p + 8u]);
      c = color_corrected(c, cp);
      break;
    }
    case POINT_OP_DUOTONE: {
      Color shadow = color(asfloat(op_words[p + 0u]), asfloat(op_words[p + 1u]),
                           asfloat(op_words[p + 2u]), asfloat(op_words[p + 3u]));
      Color hi = color(asfloat(op_words[p + 4u]), asfloat(op_words[p + 5u]),
                       asfloat(op_words[p + 6u]), asfloat(op_words[p + 7u]));
      c = duotone_color(c, shadow, hi);
      break;
    }
    case POINT_OP_THRESHOLD: {
      float thresh = asfloat(op_words[p + 0u]);
      Color low = color(asfloat(op_words[p + 1u]), asfloat(op_words[p + 2u]),
                        asfloat(op_words[p + 3u]), asfloat(op_words[p + 4u]));
      Color high = color(asfloat(op_words[p + 5u]), asfloat(op_words[p + 6u]),
                         asfloat(op_words[p + 7u]), asfloat(op_words[p + 8u]));
      c = threshold_color(c, thresh, low, high);
      break;
    }
    case POINT_OP_CHROMA_KEY: {
      Color key = color(asfloat(op_words[p + 0u]), asfloat(op_words[p + 1u]),
                        asfloat(op_words[p + 2u]), asfloat(op_words[p + 3u]));
      c = chroma_key_color(c, key, asfloat(op_words[p + 4u]),
                           asfloat(op_words[p + 5u]), asfloat(op_words[p + 6u]));
      break;
    }
    case POINT_OP_LUMA_KEY:
      c = luma_key_color(c, asfloat(op_words[p + 0u]), asfloat(op_words[p + 1u]),
                         op_words[p + 2u]);
      break;
    case POINT_OP_VIGNETTE:
      c = vignette_color(c, id.xy, width, height, asfloat(op_words[p + 0u]),
                         asfloat(op_words[p + 1u]), asfloat(op_words[p + 2u]));
      break;
    case POINT_OP_FILM_GRAIN:
      c = film_grain_color(c, id.xy, asfloat(op_words[p + 0u]),
                           asfloat(op_words[p + 1u]), asfloat(op_words[p + 2u]),
                           asfloat(op_words[p + 3u]));
      break;
    default:
      break;
    }
  }

  out[i] = color_to_rgba(c);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void drop_shadow_horizontal(StructuredBuffer<uint> input, uniform uint width, uniform uint height,
                            RWStructuredBuffer<float> out, uniform BufferIndex out_len,
                            uniform DropShadowParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  int x = int(i % width) - int(rust_round(params.offset.x));
  int y = int(i / width) - int(rust_round(params.offset.y));
  int radius = int(params.radius);
  float alpha = 0.0f;
  for (int dx = -radius; dx <= radius; dx++) {
    int sample_x = x + dx;
    if (sample_x >= 0 && sample_x < int(width) && y >= 0 && y < int(height))
      alpha += color_from_rgba(input[uint(y) * width + uint(sample_x)]).a;
  }
  out[i] = alpha / float(2 * radius + 1);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void drop_shadow_vertical(StructuredBuffer<uint> input, StructuredBuffer<float> horizontal,
                          uniform uint width, uniform uint height, RWStructuredBuffer<uint> out,
                          uniform BufferIndex out_len, uniform DropShadowParams params,
                          uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  uint x = i % width;
  uint y = i / width;
  int radius = int(params.radius);
  float alpha = 0.0f;
  for (int dy = -radius; dy <= radius; dy++) {
    int sample_y = int(y) + dy;
    if (sample_y >= 0 && sample_y < int(height))
      alpha += horizontal[uint(sample_y) * width + x];
  }
  alpha /= float(2 * radius + 1);
  Color base = color_from_rgba(input[i]);
  Color shadow = color_from_rgba(params.color);
  float shadow_alpha = shadow.a * alpha;
  float shadow_weight = shadow_alpha * (1.0f - base.a);
  float output_alpha = base.a + shadow_weight;
  float inverse_alpha = output_alpha > 0.0f ? 1.0f / output_alpha : 0.0f;
  out[i] = color_to_rgba(
      color((base.r * base.a + shadow.r * shadow_weight) * inverse_alpha,
            (base.g * base.a + shadow.g * shadow_weight) * inverse_alpha,
            (base.b * base.a + shadow.b * shadow_weight) * inverse_alpha,
            output_alpha));
}

float halftone_dot(float x, float y, float cell, float angle, float offset_x,
                   float offset_y, float channel, float contrast) {
  float radians = angle * (PI / 180.0f);
  float cell_x = (x * cos(radians) - y * sin(radians) - offset_x) / cell;
  float cell_y = (x * sin(radians) + y * cos(radians) - offset_y) / cell;
  float px = cell_x - floor(cell_x) - 0.5f;
  float py = cell_y - floor(cell_y) - 0.5f;
  float distance = sqrt(px * px + py * py) * 2.0f;
  float value = clamp((channel - 0.5f) * contrast + 0.5f, 0.0f, 1.0f);
  return distance < sqrt(value) ? 1.0f : 0.0f;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void halftone(StructuredBuffer<uint> input, uniform uint width,
              RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
              uniform HalftoneParams params,
              uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len)
    return;
  Color c = color_from_rgba(input[i]);
  float x = float(i % width);
  float y = float(i / width);
  float cell = max(params.size, 1.0f);
  float separation = max(params.channel_offset, 0.0f);
  if (params.mode == 1u) {
    float red = halftone_dot(
        x, y, cell, params.angle - params.channel_angle_offset,
        -separation * 0.5f, -separation * 0.28867513f, c.r, params.contrast);
    float green = halftone_dot(
        x, y, cell, params.angle + params.channel_angle_offset,
        separation * 0.5f, -separation * 0.28867513f, c.g, params.contrast);
    float blue = halftone_dot(x, y, cell, params.angle, 0.0f,
                              separation * 0.57735026f, c.b, params.contrast);
    out[i] = color_to_rgba(color(red, green, blue, c.a));
  } else if (params.mode == 2u) {
    float key = 1.0f - max(c.r, max(c.g, c.b));
    float color_amount = 1.0f - key;
    float cyan =
        color_amount == 0.0f ? 0.0f : (1.0f - c.r - key) / color_amount;
    float magenta =
        color_amount == 0.0f ? 0.0f : (1.0f - c.g - key) / color_amount;
    float yellow =
        color_amount == 0.0f ? 0.0f : (1.0f - c.b - key) / color_amount;
    cyan = halftone_dot(x, y, cell, params.angle - params.channel_angle_offset,
                        -separation * 0.5f, -separation * 0.5f, cyan,
                        params.contrast);
    magenta = halftone_dot(
        x, y, cell, params.angle + params.channel_angle_offset,
        separation * 0.5f, -separation * 0.5f, magenta, params.contrast);
    yellow = halftone_dot(
        x, y, cell, params.angle - params.channel_angle_offset * 1.5f,
        -separation * 0.5f, separation * 0.5f, yellow, params.contrast);
    key = halftone_dot(x, y, cell, params.angle, separation * 0.5f,
                       separation * 0.5f, key, params.contrast);
    out[i] = color_to_rgba(color((1.0f - cyan) * (1.0f - key),
                                 (1.0f - magenta) * (1.0f - key),
                                 (1.0f - yellow) * (1.0f - key), c.a));
  } else {
    float value = halftone_dot(x, y, cell, params.angle, 0.0f, 0.0f,
                               rec709_luma(c), params.contrast);
    out[i] = color_to_rgba(color(value, value, value, c.a));
  }
}

float3 dots_to_linear(float3 rgb) {
  return float3(srgb_to_linear_channel(rgb.r), srgb_to_linear_channel(rgb.g),
                srgb_to_linear_channel(rgb.b));
}


uint2 dots_span(uint index, uint count, uint limit, float cell) {
  uint start =
      index == 0u ? 0u : uint(max(ceil(float(index) * cell - 0.5f), 0.0f));
  uint end = index + 1u == count
                 ? limit
                 : uint(max(ceil(float(index + 1u) * cell - 0.5f), 0.0f));
  start = min(start, limit - 1u);
  end = max(min(end, limit), start + 1u);
  return uint2(start, end);
}

uint dots_pack_unorm16x2(float a, float b) {
  uint lo = uint(clamp(a, 0.0f, 1.0f) * 65535.0f + 0.5f);
  uint hi = uint(clamp(b, 0.0f, 1.0f) * 65535.0f + 0.5f);
  return lo | (hi << 16u);
}

float2 dots_unpack_unorm16x2(uint packed) {
  return float2(float(packed & 0xffffu), float(packed >> 16u)) *
         (1.0f / 65535.0f);
}

[shader("compute")][numthreads(16, 16, 1)]
void dots_horizontal(StructuredBuffer<uint> input,
                     RWStructuredBuffer<uint> scratch, uniform uint width,
                     uniform uint height, uniform uint cols, uniform float cell,
                     uint3 id : SV_DispatchThreadID) {
  uint cx = id.x;
  uint y = id.y;
  if (cx >= cols || y >= height)
    return;
  uint2 span = dots_span(cx, cols, width, cell);
  uint row = y * width;
  float3 sum_rgb = float3(0.0f);
  float sum_a = 0.0f;
  for (uint x = span.x; x < span.y; ++x) {
    Color c = color_from_rgba(input[row + x]);
    sum_rgb += dots_to_linear(color_rgb(c)) * c.a;
    sum_a += c.a;
  }
  float inv = 1.0f / float(span.y - span.x);
  float3 avg_rgb = sum_rgb * inv;
  float avg_a = sum_a * inv;
  uint out_idx = (y * cols + cx) * 2u;
  scratch[out_idx] = dots_pack_unorm16x2(avg_rgb.r, avg_rgb.g);
  scratch[out_idx + 1u] = dots_pack_unorm16x2(avg_rgb.b, avg_a);
}

[shader("compute")][numthreads(16, 16, 1)]
void dots_vertical(RWStructuredBuffer<uint> scratch, uniform uint height,
                   uniform uint cols, uniform uint rows, uniform float cell,
                   uniform uint background, uint3 id : SV_DispatchThreadID) {
  uint cx = id.x;
  uint cy = id.y;
  if (cx >= cols || cy >= rows)
    return;
  uint2 span = dots_span(cy, rows, height, cell);
  float3 sum_rgb = float3(0.0f);
  float sum_a = 0.0f;
  for (uint y = span.x; y < span.y; ++y) {
    uint idx = (y * cols + cx) * 2u;
    float2 rg = dots_unpack_unorm16x2(scratch[idx]);
    float2 ba = dots_unpack_unorm16x2(scratch[idx + 1u]);
    sum_rgb += float3(rg.x, rg.y, ba.x);
    sum_a += ba.y;
  }
  float inv = 1.0f / float(span.y - span.x);
  float3 premul_lin = sum_rgb * inv;
  float cell_a = sum_a * inv;

  Color bg = color_from_rgba(background);
  float3 bg_lin = dots_to_linear(color_rgb(bg));
  float3 c_lin = cell_a > 1e-5f ? clamp(premul_lin / cell_a, float3(0.0f), float3(1.0f)) : bg_lin;
  float3 delta = c_lin - bg_lin;
  float3 max_span = float3(delta.r >= 0.0f ? 1.0f - bg_lin.r : bg_lin.r,
                           delta.g >= 0.0f ? 1.0f - bg_lin.g : bg_lin.g,
                           delta.b >= 0.0f ? 1.0f - bg_lin.b : bg_lin.b);
  float3 frac_rgb = abs(delta) / max(max_span, float3(0.01f));
  float fill = clamp(max(frac_rgb.r, max(frac_rgb.g, frac_rgb.b)), 0.0f, 1.0f);

  float radius = fill > 1e-5f ? 0.5f * cell * sqrt(fill) : 0.0f;
  float3 dot_lin =
      fill > 1e-5f ? clamp(bg_lin + delta / fill, float3(0.0f), float3(1.0f)) : bg_lin;
  uint cell_idx = (cols * height + cy * cols + cx) * 2u;
  scratch[cell_idx] = color_to_rgba(linear_to_srgb(color_from_rgb(dot_lin, cell_a)));
  scratch[cell_idx + 1u] = asuint(radius);
}

[shader("compute")][numthreads(16, 16, 1)]
void dots_render(StructuredBuffer<uint> cells, RWStructuredBuffer<uint> out,
                 uniform uint width, uniform uint height, uniform uint cols,
                 uniform uint rows, uniform float cell, uniform uint background,
                 uint3 id : SV_DispatchThreadID) {
  uint x = id.x;
  uint y = id.y;
  if (x >= width || y >= height)
    return;
  float2 pos = float2(float(x) + 0.5f, float(y) + 0.5f);
  uint cx = min(uint(pos.x / cell), cols - 1u);
  uint cy = min(uint(pos.y / cell), rows - 1u);
  uint cell_idx = (cols * height + cy * cols + cx) * 2u;
  uint dot_rgba = cells[cell_idx];
  float radius = asfloat(cells[cell_idx + 1u]);
  uint out_i = y * width + x;

  float2 diff = pos - (float2(float(cx), float(cy)) + 0.5f) * cell;
  float dist_sq = dot(diff, diff);
  float outer = radius + 0.5f;
  uint alpha_byte = dot_rgba >> 24u;

  if (radius <= 0.0f || dist_sq >= outer * outer) {
    if (alpha_byte == 255u) {
      out[out_i] = background;
    } else {
      Color bg = color_from_rgba(background);
      out[out_i] = color_to_rgba(
          color_with_alpha(bg, bg.a * (float(alpha_byte) / 255.0f)));
    }
    return;
  }

  if (radius >= 0.5f) {
    float inner = radius - 0.5f;
    if (dist_sq <= inner * inner) {
      out[out_i] = dot_rgba;
      return;
    }
  }

  float dist = sqrt(dist_sq);
  float sub = min(radius * 2.0f, 1.0f);
  float cov = clamp(outer - dist, 0.0f, 1.0f) * (sub * sub);
  Color dot_c = color_from_rgba(dot_rgba);
  Color bg = color_from_rgba(background);
  float bg_a = bg.a * dot_c.a;
  float dot_a = dot_c.a;
  float out_a = lerp(bg_a, dot_a, cov);
  if (out_a <= 1e-6f) {
    out[out_i] = 0u;
    return;
  }
  float3 bg_lin = dots_to_linear(color_rgb(bg));
  float3 dot_lin = dots_to_linear(color_rgb(dot_c));
  float3 out_lin = lerp(bg_lin * bg_a, dot_lin * dot_a, cov) / out_a;
  out[out_i] = color_to_rgba(linear_to_srgb(color_from_rgb(out_lin, out_a)));
}
