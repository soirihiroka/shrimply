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

// The camera coefficients follow the OpenColorIO ACES studio transforms.
// Values are full-range normalized code values.
float grading_transfer(float x, ColorGradingTransfer transfer, bool encode) {
  float v = max(x, 0.0f);
  switch (transfer) {
  case ColorGradingTransfer::Linear:
    return x;
  case ColorGradingTransfer::Rec709:
    if (encode)
      return v < 0.018f ? 4.5f * v : 1.099f * pow(v, 0.45f) - 0.099f;
    return v < 0.081f ? v / 4.5f : pow((v + 0.099f) / 1.099f, 1.0f / 0.45f);
  case ColorGradingTransfer::Gamma22:
    return encode ? pow(v, 1.0f / 2.2f) : pow(v, 2.2f);
  case ColorGradingTransfer::Gamma24:
    return encode ? pow(v, 1.0f / 2.4f) : pow(v, 2.4f);
  case ColorGradingTransfer::RedLog3G10: {
    const float slope = 15.1927f;
    const float a = 0.224282f;
    const float b = 155.975327f;
    const float offset = 0.01f;
    if (encode) {
      float shifted = x + offset;
      return shifted < 0.0f ? shifted * slope : a * log10(1.0f + b * shifted);
    }
    return (x < 0.0f ? x / slope : (pow(10.0f, x / a) - 1.0f) / b) - offset;
  }
  case ColorGradingTransfer::BmdFilmGen5: {
    const float a = 0.08692876f;
    const float b = 0.0054940724f;
    const float c = 0.5300133f;
    const float slope = 8.283606f;
    const float offset = 0.09246575f;
    const float cut = 0.005f;
    if (encode)
      return x < cut ? slope * x + offset : a * log(x + b) + c;
    return x < slope * cut + offset ? (x - offset) / slope : exp((x - c) / a) - b;
  }
  case ColorGradingTransfer::BmdFilmGen4: {
    const float a = 0.156944f;
    const float b = 0.029400f;
    const float c = 0.626999f;
    const float cut = 0.005f;
    const float slope = a / (cut + b);
    const float log_cut = a * log(cut + b) + c;
    if (encode)
      return x < cut ? log_cut + slope * (x - cut) : a * log(x + b) + c;
    return x < log_cut ? cut + (x - log_cut) / slope : exp((x - c) / a) - b;
  }
  case ColorGradingTransfer::BmdExtendedVideo: {
    const float headroom = 1.10745f;
    const float shoulder = 0.40f;
    const float gamma = 0.85f;
    if (encode) {
      float powered = pow(v, gamma);
      return headroom * powered / (powered + shoulder);
    }
    return pow(shoulder * v / max(headroom - v, 1e-4f), 1.0f / gamma);
  }
  case ColorGradingTransfer::AcesCct: {
    const float cut = 0.0078125f;
    const float slope = 10.54023774f;
    const float offset = 0.0729055342f;
    if (encode)
      return x <= cut ? slope * x + offset : (log2(x) + 9.72f) / 17.52f;
    return x <= slope * cut + offset ? (x - offset) / slope : exp2(x * 17.52f - 9.72f);
  }
  case ColorGradingTransfer::ArriLogC3: {
    const float cut = 0.010591f;
    const float a = 5.555556f;
    const float b = 0.052272f;
    const float c = 0.247190f;
    const float d = 0.385537f;
    const float slope = 5.367655f;
    const float offset = 0.092809f;
    if (encode)
      return x <= cut ? slope * x + offset : c * log10(a * x + b) + d;
    return x <= slope * cut + offset ? (x - offset) / slope : (pow(10.0f, (x - d) / c) - b) / a;
  }
  case ColorGradingTransfer::ArriLogC4: {
    const float a = (262144.0f - 16.0f) / 117.45f;
    const float b = (1023.0f - 95.0f) / 1023.0f;
    const float c = 95.0f / 1023.0f;
    const float toe = exp2(6.0f - 14.0f * c / b);
    const float cut = (toe - 64.0f) / a;
    const float span = 14.0f * log(2.0f) * toe / (a * b);
    if (encode)
      return x < cut ? (x - cut) / span : (log2(a * x + 64.0f) - 6.0f) * b / 14.0f + c;
    return x < 0.0f ? x * span + cut : (exp2(14.0f * (x - c) / b + 6.0f) - 64.0f) / a;
  }
  case ColorGradingTransfer::SonySLog3: {
    const float cut = 0.01125f;
    const float black = 95.0f / 1023.0f;
    const float log_cut = 171.2102946929f / 1023.0f;
    const float gray = 420.0f / 1023.0f;
    const float slope = (log_cut - black) / cut;
    const float a = 261.5f / 1023.0f;
    if (encode)
      return x < cut ? black + slope * x : gray + a * log10((x + 0.01f) / 0.19f);
    return x < log_cut ? (x - black) / slope : 0.19f * pow(10.0f, (x - gray) / a) - 0.01f;
  }
  case ColorGradingTransfer::PanasonicVLog: {
    const float cut = 0.01f;
    const float a = 0.241514f;
    const float b = 0.00873f;
    const float c = 0.598206f;
    const float slope = 5.6f;
    const float offset = 0.125f;
    if (encode)
      return x < cut ? slope * x + offset : a * log10(x + b) + c;
    return x < slope * cut + offset ? (x - offset) / slope : pow(10.0f, (x - c) / a) - b;
  }
  case ColorGradingTransfer::CanonLog2: {
    const float scale = 87.099375f / 0.9f;
    const float a = 0.24136077f;
    const float offset = 0.092864125f;
    if (encode)
      return offset + sign(x) * a * log10(1.0f + scale * abs(x));
    return sign(x - offset) * (pow(10.0f, abs(x - offset) / a) - 1.0f) / scale;
  }
  case ColorGradingTransfer::CanonLog3: {
    const float scale = 14.98325f / 0.9f;
    const float a = 0.36726845f;
    const float negative_offset = 0.12783901f;
    const float positive_offset = 0.12240537f;
    const float slope = 1.9754798f;
    const float offset = 0.12512219f;
    const float cut = 0.014f * 0.9f;
    if (encode) {
      if (x < -cut)
        return negative_offset - a * log10(1.0f - scale * x);
      if (x > cut)
        return positive_offset + a * log10(1.0f + scale * x);
      return slope * x + offset;
    }
    if (x < offset - slope * cut)
      return (1.0f - pow(10.0f, (negative_offset - x) / a)) / scale;
    if (x > offset + slope * cut)
      return (pow(10.0f, (x - positive_offset) / a) - 1.0f) / scale;
    return (x - offset) / slope;
  }
  case ColorGradingTransfer::AppleLog: {
    const float black = -0.05641088f;
    const float cut = 0.01f;
    const float a = 47.28711236f;
    const float b = 0.00964052f;
    const float c = 0.08550479f;
    const float d = 0.69336945f;
    if (encode) {
      float toe = max(x - black, 0.0f);
      return x < cut ? a * toe * toe : c * log2(x + b) + d;
    }
    const float log_cut = a * (cut - black) * (cut - black);
    return v < log_cut ? sqrt(v / a) + black : exp2((v - d) / c) - b;
  }
  case ColorGradingTransfer::DavinciIntermediate: {
    const float slope = 10.44426855f;
    const float cut = 0.00262409f;
    const float a = 0.0075f;
    const float b = 7.0f;
    const float c = 0.07329248f;
    if (encode)
      return x <= cut ? x * slope : (log2(x + a) + b) * c;
    return x <= cut * slope ? x / slope : exp2(x / c - b) - a;
  }
  case ColorGradingTransfer::Pq: {
    const float m1 = 2610.0f / 16384.0f;
    const float m2 = 2523.0f / 32.0f;
    const float c1 = 3424.0f / 4096.0f;
    const float c2 = 2413.0f / 128.0f;
    const float c3 = 2392.0f / 128.0f;
    // Linear 1.0 represents 100 cd/m². ST 2084 tops out at 10,000 cd/m².
    const float peak = 100.0f;
    if (encode) {
      float p = pow(min(v / peak, 1.0f), m1);
      return pow((c1 + c2 * p) / (1.0f + c3 * p), m2);
    }
    float p = pow(min(v, 1.0f), 1.0f / m2);
    return peak * pow(max(p - c1, 0.0f) / (c2 - c3 * p), 1.0f / m1);
  }
  case ColorGradingTransfer::Hlg: {
    const float a = 0.17883277f;
    const float b = 0.28466892f;
    const float c = 0.55991073f;
    if (encode)
      return v <= 1.0f / 12.0f ? sqrt(3.0f * v) : a * log(12.0f * v - b) + c;
    return v <= 0.5f ? v * v / 3.0f : (exp((v - c) / a) + b) / 12.0f;
  }
  default:
    return encode ? linear_channel_to_srgb(v) : srgb_to_linear_channel(v);
  }
}

