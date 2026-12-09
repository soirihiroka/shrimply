module raster;

public float2 fullscreen_triangle_uv(uint index) {
  return float2((index << 1u) & 2u, index & 2u);
}

public float4 premultiply_rgba(float4 color) {
  return float4(color.rgb * color.a, color.a);
}
