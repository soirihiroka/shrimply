import abi;
import color;
import common;
import math;

uint sample_clamped(StructuredBuffer<uint> input, uint w, uint h, float x, float y) {
  uint sx = uint(clamp(rust_round(x), 0.0f, float(w > 0u ? w - 1u : 0u)));
  uint sy = uint(clamp(rust_round(y), 0.0f, float(h > 0u ? h - 1u : 0u)));
  return input[sy * w + sx];
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void bulge_pinch(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                 RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                 uniform BulgePinchParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 p = float2(i % w, i / w), c = center_px(w, h, params.center), delta = p - c;
  float d = length(delta);
  if (d >= params.radius || d == 0.0f || params.radius <= 0.0f) {
    out[i] = input[i];
    return;
  }
  float k = 1.0f - d / params.radius;
  float2 src = c + delta * (1.0f - params.strength * k * k);
  out[i] = sample_clamped(input, w, h, src.x, src.y);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void displacement_map(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                      RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                      uniform float amount, uniform float scale, uniform float phase,
                      uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float x = float(i % w), y = float(i / w), freq = (2.0f * PI) / scale;
  out[i] = sample_clamped(input, w, h,
                          x + amount * sin_f32(y * freq + phase),
                          y + amount * sin_f32(x * freq + phase * 1.37f));
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void fisheye(StructuredBuffer<uint> input, uniform uint width, uniform uint height,
             RWStructuredBuffer<uint> out, uniform BufferIndex out_len, uniform float intensity,
             uniform Vec2 center_value, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 p = float2(i % width, i / width);
  float2 size = max(float2(width, height), float2(1.0f));
  float2 center = clamp(vec2_value(center_value), float2(0.0f), float2(1.0f)) * (size - float2(1.0f));
  float2 offset = (p - center) / size;
  float scale = 1.0f - clamp(intensity, -1.0f, 1.0f) * max(1.0f - dot(offset, offset) * 4.0f, 0.0f);
  float2 src = center + offset * scale * size;
  out[i] = sample_clamped(input, width, height, src.x, src.y);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void kaleidoscope(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                  RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                  uniform KaleidoscopeParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 p = float2(i % w, i / w), c = center_px(w, h, params.center), delta = p - c;
  float d = length(delta), slice = 2.0f * PI / float(max(params.segments, 2u));
  float a = atan2_f32(delta.y, delta.x) - params.rotation;
  a -= floor_f32(a / slice) * slice;
  if (a > slice * 0.5f) a = slice - a;
  a += params.rotation;
  out[i] = sample_clamped(input, w, h, c.x + sin_f32(a + PI * 0.5f) * d, c.y + sin_f32(a) * d);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void lens_distortion(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                     RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                     uniform float distortion, uniform Vec2 center,
                     uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 p = float2(i % w, i / w), c = center_px(w, h, center), size = float2(w, h);
  float2 n = (p - c) / size;
  float2 src = c + n * (1.0f + distortion * dot(n, n) * 4.0f) * size;
  int sx = int(rust_round(src.x)), sy = int(rust_round(src.y));
  out[i] = sx >= 0 && sy >= 0 && sx < int(w) && sy < int(h) ? input[uint(sy) * w + uint(sx)] : 0u;
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void mirror(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
            RWStructuredBuffer<uint> out, uniform BufferIndex out_len, uniform uint horizontal,
            uniform uint vertical, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  let src = mirror_pixel(uint2(i % w, i / w), uint2(w, h), horizontal != 0u, vertical != 0u);
  out[i] = input[src.y * w + src.x];
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void pixelate_mosaic(StructuredBuffer<uint> input, uniform uint width, uniform uint height,
                     RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                     uniform uint block_width, uniform uint block_height,
                     uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  let src = mosaic_pixel(uint2(i % width, i / width), uint2(width, height), uint2(block_width, block_height));
  out[i] = input[src.y * width + src.x];
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void twirl(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
           RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
           uniform TwirlParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 p = float2(i % w, i / w), c = center_px(w, h, params.center), delta = p - c;
  float d = length(delta);
  if (d >= params.radius || params.radius <= 0.0f) {
    out[i] = input[i];
    return;
  }
  float a = atan2_f32(delta.y, delta.x) + params.angle * (1.0f - d / params.radius);
  out[i] = sample_clamped(input, w, h, c.x + sin_f32(a + PI * 0.5f) * d, c.y + sin_f32(a) * d);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void wave_ripple(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                 RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                 uniform WaveRippleParams params, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float x = float(i % w), y = float(i / w);
  float c = sin_f32(params.angle + PI * 0.5f), s = sin_f32(params.angle);
  float disp = params.amplitude * sin_f32((x * c + y * s) / params.wavelength * (2.0f * PI) + params.phase);
  out[i] = sample_clamped(input, w, h, x - s * disp, y + c * disp);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void corner_pin(StructuredBuffer<uint> input, uniform CornerPinParams params,
                RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 extent = float2(params.width > 0u ? params.width - 1u : 0u,
                         params.height > 0u ? params.height - 1u : 0u);
  float2 point = float2(i % params.width, i / params.width) / max(extent, float2(1.0f));
  float2 projective;
  if (!projective_point(params.inverse_homography, point, projective) ||
      projective.x < -0.00001f || projective.x > 1.00001f ||
      projective.y < -0.00001f || projective.y > 1.00001f) {
    out[i] = 0u;
    return;
  }
  projective = clamp(projective, float2(0.0f), float2(1.0f));
  float2 source = projective;
  if (params.perspective < 1.0f) {
    float2 bilinear;
    if (!inverse_bilinear_quad(params.corners, point, projective, bilinear)) {
      out[i] = 0u;
      return;
    }
    source = clamp(lerp(bilinear, projective, clamp(params.perspective, 0.0f, 1.0f)), float2(0.0f), float2(1.0f));
  }
  out[i] = sample_bilinear_rgba(input, params.width, params.height,
                                source.x * extent.x, source.y * extent.y);
}

// Two independent value-noise channels, interpolated in space and time.
float2 turbulence_cell(int2 cell, uint seed) {
  return float2(hash_unit(cell.x, cell.y, seed), hash_unit(cell.x, cell.y, seed + 1u)) * 2.0f - 1.0f;
}

float2 turbulence_plane(int2 cell, float2 t, uint seed) {
  return lerp(lerp(turbulence_cell(cell, seed), turbulence_cell(cell + int2(1, 0), seed), t.x),
              lerp(turbulence_cell(cell + int2(0, 1), seed), turbulence_cell(cell + int2(1, 1), seed), t.x), t.y);
}

[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void turbulent_displacement(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
                            RWStructuredBuffer<uint> out, uniform BufferIndex out_len,
                            uniform float amount, uniform float scale, uniform uint detail,
                            uniform float evolution, uniform uint seed, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float2 p = float2(i % w, i / w);
  float2 displacement = float2(0.0f);
  float wavelength = max(scale, 1.0f);
  float amplitude = amount;
  float time = evolution;
  for (uint octave = 0u; octave < detail; ++octave) {
    float3 q = float3(p / wavelength, time);
    float3 cell = floor(q);
    float3 t = smoothstep(float3(0.0f), float3(1.0f), q - cell);
    uint channel = seed + 2u * (uint(int(cell.z)) * 8u + octave);
    displacement += amplitude * lerp(turbulence_plane(int2(cell.xy), t.xy, channel),
                                     turbulence_plane(int2(cell.xy), t.xy, channel + 16u), t.z);
    if (wavelength < 2.0f) break;
    wavelength *= 0.5f;
    amplitude *= 0.5f;
    time *= 2.0f;
  }
  float2 src = p + displacement;
  out[i] = sample_bilinear_rgba(input, w, h, src.x, src.y);
}

// Shift horizontal strips and separate red and blue around the displaced sample.
[shader("compute")][numthreads(COMPUTE_GROUP_SIZE, 1, 1)]
void glitch(StructuredBuffer<uint> input, uniform uint w, uniform uint h,
            RWStructuredBuffer<uint> out, uniform BufferIndex out_len, uniform float strength,
            uniform float color_split, uniform float blocks, uniform uint seed, uint3 id : SV_DispatchThreadID) {
  uint i = linear_index(id);
  if (i >= out_len) return;
  float x = float(i % w), y = float(i / w);
  float band = hash_unit(int(y * 24.0f / float(h)), 0, seed) * 2.0f - 1.0f;
  float line = hash_unit(int(y * 180.0f / float(h)), 1, seed) * 2.0f - 1.0f;
  float spread = float(w) * strength * 0.02f;
  x += spread * (band * band * band * 8.0f + line);
  if (blocks > 0.0f) {
    int2 tile = int2(float2(i % w, i / w) * float2(24.0f, 18.0f) / float2(w, h));
    if (hash_unit(tile.x, tile.y, seed) < blocks) {
      x += spread * (hash_unit(tile.x, tile.y, seed + 1u) - 0.5f) * 12.0f;
      y += spread * (hash_unit(tile.x, tile.y, seed + 2u) - 0.5f) * 4.0f;
    }
  }
  spread *= color_split;
  Color c = color_from_rgba(sample_clamped(input, w, h, x, y));
  c.r = color_from_rgba(sample_clamped(input, w, h, x + spread, y)).r;
  c.b = color_from_rgba(sample_clamped(input, w, h, x - spread, y)).b;
  out[i] = color_to_rgba(c);
}
