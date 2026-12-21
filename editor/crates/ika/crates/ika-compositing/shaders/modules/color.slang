import ika_types;
import common;
import math;

Color color(float r, float g, float b, float a) {
  Color result = {r, g, b, a};
  return result;
}

float3 color_rgb(Color c) { return float3(c.r, c.g, c.b); }
Color color_from_rgb(float3 rgb, float a) { return color(rgb.x, rgb.y, rgb.z, a); }

Color color_from_rgba(uint value) {
  return color(float(value & 0xffu) / 255.0f, float((value >> 8) & 0xffu) / 255.0f,
               float((value >> 16) & 0xffu) / 255.0f, float((value >> 24) & 0xffu) / 255.0f);
}

uint color_channel(float value) { return uint(clamp(value, 0.0f, 1.0f) * 255.0f + 0.5f); }

uint color_to_rgba(Color value) {
  return color_channel(value.r) | (color_channel(value.g) << 8) |
         (color_channel(value.b) << 16) | (color_channel(value.a) << 24);
}

Color color_with_alpha(Color value, float alpha) {
  value.a = alpha;
  return value;
}

// Inline structured arguments to avoid nested WGSL pointers in Firefox's SPIR-V backend.
[ForceInline]
Color color_lerp(Color left, Color right, float amount) {
  float4 v = lerp(float4(left.r, left.g, left.b, left.a),
                  float4(right.r, right.g, right.b, right.a), amount);
  return color(v.x, v.y, v.z, v.w);
}

float rec709_luma(Color value) { return dot(color_rgb(value), float3(0.2126f, 0.7152f, 0.0722f)); }

Color color_premultiply(Color value) { return color_from_rgb(color_rgb(value) * value.a, value.a); }

Color color_unpremultiply(Color value) {
  return value.a <= F32_EPSILON ? color(0.0f, 0.0f, 0.0f, 0.0f)
                                : color_from_rgb(color_rgb(value) / value.a, value.a);
}

float3 rgb_to_hsv(float3 rgb) {
  float hi = max(rgb.r, max(rgb.g, rgb.b)), lo = min(rgb.r, min(rgb.g, rgb.b));
  float delta = hi - lo, hue = 0.0f;
  if (delta > 0.000001f) {
    if (hi == rgb.r) hue = (rgb.g - rgb.b) / delta / 6.0f;
    else if (hi == rgb.g) hue = ((rgb.b - rgb.r) / delta + 2.0f) / 6.0f;
    else hue = ((rgb.r - rgb.g) / delta + 4.0f) / 6.0f;
  }
  return float3(hue, hi <= 0.000001f ? 0.0f : delta / hi, hi);
}

float3 hsv_to_rgb(float3 hsv) {
  float sector = rem_euclid(hsv.x, 1.0f) * 6.0f;
  float x = 1.0f - abs(rem_euclid(sector * 0.5f, 1.0f) * 2.0f - 1.0f);
  float3 rgb;
  if (sector < 1.0f) rgb = float3(1.0f, x, 0.0f);
  else if (sector < 2.0f) rgb = float3(x, 1.0f, 0.0f);
  else if (sector < 3.0f) rgb = float3(0.0f, 1.0f, x);
  else if (sector < 4.0f) rgb = float3(0.0f, x, 1.0f);
  else if (sector < 5.0f) rgb = float3(x, 0.0f, 1.0f);
  else rgb = float3(1.0f, 0.0f, x);
  return rgb * (hsv.z * hsv.y) + hsv.z * (1.0f - hsv.y);
}

Color color_corrected(Color value, ColorCorrectionParams params) {
  float3 rgb = color_rgb(value) * exp2(params.exposure);
  rgb += float3(params.temperature * 0.1f + params.tint * 0.03f, -params.tint * 0.08f,
                -params.temperature * 0.1f + params.tint * 0.03f);
  rgb = clamp((rgb - 0.5f) * max(1.0f + params.contrast, 0.0f) + 0.5f + params.brightness, 0.0f, 1.0f);
  if (params.hue_turns != 0.0f || params.saturation != 1.0f || params.value != 1.0f) {
    float3 hsv = rgb_to_hsv(rgb);
    hsv.x += params.hue_turns;
    hsv.y = clamp(hsv.y * max(params.saturation, 0.0f), 0.0f, 1.0f);
    hsv.z = clamp(hsv.z * max(params.value, 0.0f), 0.0f, 1.0f);
    rgb = hsv_to_rgb(hsv);
  }
  if (params.gamma != 1.0f) {
    rgb = pow(rgb, 1.0f / max(params.gamma, 0.01f));
  }
  return color_from_rgb(rgb, value.a);
}

float srgb_to_linear_ext(float x) {
  float a = abs(x);
  float y = a <= 0.04045f ? a / 12.92f : pow((a + 0.055f) / 1.055f, 2.4f);
  return x < 0.0f ? -y : y;
}

float srgb_to_linear_channel(float v) {
  return srgb_to_linear_ext(max(v, 0.0f));
}

float linear_to_srgb_ext(float x) {
  float a = abs(x);
  float y = a <= 0.0031308f ? a * 12.92f : 1.055f * pow(a, 1.0f / 2.4f) - 0.055f;
  return x < 0.0f ? -y : y;
}

float log2_curve(float x, bool encode, float cut, float slope, float offset,
                 float scale, float m, float b, float bias) {
  if (encode)
    return x < cut ? slope * x + offset : scale * log2(m * x + b) + bias;
  return x < slope * cut + offset ? (x - offset) / slope
                                  : (exp2((x - bias) / scale) - b) / m;
}

