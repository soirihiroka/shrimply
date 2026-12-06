import ika_types;
import common;
import math;

Color color(float r, float g, float b, float a) {
  Color result = {r, g, b, a};
  return result;
}

Color color_from_rgba(uint value) {
  return color(float(value & 0xffu) / 255.0f,
               float((value >> 8) & 0xffu) / 255.0f,
               float((value >> 16) & 0xffu) / 255.0f,
               float((value >> 24) & 0xffu) / 255.0f);
}

uint color_channel(float value) {
  return uint(clamp(value, 0.0f, 1.0f) * 255.0f + 0.5f);
}

uint color_to_rgba(Color value) {
  return color_channel(value.r) | (color_channel(value.g) << 8) |
         (color_channel(value.b) << 16) | (color_channel(value.a) << 24);
}

Color color_with_alpha(Color value, float alpha) {
  value.a = alpha;
  return value;
}

Color color_lerp(Color left, Color right, float amount) {
  return color(left.r + (right.r - left.r) * amount,
               left.g + (right.g - left.g) * amount,
               left.b + (right.b - left.b) * amount,
               left.a + (right.a - left.a) * amount);
}

float rec709_luma(Color value) {
  return 0.2126f * value.r + 0.7152f * value.g + 0.0722f * value.b;
}

Color color_premultiply(Color value) {
  value.r *= value.a;
  value.g *= value.a;
  value.b *= value.a;
  return value;
}

Color color_unpremultiply(Color value) {
  if (value.a <= F32_EPSILON)
    return color(0.0f, 0.0f, 0.0f, 0.0f);
  value.r /= value.a;
  value.g /= value.a;
  value.b /= value.a;
  return value;
}

float3 rgb_to_hsv(float3 rgb) {
  float maximum = max(rgb.r, max(rgb.g, rgb.b));
  float minimum = min(rgb.r, min(rgb.g, rgb.b));
  float delta = maximum - minimum;
  float hue = 0.0f;
  if (delta > 0.000001f) {
    if (maximum == rgb.r)
      hue = (rgb.g - rgb.b) / delta / 6.0f;
    else if (maximum == rgb.g)
      hue = ((rgb.b - rgb.r) / delta + 2.0f) / 6.0f;
    else
      hue = ((rgb.r - rgb.g) / delta + 4.0f) / 6.0f;
  }
  return float3(hue, maximum <= 0.000001f ? 0.0f : delta / maximum, maximum);
}

float3 hsv_to_rgb(float3 hsv) {
  float sector = rem_euclid(hsv.x, 1.0f) * 6.0f;
  float x = 1.0f - abs(rem_euclid(sector * 0.5f, 1.0f) * 2.0f - 1.0f);
  float3 rgb;
  if (sector < 1.0f)
    rgb = float3(1.0f, x, 0.0f);
  else if (sector < 2.0f)
    rgb = float3(x, 1.0f, 0.0f);
  else if (sector < 3.0f)
    rgb = float3(0.0f, 1.0f, x);
  else if (sector < 4.0f)
    rgb = float3(0.0f, x, 1.0f);
  else if (sector < 5.0f)
    rgb = float3(x, 0.0f, 1.0f);
  else
    rgb = float3(1.0f, 0.0f, x);
  return rgb * (hsv.z * hsv.y) + hsv.z * (1.0f - hsv.y);
}

Color color_corrected(Color value, ColorCorrectionParams params) {
  float3 rgb = float3(value.r, value.g, value.b) * pow(2.0f, params.exposure);
  rgb += float3(params.temperature * 0.1f + params.tint * 0.03f,
                -params.tint * 0.08f,
                -params.temperature * 0.1f + params.tint * 0.03f);
  rgb = clamp((rgb - 0.5f) * max(1.0f + params.contrast, 0.0f) + 0.5f + params.brightness, 0.0f, 1.0f);
  float3 hsv = rgb_to_hsv(rgb);
  hsv.x += params.hue_turns;
  hsv.y = clamp(hsv.y * max(params.saturation, 0.0f), 0.0f, 1.0f);
  hsv.z = clamp(hsv.z * max(params.value, 0.0f), 0.0f, 1.0f);
  float inverse_gamma = 1.0f / max(params.gamma, 0.01f);
  rgb = pow(hsv_to_rgb(hsv), inverse_gamma);
  return color(rgb.r, rgb.g, rgb.b, value.a);
}

