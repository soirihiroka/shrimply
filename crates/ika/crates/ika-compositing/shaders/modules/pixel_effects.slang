import color;
import common;
import ika_types;

Color invert_color(Color c, float amount) {
  return color(c.r + (1.0f - 2.0f * c.r) * amount,
               c.g + (1.0f - 2.0f * c.g) * amount,
               c.b + (1.0f - 2.0f * c.b) * amount, c.a);
}

Color posterize_color(Color c, float levels) {
  float n = max(rust_round(levels) - 1.0f, 1.0f);
  return color(rust_round(c.r * n) / n, rust_round(c.g * n) / n,
               rust_round(c.b * n) / n, c.a);
}

Color mix_channels(Color c, Mat3 matrix) {
  float3 mixed = mat3_mul(matrix, float3(c.r, c.g, c.b));
  return color(mixed.x, mixed.y, mixed.z, c.a);
}

Color duotone_color(Color c, Color shadow, Color highlight) {
  return color_with_alpha(color_lerp(shadow, highlight, rec709_luma(c)), c.a);
}

Color threshold_color(Color c, float threshold, Color low, Color high) {
  return color_with_alpha(rec709_luma(c) >= threshold ? high : low, c.a);
}