// The camera coefficients follow the OpenColorIO ACES studio transforms.
float grading_transfer(float x, ColorGradingTransfer transfer, bool encode) {
  const float LN2 = 0.69314718f;
  const float LOG2_10 = 3.32192809f;
  float v = max(x, 0.0f);
  switch (transfer) {
  case ColorGradingTransfer::Linear:
    return x;
  case ColorGradingTransfer::Rec709:
    if (encode) return v < 0.018f ? 4.5f * v : 1.099f * pow(v, 0.45f) - 0.099f;
    return v < 0.081f ? v / 4.5f : pow((v + 0.099f) / 1.099f, 1.0f / 0.45f);
  case ColorGradingTransfer::Gamma22:
    return encode ? pow(v, 1.0f / 2.2f) : pow(v, 2.2f);
  case ColorGradingTransfer::Gamma24:
    return encode ? pow(v, 1.0f / 2.4f) : pow(v, 2.4f);
  case ColorGradingTransfer::RedLog3G10:
    return log2_curve(x, encode, -0.01f, 15.1927f, 0.151927f, 0.224282f / LOG2_10,
                      155.975327f, 1.0f + 155.975327f * 0.01f, 0.0f);
  case ColorGradingTransfer::BmdFilmGen5:
    return log2_curve(x, encode, 0.005f, 8.283606f, 0.09246575f, 0.08692876f * LN2,
                      1.0f, 0.0054940724f, 0.5300133f);
  case ColorGradingTransfer::BmdFilmGen4: {
    const float slope = 0.156944f / 0.0344f;
    const float offset = 0.156944f * log(0.0344f) + 0.626999f - slope * 0.005f;
    return log2_curve(x, encode, 0.005f, slope, offset, 0.156944f * LN2, 1.0f, 0.029400f, 0.626999f);
  }
  case ColorGradingTransfer::BmdExtendedVideo: {
    const float headroom = 1.10745f, shoulder = 0.40f, gamma = 0.85f;
    if (encode) {
      float p = pow(v, gamma);
      return headroom * p / (p + shoulder);
    }
    return pow(shoulder * v / max(headroom - v, 1e-4f), 1.0f / gamma);
  }
  case ColorGradingTransfer::AcesCct:
    return log2_curve(x, encode, 0.0078125f, 10.54023774f, 0.0729055342f,
                      1.0f / 17.52f, 1.0f, 0.0f, 9.72f / 17.52f);
  case ColorGradingTransfer::ArriLogC3:
    return log2_curve(x, encode, 0.010591f, 5.367655f, 0.092809f, 0.247190f / LOG2_10,
                      5.555556f, 0.052272f, 0.385537f);
  case ColorGradingTransfer::ArriLogC4: {
    const float a = (262144.0f - 16.0f) / 117.45f, b = (1023.0f - 95.0f) / 1023.0f, c = 95.0f / 1023.0f;
    const float toe = exp2(6.0f - 14.0f * c / b), cut = (toe - 64.0f) / a;
    const float inv_span = (a * b) / (14.0f * LN2 * toe);
    return log2_curve(x, encode, cut, inv_span, -cut * inv_span, b / 14.0f, a, 64.0f, c - 6.0f * b / 14.0f);
  }
  case ColorGradingTransfer::SonySLog3: {
    const float black = 95.0f / 1023.0f, slope = (171.2102946929f - 95.0f) / (1023.0f * 0.01125f);
    return log2_curve(x, encode, 0.01125f, slope, black, (261.5f / 1023.0f) / LOG2_10,
                      1.0f / 0.19f, 0.01f / 0.19f, 420.0f / 1023.0f);
  }
  case ColorGradingTransfer::PanasonicVLog:
    return log2_curve(x, encode, 0.01f, 5.6f, 0.125f, 0.241514f / LOG2_10, 1.0f, 0.00873f, 0.598206f);
  case ColorGradingTransfer::CanonLog2: {
    const float scale = 87.099375f / 0.9f, a = 0.24136077f, offset = 0.092864125f;
    if (encode) return offset + sign(x) * a * log10(1.0f + scale * abs(x));
    return sign(x - offset) * (pow(10.0f, abs(x - offset) / a) - 1.0f) / scale;
  }
  case ColorGradingTransfer::CanonLog3: {
    const float scale = 14.98325f / 0.9f, a = 0.36726845f, slope = 1.9754798f;
    const float neg_off = 0.12783901f, pos_off = 0.12240537f, offset = 0.12512219f, cut = 0.014f * 0.9f;
    if (encode) {
      if (x < -cut) return neg_off - a * log10(1.0f - scale * x);
      if (x > cut) return pos_off + a * log10(1.0f + scale * x);
      return slope * x + offset;
    }
    if (x < offset - slope * cut) return (1.0f - pow(10.0f, (neg_off - x) / a)) / scale;
    if (x > offset + slope * cut) return (pow(10.0f, (x - pos_off) / a) - 1.0f) / scale;
    return (x - offset) / slope;
  }
  case ColorGradingTransfer::AppleLog: {
    const float black = -0.05641088f, cut = 0.01f, a = 47.28711236f;
    if (encode) {
      float toe = max(x - black, 0.0f);
      return x < cut ? a * toe * toe : 0.08550479f * log2(x + 0.00964052f) + 0.69336945f;
    }
    const float log_cut = a * (cut - black) * (cut - black);
    return v < log_cut ? sqrt(v / a) + black : exp2((v - 0.69336945f) / 0.08550479f) - 0.00964052f;
  }
  case ColorGradingTransfer::DavinciIntermediate:
    return log2_curve(x, encode, 0.00262409f, 10.44426855f, 0.0f, 0.07329248f,
                      1.0f, 0.0075f, 7.0f * 0.07329248f);
  case ColorGradingTransfer::Pq: {
    const float m1 = 2610.0f / 16384.0f, m2 = 2523.0f / 32.0f, peak = 100.0f;
    const float c1 = 3424.0f / 4096.0f, c2 = 2413.0f / 128.0f, c3 = 2392.0f / 128.0f;
    if (encode) {
      float p = pow(min(v / peak, 1.0f), m1);
      return pow((c1 + c2 * p) / (1.0f + c3 * p), m2);
    }
    float p = pow(min(v, 1.0f), 1.0f / m2);
    return peak * pow(max(p - c1, 0.0f) / (c2 - c3 * p), 1.0f / m1);
  }
  case ColorGradingTransfer::Hlg: {
    const float a = 0.17883277f, b = 0.28466892f, c = 0.55991073f;
    if (encode) return v <= 1.0f / 12.0f ? sqrt(3.0f * v) : a * log(12.0f * v - b) + c;
    return v <= 0.5f ? v * v / 3.0f : (exp((v - c) / a) + b) / 12.0f;
  }
  default:
    return encode ? linear_to_srgb_ext(x) : srgb_to_linear_ext(x);
  }
}

