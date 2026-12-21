import abi;
import color;
import common;
import math;

// Coordinates for an optical element are isotropic even on a non-square canvas.
float2 optical_offset(uint i, uint w, uint h, Vec2 center) {
  return float2(i % w, i / w) - center_px(w, h, center);
}

float2 optical_axis(float angle) { return float2(cos(angle), sin(angle)); }

// A ghost is a faint image of the aperture along the source/optical-axis line.
// The coatings spread its RGB rims over slightly different radii.
float3 lens_ghost(float2 offset, float radius) {
  float3 edge = length(offset) / radius - float3(0.96f, 1.0f, 1.04f);
  float3 body = saturate(0.5f - edge * 8.0f);
  return 0.12f * body + 0.32f * exp(-edge * edge * 150.0f);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void lens_flare(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                uniform Vec2 center, uniform float scale, uniform float intensity,
                uniform float ghosts, uniform uint tint, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  if (scale <= 0.0f || intensity <= 0.0f) { out[i] = input[i]; return; }
  float unit = float(min(w, h)) * scale;
  float2 p = optical_offset(i, w, h, center) / unit;
  float2 axis = (float2(w - 1u, h - 1u) * 0.5f - center_px(w, h, center)) / unit;
  float r = length(p);
  float core = 5.0f / (1.0f + 18000.0f * r * r);
  float haze = 0.65f * exp(-11.0f * r);
  float streak = exp(-6.0f * abs(p.x) - 330.0f * abs(p.y));
  float3 reflection =
      lens_ghost(p - 0.55f * axis, 0.035f) * float3(0.4f, 0.8f, 1.0f)
    + lens_ghost(p - 0.81f * axis, 0.012f)
    + lens_ghost(p - 1.24f * axis, 0.055f) * float3(0.5f, 1.0f, 0.65f)
    + lens_ghost(p - 1.76f * axis, 0.09f) * float3(1.0f, 0.45f, 0.25f)
    + lens_ghost(p - 2.18f * axis, 0.16f) * float3(0.25f, 0.6f, 1.0f);
  float3 light = core + haze + streak + ghosts * reflection;
  out[i] = optical_light(color_from_rgba(input[i]), light, tint, intensity);
}

// Extract highlights before interpolation so subpixel sampling cannot drop
// an isolated bright pixel below the threshold.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void lens_highlights(StructuredBuffer<uint> input, RWStructuredBuffer<uint> out,
                     uniform BufferIndex out_len, uniform float threshold, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  Color c = color_from_rgba(input[i]);
  out[i] = color_to_rgba(color_with_alpha(c, c.a * highlight_weight(c, threshold)));
}

float3 bright_sample(StructuredBuffer<uint> highlights, uint w, uint h, float2 pos) {
  if (any(pos < 0.0f) || any(pos > float2(w - 1u, h - 1u))) return float3(0.0f);
  return color_rgb(sample_premultiplied(highlights, w, h, pos.x, pos.y));
}