float srgb_to_linear_channel(float v) {
  v = max(v, 0.0f);
  return v <= 0.04045f ? v / 12.92f : pow((v + 0.055f) / 1.055f, 2.4f);
}

float decode_grading_transfer(float x, ColorGradingTransfer transfer) {
  float v = max(x, 0.0f);
  if (transfer == ColorGradingTransfer::RedLog3G10)
    return (x < 0.0f ? x / 15.1927f : (pow(10.0f, x / 0.224282f) - 1.0f) / 155.975327f) - 0.01f;
  if (transfer == ColorGradingTransfer::Rec709)
    return v < 0.081f ? v / 4.5f : pow((v + 0.099f) / 1.099f, 1.0f / 0.45f);
  if (transfer == ColorGradingTransfer::Linear)
    return v;
  if (transfer == ColorGradingTransfer::BmdFilmGen5) {
    const float A = 0.08692876f;
    const float B = 0.0054940724f;
    const float C = 0.5300133f;
    const float D = 8.283606f;
    const float E = 0.09246575f;
    const float log_cut = D * 0.005f + E;
    return v < log_cut ? max((v - E) / D, 0.0f) : max(exp((v - C) / A) - B, 0.0f);
  }
  if (transfer == ColorGradingTransfer::BmdFilmGen4) {
    const float A = 0.156944f;
    const float B = 0.029400f;
    const float C = 0.626999f;
    const float lin_cut = 0.005f;
    const float slope = A / (lin_cut + B);
    const float log_cut = A * log(lin_cut + B) + C;
    return v < log_cut ? max(lin_cut + (v - log_cut) / slope, 0.0f)
                       : max(exp((v - C) / A) - B, 0.0f);
  }
  if (transfer == ColorGradingTransfer::BmdExtendedVideo) {
    float xp = 0.40f * v / max(1.10745f - v, 1e-4f);
    return pow(max(xp, 0.0f), 1.0f / 0.85f);
  }
  if (transfer == ColorGradingTransfer::AcesCct) {
    const float cut = 0.15525114f;
    return v <= cut ? max((v - 0.07290553f) / 10.540238f, 0.0f)
                    : pow(2.0f, v * 17.52f - 9.72f);
  }
  return srgb_to_linear_channel(v);
}

float encode_grading_transfer(float x, ColorGradingTransfer transfer) {
  float v = max(x, 0.0f);
  if (transfer == ColorGradingTransfer::RedLog3G10) {
    float shifted = x + 0.01f;
    return shifted < 0.0f ? shifted * 15.1927f : 0.224282f * log10(1.0f + 155.975327f * shifted);
  }
  if (transfer == ColorGradingTransfer::Rec709)
    return v < 0.018f ? 4.5f * v : 1.099f * pow(v, 0.45f) - 0.099f;
  if (transfer == ColorGradingTransfer::Linear)
    return clamp(v, 0.0f, 1.0f);
  if (transfer == ColorGradingTransfer::BmdFilmGen5) {
    const float A = 0.08692876f;
    const float B = 0.0054940724f;
    const float C = 0.5300133f;
    const float D = 8.283606f;
    const float E = 0.09246575f;
    return clamp(v < 0.005f ? D * v + E : A * log(max(v + B, 1e-7f)) + C, 0.0f, 1.0f);
  }
  if (transfer == ColorGradingTransfer::BmdFilmGen4) {
    const float A = 0.156944f;
    const float B = 0.029400f;
    const float C = 0.626999f;
    const float lin_cut = 0.005f;
    if (v < lin_cut) {
      const float slope = A / (lin_cut + B);
      const float log_cut = A * log(lin_cut + B) + C;
      return clamp(log_cut + slope * (v - lin_cut), 0.0f, 1.0f);
    }
    return clamp(A * log(max(v + B, 1e-7f)) + C, 0.0f, 1.0f);
  }
  if (transfer == ColorGradingTransfer::BmdExtendedVideo) {
    float xp = pow(max(v, 0.0f), 0.85f);
    return clamp((1.10745f * xp) / (xp + 0.40f), 0.0f, 1.0f);
  }
  if (transfer == ColorGradingTransfer::AcesCct) {
    return clamp(v <= 0.0078125f ? 10.540238f * v + 0.07290553f
                                 : (log2(max(v, 1e-7f)) + 9.72f) / 17.52f,
                 0.0f, 1.0f);
  }
  return linear_channel_to_srgb(clamp(v, 0.0f, 1.0f));
}