// D65-adapted RGB->XYZ and XYZ->RGB rows, indexed by ColorGradingGamut (0..14).
static const float3 GAMUT_TO_XYZ[15][3] = {
  {float3(0.412390799f, 0.357584339f, 0.180480788f), float3(0.212639006f, 0.715168679f, 0.072192315f), float3(0.019330819f, 0.119194780f, 0.950532152f)},
  {float3(0.636958048f, 0.144616904f, 0.168880975f), float3(0.262700212f, 0.677998072f, 0.059301716f), float3(0.000000000f, 0.028072693f, 1.060985058f)},
  {float3(0.735275246f, 0.068609411f, 0.146571271f), float3(0.286694099f, 0.842979134f, -0.129673234f), float3(-0.079680857f, -0.347343217f, 1.516081825f)},
  {float3(0.606525608f, 0.220403697f, 0.123526623f), float3(0.267987410f, 0.832715756f, -0.100703166f), float3(-0.029447901f, -0.086643184f, 1.205148835f)},
  {float3(0.486570949f, 0.265667693f, 0.198217285f), float3(0.228974564f, 0.691738522f, 0.079286914f), float3(-0.000000000f, 0.045113382f, 1.043944369f)},
  {float3(0.938279849f, -0.004451446f, 0.016627524f), float3(0.337368891f, 0.729521567f, -0.066890457f), float3(0.001173951f, -0.003710706f, 1.091594506f)},
  {float3(0.652237542f, 0.128236136f, 0.169982249f), float3(0.267672180f, 0.674339989f, 0.057987831f), float3(-0.005381816f, 0.001369060f, 1.093070506f)},
  {float3(0.638007619f, 0.214703856f, 0.097744451f), float3(0.291953779f, 0.823841042f, -0.115794821f), float3(0.002798279f, -0.067034236f, 1.153293707f)},
  {float3(0.704858320f, 0.129760295f, 0.115837311f), float3(0.254524176f, 0.781477733f, -0.036001909f), float3(0.000000000f, 0.000000000f, 1.089057751f)},
  {float3(0.706482713f, 0.128801050f, 0.115172164f), float3(0.270979671f, 0.786606411f, -0.057586082f), float3(-0.009677845f, 0.004600037f, 1.094135559f)},
  {float3(0.599083921f, 0.248925516f, 0.102446490f), float3(0.215075820f, 0.885068502f, -0.100144322f), float3(-0.032065850f, -0.027658391f, 1.148781991f)},
  {float3(0.679644470f, 0.152211412f, 0.118600045f), float3(0.260685550f, 0.774894463f, -0.035580013f), float3(-0.009310198f, -0.004612467f, 1.102980416f)},
  {float3(0.716049647f, 0.129683478f, 0.104722803f), float3(0.261261358f, 0.869642146f, -0.130903503f), float3(-0.009676347f, -0.236481636f, 1.335215733f)},
  {float3(0.700622392f, 0.148774815f, 0.101058720f), float3(0.274118511f, 0.873631896f, -0.147750407f), float3(-0.098962913f, -0.137895325f, 1.325915989f)},
  {float3(0.651491480f, 0.221553113f, 0.077411334f), float3(0.270481290f, 0.816037259f, -0.086518549f), float3(-0.023363832f, -0.035087597f, 1.147509180f)},
};

static const float3 XYZ_TO_GAMUT[15][3] = {
  {float3(3.240969942f, -1.537383178f, -0.498610760f), float3(-0.969243636f, 1.875967502f, 0.041555057f), float3(0.055630080f, -0.203976959f, 1.056971514f)},
  {float3(1.716651188f, -0.355670784f, -0.253366281f), float3(-0.666684352f, 1.616481237f, 0.015768546f), float3(0.017639857f, -0.042770613f, 0.942103121f)},
  {float3(1.412806480f, -0.177523201f, -0.151770732f), float3(-0.486203277f, 1.290696427f, 0.157400615f), float3(-0.037139011f, 0.286376000f, 0.687679779f)},
  {float3(1.866398828f, -0.518411815f, -0.234623016f), float3(-0.600355297f, 1.378177543f, 0.176697431f), float3(0.002443543f, 0.086415509f, 0.836743515f)},
  {float3(2.493496912f, -0.931383618f, -0.402710784f), float3(-0.829488970f, 1.762664060f, 0.023624686f), float3(0.035845830f, -0.076172389f, 0.956884524f)},
  {float3(1.063495491f, 0.006408910f, -0.015806787f), float3(-0.492074128f, 1.368223407f, 0.091337088f), float3(-0.002816462f, 0.004644171f, 0.916418575f)},
  {float3(1.660585326f, -0.315295561f, -0.241509328f), float3(-0.659926063f, 1.608391470f, 0.017298595f), float3(0.009002569f, -0.003566876f, 0.913643313f)},
  {float3(1.789065551f, -0.482533864f, -0.200075793f), float3(-0.639848660f, 1.396399957f, 0.194432292f), float3(-0.041531546f, 0.082335374f, 0.878868480f)},
  {float3(1.509215472f, -0.250597345f, -0.168811475f), float3(-0.491545452f, 1.361245546f, 0.097282942f), float3(0.000000000f, 0.000000000f, 0.918224951f)},
  {float3(1.507399899f, -0.245822137f, -0.171611681f), float3(-0.518151727f, 1.355391241f, 0.125878668f), float3(0.015511698f, -0.007872771f, 0.911916366f)},
  {float3(1.846778969f, -0.525986123f, -0.210545211f), float3(-0.444153263f, 1.259442903f, 0.149399973f), float3(0.040855421f, 0.015640889f, 0.868207249f)},
  {float3(1.589011774f, -0.313204484f, -0.180964852f), float3(-0.534052910f, 1.396011433f, 0.102457671f), float3(0.011179449f, 0.003194128f, 0.905535356f)},
  {float3(1.489818275f, -0.260895902f, -0.142426522f), float3(-0.458166574f, 1.261627783f, 0.159623632f), float3(-0.070349668f, 0.221557667f, 0.776181604f)},
  {float3(1.516672042f, -0.281478048f, -0.146963633f), float3(-0.464917101f, 1.251423776f, 0.174884609f), float3(0.064849047f, 0.109139344f, 0.761414622f)},
  {float3(1.726843548f, -0.475385976f, -0.152336007f), float3(-0.570496229f, 1.386472841f, 0.143021507f), float3(0.017715188f, 0.032715348f, 0.872724284f)},
};

