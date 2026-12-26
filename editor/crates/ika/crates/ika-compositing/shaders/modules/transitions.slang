import abi;
import color;
import common;
import math;
import noise_bits;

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
  uint hash = (x / grain) * PIXEL_X_STRIDE ^ (y / grain) * PIXEL_Y_STRIDE ^ 19u;
  hash ^= hash >> 13;
  hash *= MURMUR3_FIRST_MULTIPLIER;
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

// Distance in cells, measured in the same units as each shape's horizontal radius.
float grid_distance(float2 delta, GridShape shape) {
  float2 d = abs(delta);
  if (shape == GridShape::Square) return max(d.x, d.y);
  if (shape == GridShape::Diamond) return d.x + d.y;
  if (shape == GridShape::Hexagon) return max(d.x, (d.x + sqrt(3.0f) * d.y) * 0.5f);
  return length(d);
}

// The last gap closes halfway between two centers in a row, where their
// boundaries meet one from the other row. The nearer row shift is symmetric.
float grid_cover_radius(float offset, GridShape shape) {
  float shift = min(offset, 1.0f - offset);
  if (shape == GridShape::Square) return 0.5f;
  if (shape == GridShape::Diamond) return 1.0f - 0.5f * shift;
  if (shape == GridShape::Hexagon) return (1.0f - shift + sqrt(3.0f)) * 0.25f;
  return length(float2(0.5f, (1.0f - shift * (1.0f - shift)) * 0.5f));
}

float grid_alpha(float2 point, float2 size, float visibility, VisualTransitionMaskParams params) {
  if (visibility <= 0.0f || visibility >= 1.0f) return visibility;
  float spacing = float(params.grain_size);
  float2 origin = vec2_value(params.center);
  float2 position = (point - origin) / spacing;
  float2 middle = (size * 0.5f - origin) / spacing;
  float2 projection = float2(0.0f, 0.0f);
  float stagger = 0.0f;
  float2 direction = vec2_value(params.grid_direction);
  float strength = length(direction);
  if (strength > 0.0f) {
    float span = dot(size / spacing, abs(direction));
    projection = direction / span;
    // At full strength a shape still spends about one grid cell of the sweep resizing.
    stagger = strength * span / (span + abs(direction.x) + abs(direction.y));
  }
  float row_offset = params.line_variation;
  float radius = grid_cover_radius(row_offset, params.grid_shape);
  float midpoint = params.grid_midpoint_radius;
  int row = int(floor_f32(position.y));
  for (int r = row; r <= row + 1; r++) {
    float shift = (r & 1) != 0 ? row_offset : 0.0f;
    float column = floor_f32(position.x - shift) + shift;
    for (int c = 0; c < 2; c++) {
      float2 center = float2(column + float(c), float(r));
      float2 delta = position - center;
      float phase = clamp(dot(center - middle, projection) + 0.5f, 0.0f, 1.0f);
      float progress = clamp((visibility - stagger * phase) / (1.0f - stagger), 0.0f, 1.0f);
      if (progress <= 0.0f) continue;
      float growth = lerp(progress, smoothstep_exact(0.0f, 1.0f, progress), params.softness);
      // Map half growth to the chosen radius while preserving both endpoints.
      float scaled = growth * midpoint;
      float weight = scaled + (1.0f - growth) * (1.0f - midpoint);
      if (grid_distance(delta, params.grid_shape) * weight <= radius * scaled) return 1.0f;
    }
  }
  return 0.0f;
}

struct FoldSample {
  uint2 pixel;
  float shade;
  float coverage;
};

FoldSample triangular_fold(float x, float y, uint width, uint height,
                           float visibility, float angle_degrees, float depth, uint fold_size) {
  float2 size = float2(max(width, 1u), max(height, 1u));
  if (visibility >= 0.9999f) return {uint2(x, y), 1.0f, 1.0f};
  float cell_size = float(max(fold_size, 1u));
  int2 cell = int2(floor_f32(x / cell_size), floor_f32(y / cell_size));
  float2 origin = float2(cell) * cell_size;
  float2 uv = clamp((float2(x, y) - origin) / cell_size, float2(0.0f), float2(1.0f));
  float sweep = sweep_position(origin + cell_size * 0.5f, size, angle_degrees);
  bool backslash = ((cell.x + cell.y) & 1) == 0;
  float diagonal = backslash ? uv.x - uv.y : uv.x + uv.y - 1.0f;
  float delay = min(clamp(sweep, 0.0f, 1.0f) * 0.55f + hash_unit(cell.x, cell.y, 29u) * 0.14f +
                        (diagonal >= 0.0f ? 0.07f : 0.0f), 0.82f);
  float progress = clamp((visibility - delay) / max(1.0f - delay, 0.00001f), 0.0f, 1.0f);
  if (progress <= 0.0f) return {uint2(0u), 0.0f, 0.0f};
  float fold = smoothstep_exact(0.0f, 1.0f, progress);
  float dist = abs(diagonal);
  if (dist > fold) return {uint2(0u), 0.0f, 0.0f};
  float adj = (diagonal / max(fold, 0.0001f) - diagonal) * 0.5f;
  float2 src_uv = clamp(float2(uv.x + adj, backslash ? uv.y - adj : uv.y + adj), float2(0.0f), float2(1.0f));
  uint2 src = uint2(clamp(origin + src_uv * cell_size, float2(0.0f), size - 1.0f));
  float fh = max(sin_f32(fold * PI), 0.0f) * clamp(depth, 0.0f, 1.0f);
  float crease = 1.0f - smoothstep_exact(0.0f, 0.045f, dist);
  float moving = smoothstep_exact(max(fold - 0.08f, 0.0f), fold, dist);
  float shade = clamp(1.0f + ((diagonal >= 0.0f ? 0.34f : -0.221f) + crease * 0.22f - moving * 0.42f) * fh,
                      0.28f, 1.55f);
  float coverage = 1.0f - smoothstep_exact(max(fold - 0.025f, 0.0f), fold + 0.00001f, dist);
  return {src, shade, coverage};
}

float transition_alpha(float x, float y, uint width, uint height, VisualTransitionMaskParams params) {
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
  else if (params.kind == VisualTransitionMaskKind::Grid)
    alpha = grid_alpha(float2(x + 0.5f, y + 0.5f), float2(float(width), float(height)), visibility, params);
  else
    alpha = streak_wipe_alpha(
        float2(x + 0.5f, y + 0.5f), float2(float(max(width, 1u)), float(max(height, 1u))),
        visibility, params.angle_degrees, float(params.grain_size), params.line_variation, params.softness);
  return alpha;
}