float grading_luma(float3 rgb, ColorGradingGamut gamut) {
  if (gamut == ColorGradingGamut::Rec2020)
    return dot(rgb, float3(0.2627f, 0.6780f, 0.0593f));
  if (gamut == ColorGradingGamut::RedWideGamutRgb)
    return dot(rgb, float3(0.286694f, 0.842979f, -0.129673f));
  return dot(rgb, float3(0.2126f, 0.7152f, 0.0722f));
}

float3 highlight_recovery_linear(float3 rgb, float strength, ColorGradingGamut gamut) {
  float s = clamp(strength, 0.0f, 1.0f);
  if (s <= 0.0001f)
    return rgb;
  // Reconstruct clipped channels toward the unclipped peak ratio and apply soft specular shoulder.
  float hi = max(rgb.x, max(rgb.y, rgb.z));
  float lo = min(rgb.x, min(rgb.y, rgb.z));
  float mid = rgb.x + rgb.y + rgb.z - hi - lo;
  float knee = 0.78f;
  if (hi > knee) {
    float clip_t = clamp((hi - knee) / (1.0f - knee), 0.0f, 1.0f);
    // Reconstruct chroma continuity when one or two channels approach clip while another holds detail.
    float target_hi = hi + (hi - mid) * 0.35f * clip_t * s;
    float compressed_hi = knee + (1.0f - knee) * ((target_hi - knee) / ((target_hi - knee) + (1.0f - knee)));
    float scale = compressed_hi / max(hi, 1e-5f);
    float3 recovered = rgb * scale;
    // Gently pull clipped highlights toward neutral luminance to prevent magenta/yellow casts.
    float luma = grading_luma(recovered, gamut);
    float desat = clamp((hi - 0.88f) / 0.35f, 0.0f, 1.0f) * 0.65f * s;
    rgb = lerp(rgb, lerp(recovered, float3(luma, luma, luma), desat), s);
  }
  return max(rgb, float3(0.0f, 0.0f, 0.0f));
}

float3 grading_decode(Color value, ColorGradingSettings s) {
  return float3(
      decode_grading_transfer(value.r, s.input_transfer),
      decode_grading_transfer(value.g, s.input_transfer),
      decode_grading_transfer(value.b, s.input_transfer));
}

float3 grading_encode(float3 lin, ColorGradingSettings s) {
  return float3(
      encode_grading_transfer(lin.x, s.output_transfer),
      encode_grading_transfer(lin.y, s.output_transfer),
      encode_grading_transfer(lin.z, s.output_transfer));
}

// D65 gamut matrices from the REDWideGamutRGB and Log3G10 white paper, Rev C.
float3 grading_gamut(float3 rgb, ColorGradingGamut input, ColorGradingGamut output) {
  if (input == output)
    return rgb;
  if (input == ColorGradingGamut::Rec709)
    rgb = float3(dot(rgb, float3(0.541973f, 0.360148f, 0.097891f)),
                 dot(rgb, float3(0.076993f, 0.767969f, 0.155019f)),
                 dot(rgb, float3(0.058875f, 0.273495f, 0.667533f)));
  else if (input == ColorGradingGamut::Rec2020)
    rgb = float3(dot(rgb, float3(0.853263f, 0.079695f, 0.067042f)),
                 dot(rgb, float3(0.029375f, 0.809195f, 0.161430f)),
                 dot(rgb, float3(0.051575f, 0.208097f, 0.740329f)));
  if (output == ColorGradingGamut::Rec709)
    return float3(dot(rgb, float3(1.981880f, -0.900388f, -0.081540f)),
                  dot(rgb, float3(-0.178143f, 1.500467f, -0.322325f)),
                  dot(rgb, float3(-0.101811f, -0.535343f, 1.637304f)));
  if (output == ColorGradingGamut::Rec2020)
    return float3(dot(rgb, float3(1.180431f, -0.094040f, -0.086391f)),
                  dot(rgb, float3(-0.028017f, 1.311442f, -0.283425f)),
                  dot(rgb, float3(-0.074360f, -0.362078f, 1.436437f)));
  return rgb;
}