uint gamut_index(ColorGradingGamut gamut) { return uint(gamut) < 15u ? uint(gamut) : 0u; }

float3x3 grading_xyz_matrix(ColorGradingGamut gamut, bool inverse) {
  uint i = gamut_index(gamut);
  return inverse
      ? float3x3(XYZ_TO_GAMUT[i][0], XYZ_TO_GAMUT[i][1], XYZ_TO_GAMUT[i][2])
      : float3x3(GAMUT_TO_XYZ[i][0], GAMUT_TO_XYZ[i][1], GAMUT_TO_XYZ[i][2]);
}

float grading_luma(float3 rgb, ColorGradingGamut gamut) {
  return dot(rgb, GAMUT_TO_XYZ[gamut_index(gamut)][1]);
}

float3 grading_gamut(float3 rgb, ColorGradingGamut input, ColorGradingGamut output) {
  return input == output ? rgb : mul(grading_xyz_matrix(output, true), mul(grading_xyz_matrix(input, false), rgb));
}

float3 highlight_recovery_linear(float3 rgb, float strength, ColorGradingGamut gamut) {
  float s = clamp(strength, 0.0f, 1.0f);
  if (s <= 0.0001f) return rgb;
  float hi = max(rgb.x, max(rgb.y, rgb.z)), lo = min(rgb.x, min(rgb.y, rgb.z));
  float mid = rgb.x + rgb.y + rgb.z - hi - lo, knee = 0.78f;
  if (hi > knee) {
    float clip_t = clamp((hi - knee) / (1.0f - knee), 0.0f, 1.0f);
    float target_hi = hi + (hi - mid) * 0.35f * clip_t * s;
    float compressed_hi = knee + (1.0f - knee) * ((target_hi - knee) / ((target_hi - knee) + (1.0f - knee)));
    float3 recovered = rgb * (compressed_hi / max(hi, 1e-5f));
    float luma = grading_luma(recovered, gamut);
    float desat = clamp((hi - 0.88f) / 0.35f, 0.0f, 1.0f) * 0.65f * s;
    rgb = lerp(rgb, lerp(recovered, float3(luma), desat), s);
  }
  return max(rgb, float3(0.0f));
}

Color apply_cst_f32(Color value, ColorGradingTransfer input_transfer,
                    ColorGradingGamut input_gamut,
                    ColorGradingTransfer output_transfer,
                    ColorGradingGamut output_gamut) {
  if (input_transfer == output_transfer && input_gamut == output_gamut) {
    return value;
  }
  float3 lin = float3(grading_transfer(value.r, input_transfer, false),
                      grading_transfer(value.g, input_transfer, false),
                      grading_transfer(value.b, input_transfer, false));
  lin = grading_gamut(lin, input_gamut, output_gamut);
  float3 out_rgb = float3(grading_transfer(lin.x, output_transfer, true),
                          grading_transfer(lin.y, output_transfer, true),
                          grading_transfer(lin.z, output_transfer, true));
  return color_from_rgb(out_rgb, value.a);
}

