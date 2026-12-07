#if defined(SHRIMPLY_WORD_STORAGE) || defined(SHRIMPLY_WEBGPU)
typedef uint EnumStorage;
#else
typedef uint8_t EnumStorage;
#endif

[__AttributeUsage(_AttributeTargets.Struct)]
[__AttributeUsage(_AttributeTargets.Param)]
struct RustTypeAttribute { string name; };

[RustType("panko::Vec2")] struct Vec2 {
  float x;
  float y;
};

[RustType("panko::Mat3")] struct Mat3 {
  float3 x_axis;
  float3 y_axis;
  float3 z_axis;
};

[RustType("panko::Color")] struct Color {
  float r;
  float g;
  float b;
  float a;
};

[RustType("panko::ColorCorrectionParams")] struct
    ColorCorrectionParams {
      float exposure;
      float gamma;
      float temperature;
      float tint;
      float brightness;
      float contrast;
      float hue_turns;
      float saturation;
      float value;
    };

enum ColorGradingTransfer : uint {
  Srgb = 0,
  Linear = 1,
  BmdFilmGen5 = 2,
  BmdFilmGen4 = 3,
  BmdExtendedVideo = 4,
  AcesCct = 5,
  RedLog3G10 = 6,
  Rec709 = 7,
  Gamma22 = 8,
  Gamma24 = 9,
  ArriLogC3 = 10,
  ArriLogC4 = 11,
  SonySLog3 = 12,
  PanasonicVLog = 13,
  CanonLog2 = 14,
  CanonLog3 = 15,
  AppleLog = 16,
  DavinciIntermediate = 17,
  Pq = 18,
  Hlg = 19,
};

enum ColorGradingGamut : uint {
  Rec709 = 0,
  Rec2020 = 1,
  RedWideGamutRgb = 2,
  BmdWideGamutGen5 = 3,
  P3D65 = 4,
  AcesAp0 = 5,
  AcesAp1 = 6,
  ArriWideGamut3 = 7,
  ArriWideGamut4 = 8,
  SonySGamut3 = 9,
  SonySGamut3Cine = 10,
  PanasonicVGamut = 11,
  CanonCinemaGamut = 12,
  DavinciWideGamut = 13,
  AppleWideGamut = 14,
};

struct ColorGradingSettings {
  float exposure;
  float highlight_recovery;
  float contrast;
  float midpoint;
  float highlights;
  float shadows;
  float saturation;
  float lut_intensity;
  float wb_r;
  float wb_g;
  float wb_b;
  ColorGradingTransfer input_transfer;
  ColorGradingTransfer output_transfer;
  uint lut_size;
  uint lut_is_3d;
  float lut_domain_min_r;
  float lut_domain_min_g;
  float lut_domain_min_b;
  float lut_domain_inv_r;
  float lut_domain_inv_g;
  float lut_domain_inv_b;
  float4 lift;
  float4 gamma;
  float4 gain;
  float4 offset;
  float hue_shift;
  float vibrance;
  float mix;
  float hue_center;
  float hue_range;
  float luma_min;
  float luma_max;
  ColorGradingGamut input_gamut;
  ColorGradingGamut output_gamut;
  uint lut_before_grade;
};

enum LayerBlendMode : EnumStorage {
  Normal = 1,
  PassThrough = 0,
  Dissolve = 2,
  Darken = 3,
  Multiply = 4,
  ColorBurn = 5,
  LinearBurn = 6,
  DarkerColor = 7,
  Lighten = 8,
  Screen = 9,
  ColorDodge = 10,
  Add = 11,
  LighterColor = 12,
  Overlay = 13,
  SoftLight = 14,
  HardLight = 15,
  VividLight = 16,
  LinearLight = 17,
  PinLight = 18,
  HardMix = 19,
  Difference = 20,
  Exclusion = 21,
  Subtract = 22,
  Divide = 23,
  Reflect = 24,
  Hue = 25,
  Saturation = 26,
  Color = 27,
  Luminosity = 28,
};
