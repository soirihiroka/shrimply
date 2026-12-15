import math;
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

[ForceInline]
Color mix_channels(Color c, Mat3 matrix) {
  float3 mixed = mat3_mul(matrix, float3(c.r, c.g, c.b));
  return color(mixed.x, mixed.y, mixed.z, c.a);
}

[ForceInline]
Color duotone_color(Color c, Color shadow, Color highlight) {
  return color_with_alpha(color_lerp(shadow, highlight, rec709_luma(c)), c.a);
}

[ForceInline]
Color threshold_color(Color c, float threshold, Color low, Color high) {
  return color_with_alpha(rec709_luma(c) >= threshold ? high : low, c.a);
}

[ForceInline]
Color chroma_key_color(Color value, Color key_color, float similarity, float softness, float spill) {
  float3 src_rgb = float3(value.r, value.g, value.b);
  float3 key_rgb = float3(key_color.r, key_color.g, key_color.b);
  float keep = smoothstep_exact(
      similarity, similarity + max(softness, 0.00001f),
      length(src_rgb - key_rgb) / 1.7320508f);
  float key_max = max(key_rgb.x, max(key_rgb.y, key_rgb.z));
  float key_min = min(key_rgb.x, min(key_rgb.y, key_rgb.z));
  float3 key = (key_rgb - key_min) / max(key_max - key_min, 0.00001f);
  float proj = dot(src_rgb, key) / max(dot(key, key), 0.00001f);
  float removal = max(proj, 0.0f) * clamp(spill, 0.0f, 1.0f) * (1.0f - keep);
  float3 rgb = max(src_rgb - key * removal, float3(0.0f));
  return color(rgb.x, rgb.y, rgb.z, value.a * keep);
}

Color luma_key_color(Color value, float threshold, float softness, uint invert) {
  float half_soft = max(softness, 0.00001f) * 0.5f;
  float keep = smoothstep_exact(threshold - half_soft, threshold + half_soft, rec709_luma(value));
  if (invert != 0u) keep = 1.0f - keep;
  return color_with_alpha(value, value.a * keep);
}

Color vignette_color(Color c, uint2 pixel, uint width, uint height,
                     float amount, float midpoint, float softness) {
  float x = float(pixel.x) / float(max(width, 1u)) * 2.0f - 1.0f;
  float y = float(pixel.y) / float(max(height, 1u)) * 2.0f - 1.0f;
  float distance = sqrt(x * x + y * y) / SQRT_2;
  float edge = smoothstep_exact(clamp(midpoint, 0.0f, 1.0f),
                                clamp(midpoint + softness, 0.00001f, 1.00001f),
                                distance);
  float shade = 1.0f - clamp(amount, 0.0f, 1.0f) * edge;
  return color(c.r * shade, c.g * shade, c.b * shade, c.a);
}