float3 color_grade_pre_lut(Color value, ColorGradingSettings s) {
  float3 lin = grading_decode(value, s);

  // Scene-linear exposure and chromaticity white balance.
  float gain = pow(2.0f, clamp(s.exposure, -10.0f, 10.0f));
  lin *= gain;
  lin *= float3(s.wb_r, s.wb_g, s.wb_b);

  // Highlight recovery in linear light before output transfer encoding.
  lin = highlight_recovery_linear(lin, s.highlight_recovery, s.input_gamut);

  float3 rgb = grading_encode(grading_gamut(lin, s.input_gamut, s.output_gamut), s);
  rgb = rgb * s.gain.xyz + (1.0f - rgb) * s.lift.xyz + s.offset.xyz;
  rgb = sign(rgb) * pow(abs(rgb), 1.0f / s.gamma.xyz);

  // Pivot contrast, highlights, and shadows tone shaping.
  float pivot = clamp(s.midpoint, 0.05f, 0.95f);
  float contrast = clamp(s.contrast, 0.0f, 2.0f);
  rgb = clamp((rgb - pivot) * contrast + pivot, 0.0f, 1.0f);

  float hi_amt = clamp(s.highlights, -1.0f, 1.0f);
  if (abs(hi_amt) > 1e-4f) {
    float3 m = clamp((rgb - pivot) / max(1.0f - pivot, 0.05f), 0.0f, 1.0f);
    rgb = clamp(rgb + hi_amt * 0.35f * m * m * (1.0f - rgb), 0.0f, 1.0f);
  }
  float sh_amt = clamp(s.shadows, -1.0f, 1.0f);
  if (abs(sh_amt) > 1e-4f) {
    float3 m = clamp((pivot - rgb) / max(pivot, 0.05f), 0.0f, 1.0f);
    rgb = clamp(rgb + sh_amt * 0.35f * m * m * rgb, 0.0f, 1.0f);
  }

  float sat = clamp(s.saturation, 0.0f, 2.0f);
  if (abs(sat - 1.0f) > 1e-4f) {
    float luma = grading_luma(rgb, s.output_gamut);
    rgb = clamp(lerp(float3(luma, luma, luma), rgb, sat), 0.0f, 1.0f);
  }
  if (abs(s.hue_shift) > 1e-4f || abs(s.vibrance) > 1e-4f) {
    float3 hsv = rgb_to_hsv(rgb);
    hsv.x += s.hue_shift;
    hsv.y = saturate(hsv.y * (1.0f + s.vibrance * (1.0f - hsv.y)));
    rgb = hsv_to_rgb(hsv);
  }
  return rgb;
}

Color color_grade_finish(Color source, float3 graded, ColorGradingSettings s) {
  float weight = s.mix;
  if (weight < 1.0f || s.hue_range < 1.0f || s.luma_min > 0.0f || s.luma_max < 1.0f) {
    float3 base = float3(source.r, source.g, source.b);
    if (s.input_transfer != s.output_transfer || s.input_gamut != s.output_gamut)
      base = grading_encode(grading_gamut(grading_decode(source, s), s.input_gamut, s.output_gamut), s);
    if (s.hue_range < 1.0f) {
      float3 hsv = rgb_to_hsv(saturate(base));
      float distance = abs(rem_euclid(hsv.x - s.hue_center + 0.5f, 1.0f) - 0.5f);
      float radius = s.hue_range * 0.5f;
      weight *= (1.0f - smoothstep(radius * 0.8f, max(radius, 0.0001f), distance))
                * smoothstep(0.0f, 0.02f, hsv.y);
    }
    float luma = grading_luma(base, s.output_gamut);
    const float luma_feather = 0.05f;
    if (s.luma_min > 0.0f)
      weight *= smoothstep(s.luma_min - luma_feather, s.luma_min, luma);
    if (s.luma_max < 1.0f)
      weight *= 1.0f - smoothstep(s.luma_max, s.luma_max + luma_feather, luma);
    graded = lerp(base, graded, weight);
  }
  graded = saturate(graded);
  return color(graded.r, graded.g, graded.b, source.a);
}

float3 normalize_lut_domain(float3 rgb, ColorGradingSettings s) {
  float3 dmin = float3(s.lut_domain_min_r, s.lut_domain_min_g, s.lut_domain_min_b);
  float3 dinv = float3(s.lut_domain_inv_r, s.lut_domain_inv_g, s.lut_domain_inv_b);
  return clamp((rgb - dmin) * dinv, 0.0f, 1.0f);
}

void lut_1d_coords(float3 u, uint n, out uint3 i0, out uint3 i1, out float3 frac) {
  uint max_i = n - 1u;
  float3 coord = u * float(max_i);
  i0 = uint3(min(uint(floor(coord.x)), max_i),
             min(uint(floor(coord.y)), max_i),
             min(uint(floor(coord.z)), max_i));
  i1 = uint3(min(i0.x + 1u, max_i), min(i0.y + 1u, max_i), min(i0.z + 1u, max_i));
  frac = coord - float3(i0);
}

