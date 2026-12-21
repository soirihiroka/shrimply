__exported import ika_types;

static const uint COMPUTE_GROUP_SIZE = 256u;
typedef uint BufferIndex;

uint load_byte(StructuredBuffer<uint> data, uint index) {
  return (data[index >> 2u] >> ((index & 3u) * 8u)) & 255u;
}
int load_signed_byte(StructuredBuffer<uint> data, uint index) {
  return int(load_byte(data, index) << 24u) >> 24;
}
uint load_half(StructuredBuffer<uint> data, uint index) {
  return (data[index >> 1u] >> ((index & 1u) * 16u)) & 65535u;
}

struct AffineStabilizationParams {
  uint width;
  uint height;
  Mat3 source_transform;
};

struct CornerPinParams {
  Vec2 corners[4];
  uint width;
  uint height;
  Mat3 inverse_homography;
  float perspective;
};

enum DitheringPattern : uint {
  Bayer2x2,
  Bayer4x4,
  Bayer8x8,
};

enum DitheringColorMode : uint {
  Color,
  Grayscale,
  Palette,
};

enum MorphologyOperation : uint {
  Erode,
  Dilate,
};

struct BulgePinchParams {
  Vec2 center;
  float radius;
  float strength;
};

struct ChannelMixerParams {
  Mat3 matrix;
};

struct ChromaticAberrationParams {
  float4 offsets;
};

struct ColorizeDuotoneParams {
  Color shadow;
  Color highlight;
};

struct RadialBlurParams {
  Vec2 center;
  float angle;
  uint samples;
};

struct ZoomBlurParams {
  Vec2 center;
  float strength;
  float color_split;
  uint samples;
};

struct DitheringParams {
  float levels;
  float amount;
  uint palette_len;
  DitheringPattern pattern;
  DitheringColorMode color_mode;
};

struct DropShadowParams {
  Vec2 offset;
  uint radius;
  uint color;
};

struct EdgeDetectionParams {
  Color edge;
  Color background;
  float amount;
};

struct KaleidoscopeParams {
  Vec2 center;
  uint segments;
  float rotation;
};

struct MaskParams {
  uint input_width;
  uint mask_width;
  uint mask_height;
  Mat3 transform;
  uint luminance;
  uint invert;
  uint has_mask;
};

struct AlphaMaskParams {
  uint input_width;
  uint input_height;
  uint mask_width;
  uint mask_height;
  uint has_mask;
};

enum ShapeAlphaMaskKind : uint {
  Rectangle,
  Ellipse,
  Polygon,
};

struct ShapeAlphaMaskParams {
  Vec2 center;
  Vec2 size;
  uint input_width;
  Mat3 canvas_to_local;
  float local_width;
  float local_height;
  float rotation_degrees;
  float feather;
  float rounding;
  uint vertex_count;
  ShapeAlphaMaskKind shape;
  uint invert;
  uint has_base;
};

struct ScanlinesCrtParams {
  float spacing;
  float intensity;
  float curvature;
  float mask;
};

struct HalftoneParams {
  float size;
  float angle;
  float contrast;
  uint mode;
  float channel_offset;
  float channel_angle_offset;
};

struct ThresholdParams {
  Color low;
  Color high;
  float threshold;
};

struct TwirlParams {
  Vec2 center;
  float radius;
  float angle;
};

struct WaveRippleParams {
  float amplitude;
  float wavelength;
  float angle;
  float phase;
};

enum VideoSampleMethod : EnumStorage {
  Bicubic = 2,
  Nearest = 0,
  Bilinear = 1,
  Mitchell = 3,
  Lanczos2 = 4,
  Fsr1Easu = 5,
  NvidiaImageScaling = 6,
  Anime4k = 7,
  Anime4kSrgan = 8,
  Xbrz = 9,
  Lanczos3 = 10,
};

enum TextureAddressMode : EnumStorage {
  Transparent,
  ClampToEdge,
  Repeat,
  MirrorRepeat,
  BlurredMirror,
  Stochastic,
  DefaultPixel,
};

enum LayerKind : EnumStorage {
  Nv12,
  Rgba,
  RgbaOpaque,
  RgbaTiles,
};

struct Nv12LayerParams {
  float4 crop;
  float4 padding;
  uint y_pitch;
  uint uv_pitch;
  uint rgba_pitch;
  uint source_width;
  uint source_height;
  uint canvas_width;
  Mat3 inverse;
  uint motion_transform_offset;
  uint motion_transform_count;
  uint motion_sample_count;
  uint clipping_base; // One-based layer index, zero disables clipping.
  uint noise_seed;
  float opacity;
  LayerBlendMode blend_mode;
  VideoSampleMethod sample_method;
  TextureAddressMode address_mode;
  LayerKind kind;
};

struct ChromaKeyParams {
  Color key;
  float similarity;
  float softness;
  float spill;
};

enum VisualTransitionMaskKind : uint {
  Wipe,
  Iris,
  Dissolve,
  ClockWipe,
  TriangularFold,
  StreakWipe,
  Grid,
};

enum GridShape : uint {
  Circle,
  Square,
  Diamond,
  Hexagon,
};

struct VisualTransitionMaskParams {
  VisualTransitionMaskKind kind;
  float visibility;
  float angle_degrees;
  float softness;
  Vec2 center;
  uint grain_size;
  float line_variation;
  Vec2 grid_direction;
  float grid_midpoint_radius;
  GridShape grid_shape;
};

struct Sam2ProxyParams {
  uint input_width;
  uint input_height;
  uint model_size;
};

struct Sam2MaskParams {
  uint output_width;
  uint output_height;
  uint mask_size;
  float threshold;
  float softness;
  float quantization_scale;
  uint invert;
};

struct TransparentFillMaskParams {
  uint width;
  uint height;
  uint stride;
};