// D65-adapted RGB/XYZ matrices derived from published primaries (Bradford for other white points).
// Camera primaries match the OpenColorIO ACES studio config, with Blackmagic matching the BRAW decoder.
float3x3 grading_xyz_matrix(ColorGradingGamut gamut, bool inverse) {
  switch (gamut) {
  case ColorGradingGamut::Rec2020:
    if (inverse)
      return float3x3(
        1.716651188f, -0.355670784f, -0.253366281f,
        -0.666684352f, 1.616481237f, 0.015768546f,
        0.017639857f, -0.042770613f, 0.942103121f);
    return float3x3(
        0.636958048f, 0.144616904f, 0.168880975f,
        0.262700212f, 0.677998072f, 0.059301716f,
        0.000000000f, 0.028072693f, 1.060985058f);
  case ColorGradingGamut::RedWideGamutRgb:
    if (inverse)
      return float3x3(
        1.412806480f, -0.177523201f, -0.151770732f,
        -0.486203277f, 1.290696427f, 0.157400615f,
        -0.037139011f, 0.286376000f, 0.687679779f);
    return float3x3(
        0.735275246f, 0.068609411f, 0.146571271f,
        0.286694099f, 0.842979134f, -0.129673234f,
        -0.079680857f, -0.347343217f, 1.516081825f);
  case ColorGradingGamut::BmdWideGamutGen5:
    if (inverse)
      return float3x3(
        1.866398828f, -0.518411815f, -0.234623016f,
        -0.600355297f, 1.378177543f, 0.176697431f,
        0.002443543f, 0.086415509f, 0.836743515f);
    return float3x3(
        0.606525608f, 0.220403697f, 0.123526623f,
        0.267987410f, 0.832715756f, -0.100703166f,
        -0.029447901f, -0.086643184f, 1.205148835f);
  case ColorGradingGamut::P3D65:
    if (inverse)
      return float3x3(
        2.493496912f, -0.931383618f, -0.402710784f,
        -0.829488970f, 1.762664060f, 0.023624686f,
        0.035845830f, -0.076172389f, 0.956884524f);
    return float3x3(
        0.486570949f, 0.265667693f, 0.198217285f,
        0.228974564f, 0.691738522f, 0.079286914f,
        -0.000000000f, 0.045113382f, 1.043944369f);
  case ColorGradingGamut::AcesAp0:
    if (inverse)
      return float3x3(
        1.063495491f, 0.006408910f, -0.015806787f,
        -0.492074128f, 1.368223407f, 0.091337088f,
        -0.002816462f, 0.004644171f, 0.916418575f);
    return float3x3(
        0.938279849f, -0.004451446f, 0.016627524f,
        0.337368891f, 0.729521567f, -0.066890457f,
        0.001173951f, -0.003710706f, 1.091594506f);
  case ColorGradingGamut::AcesAp1:
    if (inverse)
      return float3x3(
        1.660585326f, -0.315295561f, -0.241509328f,
        -0.659926063f, 1.608391470f, 0.017298595f,
        0.009002569f, -0.003566876f, 0.913643313f);
    return float3x3(
        0.652237542f, 0.128236136f, 0.169982249f,
        0.267672180f, 0.674339989f, 0.057987831f,
        -0.005381816f, 0.001369060f, 1.093070506f);
  case ColorGradingGamut::ArriWideGamut3:
    if (inverse)
      return float3x3(
        1.789065551f, -0.482533864f, -0.200075793f,
        -0.639848660f, 1.396399957f, 0.194432292f,
        -0.041531546f, 0.082335374f, 0.878868480f);
    return float3x3(
        0.638007619f, 0.214703856f, 0.097744451f,
        0.291953779f, 0.823841042f, -0.115794821f,
        0.002798279f, -0.067034236f, 1.153293707f);
  case ColorGradingGamut::ArriWideGamut4:
    if (inverse)
      return float3x3(
        1.509215472f, -0.250597345f, -0.168811475f,
        -0.491545452f, 1.361245546f, 0.097282942f,
        0.000000000f, 0.000000000f, 0.918224951f);
    return float3x3(
        0.704858320f, 0.129760295f, 0.115837311f,
        0.254524176f, 0.781477733f, -0.036001909f,
        0.000000000f, 0.000000000f, 1.089057751f);
  case ColorGradingGamut::SonySGamut3:
    if (inverse)
      return float3x3(
        1.507399899f, -0.245822137f, -0.171611681f,
        -0.518151727f, 1.355391241f, 0.125878668f,
        0.015511698f, -0.007872771f, 0.911916366f);
    return float3x3(
        0.706482713f, 0.128801050f, 0.115172164f,
        0.270979671f, 0.786606411f, -0.057586082f,
        -0.009677845f, 0.004600037f, 1.094135559f);
  case ColorGradingGamut::SonySGamut3Cine:
    if (inverse)
      return float3x3(
        1.846778969f, -0.525986123f, -0.210545211f,
        -0.444153263f, 1.259442903f, 0.149399973f,
        0.040855421f, 0.015640889f, 0.868207249f);
    return float3x3(
        0.599083921f, 0.248925516f, 0.102446490f,
        0.215075820f, 0.885068502f, -0.100144322f,
        -0.032065850f, -0.027658391f, 1.148781991f);
  case ColorGradingGamut::PanasonicVGamut:
    if (inverse)
      return float3x3(
        1.589011774f, -0.313204484f, -0.180964852f,
        -0.534052910f, 1.396011433f, 0.102457671f,
        0.011179449f, 0.003194128f, 0.905535356f);
    return float3x3(
        0.679644470f, 0.152211412f, 0.118600045f,
        0.260685550f, 0.774894463f, -0.035580013f,
        -0.009310198f, -0.004612467f, 1.102980416f);
  case ColorGradingGamut::CanonCinemaGamut:
    if (inverse)
      return float3x3(
        1.489818275f, -0.260895902f, -0.142426522f,
        -0.458166574f, 1.261627783f, 0.159623632f,
        -0.070349668f, 0.221557667f, 0.776181604f);
    return float3x3(
        0.716049647f, 0.129683478f, 0.104722803f,
        0.261261358f, 0.869642146f, -0.130903503f,
        -0.009676347f, -0.236481636f, 1.335215733f);
  case ColorGradingGamut::DavinciWideGamut:
    if (inverse)
      return float3x3(
        1.516672042f, -0.281478048f, -0.146963633f,
        -0.464917101f, 1.251423776f, 0.174884609f,
        0.064849047f, 0.109139344f, 0.761414622f);
    return float3x3(
        0.700622392f, 0.148774815f, 0.101058720f,
        0.274118511f, 0.873631896f, -0.147750407f,
        -0.098962913f, -0.137895325f, 1.325915989f);
  case ColorGradingGamut::AppleWideGamut:
    if (inverse)
      return float3x3(
        1.726843548f, -0.475385976f, -0.152336007f,
        -0.570496229f, 1.386472841f, 0.143021507f,
        0.017715188f, 0.032715348f, 0.872724284f);
    return float3x3(
        0.651491480f, 0.221553113f, 0.077411334f,
        0.270481290f, 0.816037259f, -0.086518549f,
        -0.023363832f, -0.035087597f, 1.147509180f);
  default:
    if (inverse)
      return float3x3(
        3.240969942f, -1.537383178f, -0.498610760f,
        -0.969243636f, 1.875967502f, 0.041555057f,
        0.055630080f, -0.203976959f, 1.056971514f);
    return float3x3(
        0.412390799f, 0.357584339f, 0.180480788f,
        0.212639006f, 0.715168679f, 0.072192315f,
        0.019330819f, 0.119194780f, 0.950532152f);
  }
}