void tetrahedral_lut_coords(float3 u, uint n, out uint idx0, out uint idx1,
                            out uint idx2, out uint idx3, out float4 w) {
  uint max_i = n - 1u;
  float3 coord = clamp(u, 0.0f, 1.0f) * float(max_i);
  uint r0 = min(uint(floor(coord.x)), max_i);
  uint g0 = min(uint(floor(coord.y)), max_i);
  uint b0 = min(uint(floor(coord.z)), max_i);
  uint r1 = min(r0 + 1u, max_i);
  uint g1 = min(g0 + 1u, max_i);
  uint b1 = min(b0 + 1u, max_i);
  float fr = coord.x - float(r0);
  float fg = coord.y - float(g0);
  float fb = coord.z - float(b0);

  uint n2 = n * n;
  idx0 = b0 * n2 + g0 * n + r0;
  idx3 = b1 * n2 + g1 * n + r1;

  if (fg >= fb && fb >= fr) {
    idx1 = b0 * n2 + g1 * n + r0;
    idx2 = b1 * n2 + g1 * n + r0;
    w = float4(1.0f - fg, fg - fb, fb - fr, fr);
  } else if (fb > fr && fr > fg) {
    idx1 = b1 * n2 + g0 * n + r0;
    idx2 = b1 * n2 + g0 * n + r1;
    w = float4(1.0f - fb, fb - fr, fr - fg, fg);
  } else if (fb > fg && fg >= fr) {
    idx1 = b1 * n2 + g0 * n + r0;
    idx2 = b1 * n2 + g1 * n + r0;
    w = float4(1.0f - fb, fb - fg, fg - fr, fr);
  } else if (fr >= fg && fg > fb) {
    idx1 = b0 * n2 + g0 * n + r1;
    idx2 = b0 * n2 + g1 * n + r1;
    w = float4(1.0f - fr, fr - fg, fg - fb, fb);
  } else if (fg > fr && fr >= fb) {
    idx1 = b0 * n2 + g1 * n + r0;
    idx2 = b0 * n2 + g1 * n + r1;
    w = float4(1.0f - fg, fg - fr, fr - fb, fb);
  } else {
    idx1 = b0 * n2 + g0 * n + r1;
    idx2 = b1 * n2 + g0 * n + r1;
    w = float4(1.0f - fr, fr - fb, fb - fg, fg);
  }
}

Color aces_tone_mapped(Color value) {
  float3 rgb = float3(value.r, value.g, value.b);
  rgb = (rgb * (2.51f * rgb + 0.03f)) / (rgb * (2.43f * rgb + 0.59f) + 0.14f);
  rgb = clamp(rgb, 0.0f, 1.0f);
  value.r = rgb.x;
  value.g = rgb.y;
  value.b = rgb.z;
  return value;
}

float linear_channel_to_srgb(float value) {
  return clamp(value <= 0.0031308f ? value * 12.92f
                                   : 1.055f * pow(value, 1.0f / 2.4f) - 0.055f,
               0.0f, 1.0f);
}

Color linear_to_srgb(Color value) {
  value.r = linear_channel_to_srgb(value.r);
  value.g = linear_channel_to_srgb(value.g);
  value.b = linear_channel_to_srgb(value.b);
  return value;
}

float bt2020_luma(Color value) {
  return 0.2627f * value.r + 0.6780f * value.g + 0.0593f * value.b;
}

float bt2020_ycbcr_distance(Color left, Color right) {
  float left_luma = bt2020_luma(left);
  float right_luma = bt2020_luma(right);
  float luma = left_luma - right_luma;
  float cb = (left.b - left_luma) * 0.5315f - (right.b - right_luma) * 0.5315f;
  float cr = (left.r - left_luma) * 0.6782f - (right.r - right_luma) * 0.6782f;
  float alpha = left.a - right.a;
  return sqrt(2.0f * luma * luma + cb * cb + cr * cr + alpha * alpha);
}

Color from_bt709_ycbcr(float luma, float cb, float cr, float alpha) {
  luma = max(luma - 0.0625f, 0.0f) * 1.1643835f;
  return color(clamp(luma + 1.7927411f * cr, 0.0f, 1.0f),
               clamp(luma - 0.21324861f * cb - 0.53290933f * cr, 0.0f, 1.0f),
               clamp(luma + 2.1124017f * cb, 0.0f, 1.0f), alpha);
}

