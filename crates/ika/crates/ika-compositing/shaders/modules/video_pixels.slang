import abi;
import color;

Color load_pixel(uint *rgba, uint width, uint x, uint y) {
  if (buffer_is_null(rgba))
    return color(0.0f, 0.0f, 0.0f, 1.0f);
  return color_from_rgba(rgba[y * width + x]);
}

Color average_block(uint *rgba, uint width, uint height, uint cx, uint cy) {
  Color result = color(0.0f, 0.0f, 0.0f, 0.0f);
  float count = 0.0f;
  for (uint y = cy * 2u; y < min(cy * 2u + 2u, height); ++y)
    for (uint x = cx * 2u; x < min(cx * 2u + 2u, width); ++x) {
      Color p = load_pixel(rgba, width, x, y);
      result.r += p.r;
      result.g += p.g;
      result.b += p.b;
      count += 1.0f;
    }
  return color(result.r / count, result.g / count, result.b / count, 1.0f);
}