Color apply_color_grading_f32(Color source, StructuredBuffer<uint> op_words, uint p) {
  float wb_r = asfloat(op_words[p + 0u]);
  float wb_g = asfloat(op_words[p + 1u]);
  float wb_b = asfloat(op_words[p + 2u]);
  float exposure = asfloat(op_words[p + 3u]);
  float highlight_recovery = asfloat(op_words[p + 4u]);
  float contrast = asfloat(op_words[p + 5u]);
  float midpoint = asfloat(op_words[p + 6u]);
  float highlights = asfloat(op_words[p + 7u]);
  float shadows = asfloat(op_words[p + 8u]);
  float saturation = asfloat(op_words[p + 9u]);
  float hue_shift = asfloat(op_words[p + 10u]);
  float vibrance = asfloat(op_words[p + 11u]);
  float3 lift = float3(asfloat(op_words[p + 12u]), asfloat(op_words[p + 13u]),
                       asfloat(op_words[p + 14u]));
  float lift_sat = asfloat(op_words[p + 15u]);
  float3 gamma = float3(asfloat(op_words[p + 16u]), asfloat(op_words[p + 17u]),
                        asfloat(op_words[p + 18u]));
  float gamma_sat = asfloat(op_words[p + 19u]);
  float3 gain = float3(asfloat(op_words[p + 20u]), asfloat(op_words[p + 21u]),
                       asfloat(op_words[p + 22u]));
  float gain_sat = asfloat(op_words[p + 23u]);
  float3 offset = float3(asfloat(op_words[p + 24u]), asfloat(op_words[p + 25u]),
                         asfloat(op_words[p + 26u]));
  float mix_amt = asfloat(op_words[p + 27u]);
  float hue_center = asfloat(op_words[p + 28u]);
  float hue_range = asfloat(op_words[p + 29u]);
  float luma_min = asfloat(op_words[p + 30u]);
  float luma_max = asfloat(op_words[p + 31u]);

  if (mix_amt <= 1e-4f) {
    return source;
  }

  float3 base = color_rgb(source);
  float3 rgb = base;

  // Linear-light exposure, white balance, and highlight recovery (preserving unclamped HDR headroom).
  if (abs(exposure) > 1e-4f || abs(wb_r - 1.0f) > 1e-4f || abs(wb_g - 1.0f) > 1e-4f ||
      abs(wb_b - 1.0f) > 1e-4f || highlight_recovery > 1e-4f) {
    float3 lin = float3(srgb_to_linear_ext(rgb.x), srgb_to_linear_ext(rgb.y),
                        srgb_to_linear_ext(rgb.z));
    lin = lin * exp2(clamp(exposure, -10.0f, 10.0f)) * float3(wb_r, wb_g, wb_b);
    lin = highlight_recovery_linear(lin, highlight_recovery, ColorGradingGamut::Rec709);
    rgb = float3(linear_to_srgb_ext(lin.x), linear_to_srgb_ext(lin.y),
                 linear_to_srgb_ext(lin.z));
  }

  // Lift / Gamma / Gain / Offset (DaVinci primary wheels).
  rgb = rgb * gain + (1.0f - rgb) * lift + offset;
  if (any(abs(gamma - float3(1.0f)) > 1e-4f)) {
    float3 inv_gamma = 1.0f / max(gamma, float3(0.05f));
    float3 a = abs(rgb);
    rgb = float3(
        a.x > 1e-7f ? (rgb.x < 0.0f ? -pow(a.x, inv_gamma.x) : pow(a.x, inv_gamma.x)) : 0.0f,
        a.y > 1e-7f ? (rgb.y < 0.0f ? -pow(a.y, inv_gamma.y) : pow(a.y, inv_gamma.y)) : 0.0f,
        a.z > 1e-7f ? (rgb.z < 0.0f ? -pow(a.z, inv_gamma.z) : pow(a.z, inv_gamma.z)) : 0.0f);
  }

  // Per-zone tonal saturation (Lift / Gamma / Gain left circular arcs).
  if (abs(lift_sat - 1.0f) > 1e-4f || abs(gamma_sat - 1.0f) > 1e-4f ||
      abs(gain_sat - 1.0f) > 1e-4f) {
    float luma = dot(rgb, float3(0.2126f, 0.7152f, 0.0722f));
    float l01 = saturate(luma);
    float w_lift = (1.0f - l01) * (1.0f - l01);
    float w_gain = l01 * l01;
    float w_gamma = max(1.0f - w_lift - w_gain, 0.0f);
    float zone_sat = lift_sat * w_lift + gamma_sat * w_gamma + gain_sat * w_gain;
    rgb = lerp(float3(luma), rgb, zone_sat);
  }

  // Contrast around midpoint pivot (unclamped for HDR headroom).
  float pivot = clamp(midpoint, 0.05f, 0.95f);
  rgb = (rgb - pivot) * clamp(contrast, 0.0f, 2.0f) + pivot;

  // Highlights & Shadows selective tonal curves.
  float hi_amt = clamp(highlights, -1.0f, 1.0f);
  if (abs(hi_amt) > 1e-4f) {
    float3 r01 = saturate(rgb);
    float3 m = clamp((r01 - pivot) / max(1.0f - pivot, 0.05f), 0.0f, 1.0f);
    rgb += hi_amt * 0.35f * m * m * (1.0f - r01);
  }
  float sh_amt = clamp(shadows, -1.0f, 1.0f);
  if (abs(sh_amt) > 1e-4f) {
    float3 r01 = saturate(rgb);
    float3 m = clamp((pivot - r01) / max(pivot, 0.05f), 0.0f, 1.0f);
    rgb += sh_amt * 0.35f * m * m * r01;
  }

  // Global saturation.
  float sat = clamp(saturation, 0.0f, 2.0f);
  if (abs(sat - 1.0f) > 1e-4f) {
    float luma = dot(rgb, float3(0.2126f, 0.7152f, 0.0722f));
    rgb = lerp(float3(luma), rgb, sat);
  }

  // Hue shift & vibrance.
  if (abs(hue_shift) > 1e-4f || abs(vibrance) > 1e-4f) {
    float3 hsv = rgb_to_hsv(max(rgb, float3(0.0f)));
    hsv.x += hue_shift;
    hsv.y = saturate(hsv.y * (1.0f + vibrance * (1.0f - hsv.y)));
    rgb = hsv_to_rgb(hsv);
  }

  // Qualifier mask & global grade mix (evaluated against base, preserving FP32 range).
  float weight = saturate(mix_amt);
  if (weight < 1.0f || hue_range < 1.0f || luma_min > 0.0f || luma_max < 1.0f) {
    if (hue_range < 1.0f) {
      float3 hsv = rgb_to_hsv(saturate(base));
      float dist = abs(rem_euclid(hsv.x - hue_center + 0.5f, 1.0f) - 0.5f);
      float radius = hue_range * 0.5f;
      weight *= (1.0f - smoothstep(radius * 0.8f, max(radius, 0.0001f), dist)) *
                smoothstep(0.0f, 0.02f, hsv.y);
    }
    float luma = dot(base, float3(0.2126f, 0.7152f, 0.0722f));
    if (luma_min > 0.0f) weight *= smoothstep(luma_min - 0.05f, luma_min, luma);
    if (luma_max < 1.0f) weight *= 1.0f - smoothstep(luma_max, luma_max + 0.05f, luma);
    rgb = lerp(base, rgb, weight);
  }

  return color_from_rgb(rgb, source.a);
}