// swscale supplies fixed-point YUV coefficients for the source matrix.
Color from_ycbcr(float luma, float2 chroma, int4 coefficients, bool full_range) {
  const float FIXED_POINT_SCALE = 65536.0f;
  float4 matrix = float4(coefficients) / FIXED_POINT_SCALE;
  luma = full_range ? luma : (luma - 16.0f / 255.0f) * (255.0f / 219.0f);
  chroma -= 128.0f / 255.0f;
  if (full_range)
    chroma *= 224.0f / 255.0f;
  return color(clamp(luma + matrix.x * chroma.y, 0.0f, 1.0f),
               clamp(luma - matrix.z * chroma.x - matrix.w * chroma.y, 0.0f, 1.0f),
               clamp(luma + matrix.y * chroma.x, 0.0f, 1.0f), 1.0f);
}

uint3 to_bt709_ycbcr(Color value) {
  return uint3(
      uint(clamp(16.0f + 219.0f * rec709_luma(value), 0.0f, 255.0f) + 0.5f),
      uint(clamp(128.0f + 224.0f * (-0.114572f * value.r - 0.385428f * value.g +
                                    0.5f * value.b),
                 0.0f, 255.0f) +
           0.5f),
      uint(clamp(128.0f + 224.0f * (0.5f * value.r - 0.454153f * value.g -
                                    0.045847f * value.b),
                 0.0f, 255.0f) +
           0.5f));
}