float grading_luma(float3 rgb, ColorGradingGamut gamut) {
  return dot(rgb, grading_xyz_matrix(gamut, false)[1]);
}

float3 grading_gamut(float3 rgb, ColorGradingGamut input, ColorGradingGamut output) {
  if (input == output)
    return rgb;
  return mul(grading_xyz_matrix(output, true), mul(grading_xyz_matrix(input, false), rgb));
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
      grading_transfer(value.r, s.input_transfer, false),
      grading_transfer(value.g, s.input_transfer, false),
      grading_transfer(value.b, s.input_transfer, false));
}

float3 grading_encode(float3 lin, ColorGradingSettings s) {
  return float3(
      grading_transfer(lin.x, s.output_transfer, true),
      grading_transfer(lin.y, s.output_transfer, true),
      grading_transfer(lin.z, s.output_transfer, true));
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
  rgb = (rgb - pivot) * contrast + pivot;
  if (s.lut_size == 0u || s.lut_before_grade != 0u)
    rgb = saturate(rgb);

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

float3 color_grade_lut_input(Color source, ColorGradingSettings settings) {
  return settings.lut_before_grade != 0u
      ? float3(source.r, source.g, source.b)
      : color_grade_pre_lut(source, settings);
}

Color color_grade_lut_finish(Color source, float3 rgb, ColorGradingSettings settings) {
  if (settings.lut_before_grade != 0u) {
    source = color(rgb.r, rgb.g, rgb.b, source.a);
    rgb = color_grade_pre_lut(source, settings);
  }
  return color_grade_finish(source, rgb, settings);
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