void lut_1d_coords(float3 u, uint n, out uint3 i0, out uint3 i1, out float3 frac) {
  uint max_i = n - 1u;
  float3 coord = u * float(max_i);
  i0 = min(uint3(floor(coord)), uint3(max_i));
  i1 = min(i0 + 1u, uint3(max_i));
  frac = coord - float3(i0);
}

void tetrahedral_lut_coords(float3 u, uint n, out uint idx0, out uint idx1,
                            out uint idx2, out uint idx3, out float4 w) {
  uint max_i = n - 1u, n2 = n * n;
  float3 coord = clamp(u, 0.0f, 1.0f) * float(max_i);
  uint3 i0 = min(uint3(floor(coord)), uint3(max_i));
  uint3 i1 = min(i0 + 1u, uint3(max_i));
  float3 f = coord - float3(i0);
  idx0 = i0.z * n2 + i0.y * n + i0.x;
  idx3 = i1.z * n2 + i1.y * n + i1.x;
  if (f.y >= f.z && f.z >= f.x) {
    idx1 = i0.z * n2 + i1.y * n + i0.x; idx2 = i1.z * n2 + i1.y * n + i0.x;
    w = float4(1.0f - f.y, f.y - f.z, f.z - f.x, f.x);
  } else if (f.z > f.x && f.x > f.y) {
    idx1 = i1.z * n2 + i0.y * n + i0.x; idx2 = i1.z * n2 + i0.y * n + i1.x;
    w = float4(1.0f - f.z, f.z - f.x, f.x - f.y, f.y);
  } else if (f.z > f.y && f.y >= f.x) {
    idx1 = i1.z * n2 + i0.y * n + i0.x; idx2 = i1.z * n2 + i1.y * n + i0.x;
    w = float4(1.0f - f.z, f.z - f.y, f.y - f.x, f.x);
  } else if (f.x >= f.y && f.y > f.z) {
    idx1 = i0.z * n2 + i0.y * n + i1.x; idx2 = i0.z * n2 + i1.y * n + i1.x;
    w = float4(1.0f - f.x, f.x - f.y, f.y - f.z, f.z);
  } else if (f.y > f.x && f.x >= f.z) {
    idx1 = i0.z * n2 + i1.y * n + i0.x; idx2 = i0.z * n2 + i1.y * n + i1.x;
    w = float4(1.0f - f.y, f.y - f.x, f.x - f.z, f.z);
  } else {
    idx1 = i0.z * n2 + i0.y * n + i1.x; idx2 = i1.z * n2 + i0.y * n + i1.x;
    w = float4(1.0f - f.x, f.x - f.z, f.z - f.y, f.y);
  }
}

Color aces_tone_mapped(Color value) {
  float3 rgb = color_rgb(value);
  return color_from_rgb(clamp((rgb * (2.51f * rgb + 0.03f)) / (rgb * (2.43f * rgb + 0.59f) + 0.14f), 0.0f, 1.0f), value.a);
}

float linear_channel_to_srgb(float value) {
  return clamp(value <= 0.0031308f ? value * 12.92f : 1.055f * pow(value, 1.0f / 2.4f) - 0.055f, 0.0f, 1.0f);
}

Color linear_to_srgb(Color value) {
  return color(linear_channel_to_srgb(value.r), linear_channel_to_srgb(value.g),
               linear_channel_to_srgb(value.b), value.a);
}

float bt2020_luma(Color value) { return dot(color_rgb(value), float3(0.2627f, 0.6780f, 0.0593f)); }

float bt2020_ycbcr_distance(Color left, Color right) {
  float ll = bt2020_luma(left), rl = bt2020_luma(right), luma = ll - rl;
  float cb = (left.b - ll - (right.b - rl)) * 0.5315f;
  float cr = (left.r - ll - (right.r - rl)) * 0.6782f;
  float a = left.a - right.a;
  return sqrt(2.0f * luma * luma + cb * cb + cr * cr + a * a);
}

Color from_bt709_ycbcr(float luma, float cb, float cr, float alpha) {
  luma = max(luma - 0.0625f, 0.0f) * 1.1643835f;
  return color_from_rgb(clamp(float3(luma + 1.7927411f * cr,
                                     luma - 0.21324861f * cb - 0.53290933f * cr,
                                     luma + 2.1124017f * cb), 0.0f, 1.0f), alpha);
}

Color from_ycbcr(float luma, float2 chroma, int4 coefficients, bool full_range) {
  float4 m = float4(coefficients) / 65536.0f;
  luma = full_range ? luma : (luma - 16.0f / 255.0f) * (255.0f / 219.0f);
  chroma = (chroma - 128.0f / 255.0f) * (full_range ? 224.0f / 255.0f : 1.0f);
  return color_from_rgb(clamp(float3(luma + m.x * chroma.y,
                                     luma - m.z * chroma.x - m.w * chroma.y,
                                     luma + m.y * chroma.x), 0.0f, 1.0f), 1.0f);
}

uint3 to_bt709_ycbcr(Color value) {
  float3 rgb = color_rgb(value);
  float3 yuv = float3(
      16.0f + 219.0f * rec709_luma(value),
      128.0f + 224.0f * dot(rgb, float3(-0.114572f, -0.385428f, 0.5f)),
      128.0f + 224.0f * dot(rgb, float3(0.5f, -0.454153f, -0.045847f)));
  return uint3(clamp(yuv, 0.0f, 255.0f) + 0.5f);
}