float blend_luminosity(Color c) {
  return 0.3f * c.r + 0.59f * c.g + 0.11f * c.b;
}
float blend_saturation(Color c) {
  return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
}
Color blend_clip(Color c) {
  float l = blend_luminosity(c), lo = min(c.r, min(c.g, c.b)),
        hi = max(c.r, max(c.g, c.b));
  if (lo < 0.0f) {
    c.r = l + (c.r - l) * l / (l - lo);
    c.g = l + (c.g - l) * l / (l - lo);
    c.b = l + (c.b - l) * l / (l - lo);
  }
  if (hi > 1.0f) {
    c.r = l + (c.r - l) * (1.0f - l) / (hi - l);
    c.g = l + (c.g - l) * (1.0f - l) / (hi - l);
    c.b = l + (c.b - l) * (1.0f - l) / (hi - l);
  }
  c.r = clamp(c.r, 0.0f, 1.0f);
  c.g = clamp(c.g, 0.0f, 1.0f);
  c.b = clamp(c.b, 0.0f, 1.0f);
  return c;
}
Color blend_with_luminosity(Color c, float luminosity) {
  float delta = luminosity - blend_luminosity(c);
  c.r += delta;
  c.g += delta;
  c.b += delta;
  return blend_clip(c);
}
Color blend_with_saturation(Color c, float saturation) {
  float channels[3] = {c.r, c.g, c.b};
  uint lo = channels[0] <= channels[1] && channels[0] <= channels[2]
                ? 0u
                : (channels[1] <= channels[2] ? 1u : 2u),
       hi = channels[0] >= channels[1] && channels[0] >= channels[2]
                ? 0u
                : (channels[1] >= channels[2] ? 1u : 2u);
  if (lo == hi)
    return color(0.0f, 0.0f, 0.0f, c.a);
  uint middle = 3u - lo - hi;
  float result[3] = {0.0f, 0.0f, 0.0f};
  if (channels[hi] > channels[lo]) {
    result[middle] = (channels[middle] - channels[lo]) * saturation /
                     (channels[hi] - channels[lo]);
    result[hi] = saturation;
  }
  return color(result[0], result[1], result[2], c.a);
}
float color_burn(float s, float d) {
  return s <= 0.0f ? 0.0f : 1.0f - min((1.0f - d) / s, 1.0f);
}
float color_dodge(float s, float d) {
  return s >= 1.0f ? 1.0f : min(d / (1.0f - s), 1.0f);
}
float hard_light(float s, float d) {
  return s <= 0.5f ? 2.0f * s * d : 1.0f - 2.0f * (1.0f - s) * (1.0f - d);
}
float vivid_light(float s, float d) {
  return s <= 0.5f ? color_burn(s * 2.0f, d)
                   : color_dodge((s - 0.5f) * 2.0f, d);
}
float blend_channel(float s, float d, LayerBlendMode mode) {
  if (mode == LayerBlendMode::PassThrough || mode == LayerBlendMode::Normal ||
      mode == LayerBlendMode::Dissolve)
    return s;
  if (mode == LayerBlendMode::Darken)
    return min(s, d);
  if (mode == LayerBlendMode::Multiply)
    return s * d;
  if (mode == LayerBlendMode::ColorBurn)
    return color_burn(s, d);
  if (mode == LayerBlendMode::LinearBurn)
    return max(s + d - 1.0f, 0.0f);
  if (mode == LayerBlendMode::Lighten)
    return max(s, d);
  if (mode == LayerBlendMode::Screen)
    return s + d - s * d;
  if (mode == LayerBlendMode::ColorDodge)
    return color_dodge(s, d);
  if (mode == LayerBlendMode::Add)
    return min(s + d, 1.0f);
  if (mode == LayerBlendMode::Overlay)
    return hard_light(d, s);
  if (mode == LayerBlendMode::SoftLight) {
    if (s <= 0.5f)
      return d - (1.0f - 2.0f * s) * d * (1.0f - d);
    float curve = d <= 0.25f ? ((16.0f * d - 12.0f) * d + 4.0f) * d : sqrt(d);
    return d + (2.0f * s - 1.0f) * (curve - d);
  }
  if (mode == LayerBlendMode::HardLight)
    return hard_light(s, d);
  if (mode == LayerBlendMode::VividLight)
    return vivid_light(s, d);
  if (mode == LayerBlendMode::LinearLight)
    return clamp(d + 2.0f * s - 1.0f, 0.0f, 1.0f);
  if (mode == LayerBlendMode::PinLight)
    return s <= 0.5f ? min(d, s * 2.0f) : max(d, 2.0f * s - 1.0f);
  if (mode == LayerBlendMode::HardMix)
    return vivid_light(s, d) >= 0.5f ? 1.0f : 0.0f;
  if (mode == LayerBlendMode::Difference)
    return abs(d - s);
  if (mode == LayerBlendMode::Exclusion)
    return d + s - 2.0f * d * s;
  if (mode == LayerBlendMode::Subtract)
    return max(d - s, 0.0f);
  if (mode == LayerBlendMode::Divide)
    return s <= 0.0f ? 1.0f : min(d / s, 1.0f);
  if (mode == LayerBlendMode::Reflect)
    return s >= 1.0f ? 1.0f : min(d * d / (1.0f - s), 1.0f);
  return s;
}
Color blend_rgb(Color source, Color destination, LayerBlendMode mode,
                bool clamp_rgb) {
  Color result;
  if (mode == LayerBlendMode::Normal || mode == LayerBlendMode::PassThrough)
    result = source;
  else if (mode == LayerBlendMode::Hue)
    result = blend_with_luminosity(
        blend_with_saturation(source, blend_saturation(destination)),
        blend_luminosity(destination));
  else if (mode == LayerBlendMode::Saturation)
    result = blend_with_luminosity(
        blend_with_saturation(destination, blend_saturation(source)),
        blend_luminosity(destination));
  else if (mode == LayerBlendMode::Color)
    result = blend_with_luminosity(source, blend_luminosity(destination));
  else if (mode == LayerBlendMode::Luminosity)
    result = blend_with_luminosity(destination, blend_luminosity(source));
  else if (mode == LayerBlendMode::DarkerColor)
    result = blend_luminosity(source) < blend_luminosity(destination)
                 ? source
                 : destination;
  else if (mode == LayerBlendMode::LighterColor)
    result = blend_luminosity(source) > blend_luminosity(destination)
                 ? source
                 : destination;
  else
    result = color(blend_channel(source.r, destination.r, mode),
                   blend_channel(source.g, destination.g, mode),
                   blend_channel(source.b, destination.b, mode), source.a);
  if (clamp_rgb) {
    result.r = clamp(result.r, 0.0f, 1.0f);
    result.g = clamp(result.g, 0.0f, 1.0f);
    result.b = clamp(result.b, 0.0f, 1.0f);
  }
  return result;
}
float layer_opacity(float alpha, float opacity, LayerBlendMode mode,
                    uint seed, uint index) {
  alpha *= clamp(opacity, 0.0f, 1.0f);
  if (mode == LayerBlendMode::Dissolve) {
    uint noise = seed ^ index * 0x9e3779b9u;
    noise ^= noise >> 16;
    noise *= 0x7feb352du;
    noise ^= noise >> 15;
    noise *= 0x846ca68bu;
    noise ^= noise >> 16;
    return float(noise) <= alpha * 4294967295.0f ? 1.0f : 0.0f;
  }
  return alpha;
}