// A single bidirectional axis gives an anamorphic streak. Distributing the
// axes over half a turn yields symmetric diffraction spikes.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void diffraction(StructuredBuffer<uint> input, StructuredBuffer<uint> highlights,
                uniform uint width, uniform uint height,
                 RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                 uniform float radius, uniform float angle,
                 uniform uint axes, uniform float intensity, uniform uint tint,
                 uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  if (radius <= 0.0f || intensity <= 0.0f) { out[i] = input[i]; return; }
  float2 p = float2(i % width, i / width);
  float3 light = float3(0.0f);
  uint steps = uint(ceil(radius));
  for (uint axis = 0; axis < axes; ++axis) {
    float2 direction = optical_axis(angle + PI * float(axis) / float(axes));
    for (uint j = 0; j < steps; ++j) {
      float distance = float(j) + 0.5f;
      float taper = saturate(1.0f - distance / (radius + 0.5f));
      float2 delta = direction * distance;
      light += (bright_sample(highlights, width, height, p + delta)
              + bright_sample(highlights, width, height, p - delta)) * (taper * taper);
    }
  }
  // Each half-ray integrates a quadratic taper (area radius / 3).
  // A wider spread or more ray pairs should not brighten a flat field.
  float energy = 1.5f * intensity * min(radius, 1.0f) / (max(radius, 1.0f) * float(axes));
  out[i] = optical_light(color_from_rgba(input[i]), light, tint, energy);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void light_rays(StructuredBuffer<uint> input, StructuredBuffer<uint> highlights,
                uniform uint width, uniform uint height,
                RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                uniform Vec2 center, uniform float reach,
                uniform float intensity, uniform uint samples, uniform uint tint,
                uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  if (reach <= 0.0f || intensity <= 0.0f) { out[i] = input[i]; return; }
  float2 p = float2(i % width, i / width);
  float2 ray = (center_px(width, height, center) - p) * reach;
  float3 light = float3(0.0f);
  // Stratification breaks up the bands of a long radial integration.
  float jitter = hash_unit(int(i % width), int(i / width), 0u);
  for (uint j = 0; j < samples; ++j) {
    float t = (float(j) + jitter) / float(samples);
    light += bright_sample(highlights, width, height, p + t * ray) * (1.0f - t);
  }
  out[i] = optical_light(color_from_rgba(input[i]), light, tint, 2.0f * reach * intensity / float(samples));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void light_leaks(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                 RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                 uniform Vec2 center, uniform float scale, uniform float angle,
                 uniform float phase, uniform float intensity, uniform uint tint,
                 uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  if (scale <= 0.0f || intensity <= 0.0f) { out[i] = input[i]; return; }
  float2 offset = optical_offset(i, w, h, center) / (float(min(w, h)) * scale);
  float2 axis = optical_axis(angle);
  float2 p = float2(dot(offset, axis), dot(offset, float2(-axis.y, axis.x)));
  // A drifting film-gate edge casts a sharp inner leak and a broad red veil.
  p.y -= 0.22f * sin(phase);
  p.x -= 0.07f * sin(phase * 1.7f + p.y * 2.0f) + 0.03f * sin(phase * 0.75f - p.y * 5.0f);
  float gate = exp(-22.0f * abs(p.x) - 5.0f * p.y * p.y);
  float veil = exp(-5.0f * abs(p.x) - 2.0f * p.y * p.y);
  float flicker = 1.0f + 0.12f * sin(phase * 3.5f) + 0.04f * sin(phase * 11.0f);
  float3 light = veil * float3(1.0f, 0.4f, 0.2f) + gate * float3(1.4f, 2.2f, 2.4f);
  out[i] = optical_light(color_from_rgba(input[i]), light, tint, flicker * intensity);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void light_sweep(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                 RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                 uniform Vec2 center, uniform float band, uniform float angle,
                 uniform float intensity, uniform uint tint, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  if (band <= 0.0f || intensity <= 0.0f) { out[i] = input[i]; return; }
  float d = dot(optical_offset(i, w, h, center), optical_axis(angle)) / band;
  float glint = 0.5f * exp(-3.0f * d * d) + exp(-70.0f * d * d);
  Color base = color_from_rgba(input[i]);
  Color dye = color_premultiply(color_from_rgba(tint));
  float3 rgb = color_rgb(base) + glint * intensity * color_rgb(dye);
  // Unlike a flare, a surface reflection stays inside the original alpha.
  out[i] = color_to_rgba(color_from_rgb(rgb, base.a));
}

// Divide the aperture into equal-area triangles, then round each sample
// toward a circular aperture at the same radial quantile.
float2 aperture_sample(uint index, uint samples, uint blades, float roundness, float angle) {
  const float golden_turn = 0.618033989f;
  float turn = frac(float(index) * golden_turn);
  float sector = turn * float(blades);
  float span = 2.0f * PI / float(blades);
  float start = floor(sector) * span + angle;
  float2 disk = optical_axis(2.0f * PI * turn + angle);
  float2 edge = lerp(optical_axis(start), optical_axis(start + span), frac(sector));
  return sqrt((float(index) + 0.5f) / float(samples)) * lerp(edge, disk, roundness);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void aperture_blur(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                   RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                   uniform float radius, uniform uint blades, uniform float roundness,
                   uniform float angle, uniform float gain, uniform uint samples,
                   uniform uint tilt, uniform Vec2 center, uniform float band,
                   uniform float feather, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float blur = radius;
  if (tilt != 0u) {
    float2 axis = optical_axis(angle);
    float2 offset = optical_offset(i, w, h, center);
    float d = abs(dot(offset, float2(-axis.y, axis.x))) / float(min(w, h));
    blur *= smoothstep_exact(0.5f * band, 0.5f * band + feather, d);
  }
  if (blur <= 0.0f) { out[i] = input[i]; return; }
  float2 p = float2(i % w, i / w);
  float3 rgb = float3(0.0f);
  float energy = 0.0f, alpha = 0.0f;
  for (uint j = 0; j < samples; ++j) {
    float2 pos = p + blur * aperture_sample(j, samples, blades, roundness, angle);
    Color c = sample_premultiplied(input, w, h, pos.x, pos.y);
    float weight = 1.0f + gain * highlight_weight(color_unpremultiply(c), 0.8f);
    rgb += color_rgb(c) * weight;
    energy += c.a * weight;
    alpha += c.a;
  }
  out[i] = color_to_rgba(color_from_rgb(rgb / max(energy, F32_EPSILON), alpha / float(samples)));
}