float blend_luminosity(Color c) { return dot(color_rgb(c), float3(0.3f, 0.59f, 0.11f)); }
float blend_saturation(Color c) { return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b)); }

Color blend_clip(Color c) {
  float l = blend_luminosity(c), lo = min(c.r, min(c.g, c.b)), hi = max(c.r, max(c.g, c.b));
  float3 rgb = color_rgb(c);
  if (lo < 0.0f) rgb = l + (rgb - l) * (l / (l - lo));
  if (hi > 1.0f) rgb = l + (rgb - l) * ((1.0f - l) / (hi - l));
  return color_from_rgb(clamp(rgb, 0.0f, 1.0f), c.a);
}

Color blend_with_luminosity(Color c, float luminosity) {
  return blend_clip(color_from_rgb(color_rgb(c) + (luminosity - blend_luminosity(c)), c.a));
}

Color blend_with_saturation(Color c, float saturation) {
  float ch[3] = {c.r, c.g, c.b};
  uint lo = ch[0] <= ch[1] && ch[0] <= ch[2] ? 0u : (ch[1] <= ch[2] ? 1u : 2u);
  uint hi = ch[0] >= ch[1] && ch[0] >= ch[2] ? 0u : (ch[1] >= ch[2] ? 1u : 2u);
  if (lo == hi) return color(0.0f, 0.0f, 0.0f, c.a);
  float res[3] = {0.0f, 0.0f, 0.0f};
  if (ch[hi] > ch[lo]) {
    res[3u - lo - hi] = (ch[3u - lo - hi] - ch[lo]) * saturation / (ch[hi] - ch[lo]);
    res[hi] = saturation;
  }
  return color(res[0], res[1], res[2], c.a);
}

float color_burn(float s, float d) { return s <= 0.0f ? 0.0f : 1.0f - min((1.0f - d) / s, 1.0f); }
float color_dodge(float s, float d) { return s >= 1.0f ? 1.0f : min(d / (1.0f - s), 1.0f); }
float hard_light(float s, float d) { return s <= 0.5f ? 2.0f * s * d : 1.0f - 2.0f * (1.0f - s) * (1.0f - d); }
float vivid_light(float s, float d) { return s <= 0.5f ? color_burn(s * 2.0f, d) : color_dodge((s - 0.5f) * 2.0f, d); }

float blend_channel(float s, float d, LayerBlendMode mode) {
  switch (mode) {
  case LayerBlendMode::Darken: return min(s, d);
  case LayerBlendMode::Multiply: return s * d;
  case LayerBlendMode::ColorBurn: return color_burn(s, d);
  case LayerBlendMode::LinearBurn: return max(s + d - 1.0f, 0.0f);
  case LayerBlendMode::Lighten: return max(s, d);
  case LayerBlendMode::Screen: return s + d - s * d;
  case LayerBlendMode::ColorDodge: return color_dodge(s, d);
  case LayerBlendMode::Add: return min(s + d, 1.0f);
  case LayerBlendMode::Overlay: return hard_light(d, s);
  case LayerBlendMode::SoftLight: {
    if (s <= 0.5f) return d - (1.0f - 2.0f * s) * d * (1.0f - d);
    float curve = d <= 0.25f ? ((16.0f * d - 12.0f) * d + 4.0f) * d : sqrt(d);
    return d + (2.0f * s - 1.0f) * (curve - d);
  }
  case LayerBlendMode::HardLight: return hard_light(s, d);
  case LayerBlendMode::VividLight: return vivid_light(s, d);
  case LayerBlendMode::LinearLight: return clamp(d + 2.0f * s - 1.0f, 0.0f, 1.0f);
  case LayerBlendMode::PinLight: return s <= 0.5f ? min(d, s * 2.0f) : max(d, 2.0f * s - 1.0f);
  case LayerBlendMode::HardMix: return vivid_light(s, d) >= 0.5f ? 1.0f : 0.0f;
  case LayerBlendMode::Difference: return abs(d - s);
  case LayerBlendMode::Exclusion: return d + s - 2.0f * d * s;
  case LayerBlendMode::Subtract: return max(d - s, 0.0f);
  case LayerBlendMode::Divide: return s <= 0.0f ? 1.0f : min(d / s, 1.0f);
  case LayerBlendMode::Reflect: return s >= 1.0f ? 1.0f : min(d * d / (1.0f - s), 1.0f);
  default: return s;
  }
}

Color blend_rgb(Color source, Color destination, LayerBlendMode mode, bool clamp_rgb) {
  Color result;
  switch (mode) {
  case LayerBlendMode::Normal:
  case LayerBlendMode::PassThrough: result = source; break;
  case LayerBlendMode::Hue:
    result = blend_with_luminosity(blend_with_saturation(source, blend_saturation(destination)), blend_luminosity(destination));
    break;
  case LayerBlendMode::Saturation:
    result = blend_with_luminosity(blend_with_saturation(destination, blend_saturation(source)), blend_luminosity(destination));
    break;
  case LayerBlendMode::Color: result = blend_with_luminosity(source, blend_luminosity(destination)); break;
  case LayerBlendMode::Luminosity: result = blend_with_luminosity(destination, blend_luminosity(source)); break;
  case LayerBlendMode::DarkerColor:
    result = blend_luminosity(source) < blend_luminosity(destination) ? source : destination;
    break;
  case LayerBlendMode::LighterColor:
    result = blend_luminosity(source) > blend_luminosity(destination) ? source : destination;
    break;
  default:
    result = color(blend_channel(source.r, destination.r, mode),
                   blend_channel(source.g, destination.g, mode),
                   blend_channel(source.b, destination.b, mode), source.a);
    break;
  }
  return clamp_rgb ? color_from_rgb(clamp(color_rgb(result), 0.0f, 1.0f), result.a) : result;
}