Color blend_over(Color source, Color destination, LayerBlendMode mode,
                 float source_alpha, bool clamp_rgb) {
  source_alpha = clamp(source_alpha, 0.0f, 1.0f);
  float output_alpha = source_alpha + destination.a * (1.0f - source_alpha);
  if (output_alpha <= F32_EPSILON)
    return color(0.0f, 0.0f, 0.0f, 0.0f);
  Color blended = blend_rgb(source, destination, mode, clamp_rgb);
  float3 value =
      ((1.0f - destination.a) * source_alpha *
           float3(source.r, source.g, source.b) +
       (1.0f - source_alpha) * destination.a *
           float3(destination.r, destination.g, destination.b) +
       source_alpha * destination.a * float3(blended.r, blended.g, blended.b)) /
      output_alpha;
  return color(value.x, value.y, value.z, output_alpha);
}

float3 mat3_mul(Mat3 matrix, float3 value) {
  return matrix.x_axis * value.x +
         (matrix.y_axis * value.y + matrix.z_axis * value.z);
}

float2 vec2_value(Vec2 value) { return float2(value.x, value.y); }

float2 transform_point2(Mat3 transform, float2 point) {
  return float2(transform.x_axis.x * point.x +
                    (transform.y_axis.x * point.y + transform.z_axis.x),
                transform.x_axis.y * point.x +
                    (transform.y_axis.y * point.y + transform.z_axis.y));
}

bool projective_point(Mat3 transform, float2 point, out float2 result) {
  result = float2(0.0f);
  float denominator = transform.x_axis.z * point.x +
                      (transform.y_axis.z * point.y + transform.z_axis.z);
  if (abs(denominator) <= F32_EPSILON)
    return false;
  result = float2((transform.x_axis.x * point.x +
                   (transform.y_axis.x * point.y + transform.z_axis.x)) /
                      denominator,
                  (transform.x_axis.y * point.x +
                   (transform.y_axis.y * point.y + transform.z_axis.y)) /
                      denominator);
  return true;
}

float perp_dot(float2 left, float2 right) {
  return left.x * right.y - left.y * right.x;
}

bool inverse_bilinear_quad(Vec2 corners[4], float2 point, float2 initial,
                           out float2 result) {
  result = float2(0.0f);
  float2 top_left = vec2_value(corners[0]);
  float2 top_right = vec2_value(corners[1]);
  float2 bottom_right = vec2_value(corners[2]);
  float2 bottom_left = vec2_value(corners[3]);
  float2 horizontal = top_right - top_left;
  float2 vertical = bottom_left - top_left;
  float2 diagonal = top_left - top_right + bottom_right - bottom_left;
  float x = initial.x;
  float y = initial.y;
  for (uint iteration = 0; iteration < 6u; iteration++) {
    float2 error =
        top_left + horizontal * x + vertical * y + diagonal * x * y - point;
    float2 derivative_x = horizontal + diagonal * y;
    float2 derivative_y = vertical + diagonal * x;
    float determinant = perp_dot(derivative_x, derivative_y);
    if (abs(determinant) <= 0.000001f)
      return false;
    x -= perp_dot(error, derivative_y) / determinant;
    y -= perp_dot(derivative_x, error) / determinant;
  }
  result = float2(x, y);
  return isfinite(x) && isfinite(y);
}

uint sample_bilinear_rgba(uint *input, uint width, uint height, float x,
                          float y) {
  uint x0 = uint(floor(x));
  uint y0 = uint(floor(y));
  uint x1 = min(x0 + 1u, width > 0u ? width - 1u : 0u);
  uint y1 = min(y0 + 1u, height > 0u ? height - 1u : 0u);
  float horizontal = x - float(x0);
  float vertical = y - float(y0);
  Color top_left = color_premultiply(color_from_rgba(input[y0 * width + x0]));
  Color top_right = color_premultiply(color_from_rgba(input[y0 * width + x1]));
  Color bottom_left =
      color_premultiply(color_from_rgba(input[y1 * width + x0]));
  Color bottom_right =
      color_premultiply(color_from_rgba(input[y1 * width + x1]));
  return color_to_rgba(color_unpremultiply(
      color_lerp(color_lerp(top_left, top_right, horizontal),
                 color_lerp(bottom_left, bottom_right, horizontal), vertical)));
}
