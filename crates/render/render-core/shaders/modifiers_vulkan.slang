import abi;
import modifiers;

struct ColorGradingArguments {
  uint *input;
  uint *out;
  uint width;
  uint height;
  float4 *lut_data;
  ColorGradingSettings settings;
};

[shader("compute")][numthreads(16, 16, 1)]
void color_grading_vulkan(uint3 id : SV_DispatchThreadID,
                         uniform ColorGradingArguments *arguments) {
  grade_pixel(arguments.input, arguments.out, arguments.width, arguments.height,
              arguments.lut_data, arguments.settings, id);
}