float layer_opacity(float alpha, float opacity, LayerBlendMode mode, uint seed, uint index) {
  alpha *= clamp(opacity, 0.0f, 1.0f);
  if (mode == LayerBlendMode::Dissolve) {
    if (alpha <= 0.0f) return 0.0f;
    uint noise = seed ^ index * 0x9e3779b9u;
    noise ^= noise >> 16; noise *= 0x7feb352du;
    noise ^= noise >> 15; noise *= 0x846ca68bu;
    noise ^= noise >> 16;
    return float(noise) <= alpha * 4294967295.0f ? 1.0f : 0.0f;
  }
  return alpha;
}

Color blend_over(Color source, Color destination, LayerBlendMode mode, float source_alpha, bool clamp_rgb) {
  source_alpha = clamp(source_alpha, 0.0f, 1.0f);
  float output_alpha = source_alpha + destination.a * (1.0f - source_alpha);
  if (output_alpha <= F32_EPSILON) return color(0.0f, 0.0f, 0.0f, 0.0f);
  Color blended = blend_rgb(source, destination, mode, clamp_rgb);
  float3 rgb = ((1.0f - destination.a) * source_alpha * color_rgb(source) +
                (1.0f - source_alpha) * destination.a * color_rgb(destination) +
                source_alpha * destination.a * color_rgb(blended)) / output_alpha;
  return color_from_rgb(rgb, output_alpha);
}

[ForceInline]
float3 mat3_mul(Mat3 matrix, float3 value) {
  return matrix.x_axis * value.x + (matrix.y_axis * value.y + matrix.z_axis * value.z);
}

[ForceInline]
float2 center_px(uint w, uint h, Vec2 c) {
  return float2(c.x * float(w - 1u), c.y * float(h - 1u));
}

float2 vec2_value(Vec2 value) { return float2(value.x, value.y); }

[ForceInline]
float2 transform_point2(Mat3 t, float2 p) {
  return float2(t.x_axis.x * p.x + (t.y_axis.x * p.y + t.z_axis.x),
                t.x_axis.y * p.x + (t.y_axis.y * p.y + t.z_axis.y));
}

// Avoid passing a matrix field by pointer in generated WGSL (Naga SPIR-V).
[ForceInline]
bool projective_point(Mat3 t, float2 p, out float2 result) {
  result = float2(0.0f);
  float d = t.x_axis.z * p.x + (t.y_axis.z * p.y + t.z_axis.z);
  if (abs(d) <= F32_EPSILON) return false;
  result = transform_point2(t, p) / d;
  return true;
}

float perp_dot(float2 left, float2 right) { return left.x * right.y - left.y * right.x; }

bool inverse_bilinear_quad(Vec2 corners[4], float2 point, float2 initial, out float2 result) {
  result = float2(0.0f);
  float2 tl = vec2_value(corners[0]), tr = vec2_value(corners[1]);
  float2 br = vec2_value(corners[2]), bl = vec2_value(corners[3]);
  float2 h = tr - tl, v = bl - tl, diag = tl - tr + br - bl;
  float x = initial.x, y = initial.y;
  for (uint i = 0u; i < 6u; ++i) {
    float2 err = tl + h * x + v * y + diag * x * y - point;
    float2 dx = h + diag * y, dy = v + diag * x;
    float det = perp_dot(dx, dy);
    if (abs(det) <= 0.000001f) return false;
    x -= perp_dot(err, dy) / det;
    y -= perp_dot(dx, err) / det;
  }
  result = float2(x, y);
  return isfinite(x) && isfinite(y);
}

Color sample_premultiplied(StructuredBuffer<uint> input, uint width, uint height, float x,
                           float y) {
  uint max_x = width > 0u ? width - 1u : 0u;
  uint max_y = height > 0u ? height - 1u : 0u;
  x = clamp(x, 0.0f, float(max_x));
  y = clamp(y, 0.0f, float(max_y));
  uint x0 = uint(floor_f32(x)), y0 = uint(floor_f32(y));
  uint x1 = min(x0 + 1u, max_x), y1 = min(y0 + 1u, max_y);
  float fx = x - float(x0), fy = y - float(y0);
  Color tl = color_premultiply(color_from_rgba(input[y0 * width + x0])),
        tr = color_premultiply(color_from_rgba(input[y0 * width + x1])),
        bl = color_premultiply(color_from_rgba(input[y1 * width + x0])),
        br = color_premultiply(color_from_rgba(input[y1 * width + x1]));
  return color_lerp(color_lerp(tl, tr, fx), color_lerp(bl, br, fx), fy);
}

uint sample_bilinear_rgba(StructuredBuffer<uint> input, uint width, uint height, float x, float y) {
  return color_to_rgba(color_unpremultiply(sample_premultiplied(input, width, height, x, y)));
}

// The brightest channel keeps saturated lamps eligible for lens effects.
float highlight_weight(Color c, float threshold) {
  return smoothstep_exact(max(0.0f, threshold - 0.08f), min(1.0f, threshold + 0.08f), rec709_luma(c));
}

// Screen the light in premultiplied space so it can extend beyond an alpha edge.
uint optical_light(Color base, float3 emission, uint tint, float intensity) {
  Color dye = color_premultiply(color_from_rgba(tint));
  float3 light = 1.0f - exp(-emission * color_rgb(dye) * intensity);
  float coverage = max(light.r, max(light.g, light.b));
  if (coverage == 0.0f) return color_to_rgba(base);
  float alpha = base.a + coverage * (1.0f - base.a);
  float3 rgb = color_rgb(base) * base.a * (1.0f - light) + light;
  return color_to_rgba(color_from_rgb(rgb / alpha, alpha));
}
