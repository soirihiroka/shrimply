//! Ordered dispatch inputs for the shared pixel kernels.
use crate::ColorCorrectionParams;

#[derive(Clone, Copy)]
pub struct CornerPin {
    pub inverse_homography: panko::Mat3,
    pub corners: [panko::Vec2; 4],
    pub perspective: f32,
}

pub use ika_compositing::native::TransitionMask;

#[derive(Clone, Copy)]
pub struct FocusBand {
    pub center: panko::Vec2,
    pub width: f32,
    pub feather: f32,
}

#[derive(Clone, Copy)]
pub enum PixelEffect {
    CornerPin(CornerPin),
    DropShadow(crate::DropShadowParams),
    GlowBloom {
        halation_tint: Option<u32>,
        threshold: f32,
        radius: u32,
        intensity: f32,
    },
    TurbulentDisplacement {
        amount: f32,
        scale: f32,
        detail: u32,
        evolution: f32,
        seed: u32,
    },
    ChromaKey(crate::ChromaKeyParams),
    BulgePinch {
        center: panko::Vec2,
        radius_fraction: f32,
        strength: f32,
    },
    Twirl {
        center: panko::Vec2,
        radius_fraction: f32,
        angle: f32,
    },
    WaveRipple(crate::WaveRippleParams),
    DisplacementMap {
        amount: f32,
        scale: f32,
        phase: f32,
    },
    Fisheye {
        intensity: f32,
        center: panko::Vec2,
    },
    LensDistortion {
        distortion: f32,
        center: panko::Vec2,
    },
    Kaleidoscope(crate::KaleidoscopeParams),
    ChannelMixer(panko::Mat3),
    ColorizeDuotone(crate::ColorizeDuotoneParams),
    Threshold(crate::ThresholdParams),
    EdgeDetection(crate::EdgeDetectionParams),
    FilmGrain {
        amount: f32,
        size: f32,
        colored: f32,
        seed: f32,
    },
    ScanlinesCrt(crate::ScanlinesCrtParams),
    Halftone(crate::HalftoneParams),
    AlphaOutline {
        radius: u32,
        color: u32,
    },
    Erode(u32),
    Dilate(u32),
    Kuwahara {
        radius: u32,
        generalized: bool,
    },
    Invert(f32),
    PixelateMosaic {
        block_width: u32,
        block_height: u32,
    },
    Dots {
        size: f32,
        background: u32,
    },
    Sharpen {
        amount: f32,
        radius: u32,
    },
    ChromaticAberration([f32; 4]),
    Emboss {
        direction: f32,
        depth: f32,
        amount: f32,
    },
    LumaKey {
        threshold: f32,
        softness: f32,
        invert: bool,
    },
    DirectionalBlur {
        radius: u32,
        angle: f32,
    },
    LensFlare {
        center: panko::Vec2,
        scale: f32,
        intensity: f32,
        ghosts: f32,
        tint: u32,
    },
    Diffraction {
        threshold: f32,
        radius: f32,
        angle: f32,
        axes: u32,
        intensity: f32,
        tint: u32,
    },
    LightRays {
        center: panko::Vec2,
        threshold: f32,
        distance: f32,
        intensity: f32,
        samples: u32,
        tint: u32,
    },
    LightLeaks {
        center: panko::Vec2,
        scale: f32,
        angle: f32,
        phase: f32,
        intensity: f32,
        tint: u32,
    },
    LightSweep {
        center: panko::Vec2,
        width: f32,
        angle: f32,
        intensity: f32,
        tint: u32,
    },
    ApertureBlur {
        radius: f32,
        blades: u32,
        roundness: f32,
        angle: f32,
        gain: f32,
        samples: u32,
        focus: Option<FocusBand>,
    },
    ZoomBlur(crate::ZoomBlurParams),
    RadialBlur(crate::RadialBlurParams),
    TransitionMask(TransitionMask),
    Glitch {
        strength: f32,
        color_split: f32,
        blocks: f32,
        seed: u32,
    },
    TransitionBlur(u32),
    TransitionPixelate(u32),
    Posterize(f32),
    Mirror {
        horizontal: u32,
        vertical: u32,
    },
    Vignette {
        amount: f32,
        midpoint: f32,
        softness: f32,
    },
    ColorCorrection(ColorCorrectionParams),
    GaussianBlur {
        radius_x: u32,
        radius_y: u32,
        blur_rgb: bool,
        blur_alpha: bool,
    },
}

#[derive(Clone, Copy)]
pub enum BufferSlot {
    Input,
    Output,
    Scratch,
}

/// Inline uniform arguments, up to the 20 words of a corner pin.
#[derive(Clone, Copy)]
pub struct PackedBytes {
    buf: [u8; 80],
    len: u8,
}

impl PackedBytes {
    const fn new() -> Self {
        Self {
            buf: [0; 80],
            len: 0,
        }
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..usize::from(self.len)]
    }
    fn push(&mut self, bytes: &[u8]) -> &mut Self {
        let start = usize::from(self.len);
        self.buf[start..start + bytes.len()].copy_from_slice(bytes);
        self.len = (start + bytes.len()) as u8;
        self
    }
    fn f32(&mut self, v: f32) -> &mut Self {
        self.push(&v.to_ne_bytes())
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.push(&v.to_ne_bytes())
    }
    fn f32s(&mut self, values: &[f32]) -> &mut Self {
        for &v in values {
            self.f32(v);
        }
        self
    }
    fn color(&mut self, c: panko::Color<f32>) -> &mut Self {
        self.f32s(&[c.r, c.g, c.b, c.a])
    }
}

#[derive(Clone)]
pub struct ColorCurves {
    pub mix: f32,
    pub channels: u32,
    pub samples: std::sync::Arc<[f32]>,
}

/// Single-pixel (non-neighbor) operations fused into one zero-copy 32-bit float
/// `point_pipeline` GPU dispatch (no intermediate copies, no 8-bit quantization, no
/// premature `[0, 1]` clipping between consecutive stages).
#[derive(Clone)]
pub enum PointOp {
    Cst(crate::ColorSpaceTransformSpec),
    ColorCurves(ColorCurves),
    ColorGrading(crate::ColorGradingSpec),
    Lut(crate::LutSpec),
    Pixel(PixelEffect),
}

impl PointOp {
    /// Wrap a [`PixelEffect`] if it only reads pixel `(x, y)` (zero neighbor sampling).
    pub fn from_pixel(effect: PixelEffect) -> Option<Self> {
        matches!(
            effect,
            PixelEffect::Invert(_)
                | PixelEffect::Posterize(_)
                | PixelEffect::ChannelMixer(_)
                | PixelEffect::ColorCorrection(_)
                | PixelEffect::ColorizeDuotone(_)
                | PixelEffect::Threshold(_)
                | PixelEffect::ChromaKey(_)
                | PixelEffect::LumaKey { .. }
                | PixelEffect::Vignette { .. }
                | PixelEffect::FilmGrain { .. }
        )
        .then_some(Self::Pixel(effect))
    }

    pub fn is_identity(&self) -> bool {
        match self {
            Self::Cst(e) => e.is_identity(),
            Self::ColorCurves(e) => e.channels == 0 || e.mix == 0.0,
            Self::ColorGrading(e) => e.is_identity(),
            Self::Lut(e) => e.is_identity(),
            Self::Pixel(e) => e.is_identity(),
        }
    }
}

/// Encoded `point_pipeline` op-word buffer and referenced LUTs in stack order.
pub struct EncodedPointPipeline {
    pub op_words: Vec<u32>,
    pub luts: Vec<std::sync::Arc<crate::CubeLut>>,
}

const POINT_OP_CST: u32 = 1;
const POINT_OP_COLOR_GRADING: u32 = 2;
const POINT_OP_LUT: u32 = 3;
const POINT_OP_INVERT: u32 = 4;
const POINT_OP_POSTERIZE: u32 = 5;
const POINT_OP_CHANNEL_MIXER: u32 = 6;
const POINT_OP_COLOR_CORRECTION: u32 = 7;
const POINT_OP_DUOTONE: u32 = 8;
const POINT_OP_THRESHOLD: u32 = 9;
const POINT_OP_CHROMA_KEY: u32 = 10;
const POINT_OP_LUMA_KEY: u32 = 11;
const POINT_OP_VIGNETTE: u32 = 12;
const POINT_OP_FILM_GRAIN: u32 = 13;
const POINT_OP_COLOR_CURVES: u32 = 14;

/// Pack a sequence of point-wise operations for the `point_pipeline` Slang kernel.
/// Returns `None` when every operation in `ops` is an identity no-op.
pub fn encode_point_pipeline(ops: &[PointOp]) -> Option<EncodedPointPipeline> {
    let mut words: Vec<u32> = Vec::new();
    let mut luts: Vec<std::sync::Arc<crate::CubeLut>> = Vec::new();
    let mut lut_texel_offset: u32 = 0;

    let push_color = |words: &mut Vec<u32>, c: panko::Color<f32>| {
        words.extend([c.r, c.g, c.b, c.a].map(f32::to_bits));
    };

    for op in ops {
        if op.is_identity() {
            continue;
        }
        match op {
            PointOp::Cst(e) => {
                words.extend([
                    POINT_OP_CST,
                    4,
                    e.input_transfer as u32,
                    e.input_gamut as u32,
                    e.output_transfer as u32,
                    e.output_gamut as u32,
                ]);
            }
            PointOp::ColorCurves(e) => {
                words.extend([
                    POINT_OP_COLOR_CURVES,
                    3 + e.samples.len() as u32,
                    e.mix.to_bits(),
                    e.channels,
                    panko_media::CURVE_INTERVALS as u32,
                ]);
                words.extend(e.samples.iter().map(|v| v.to_bits()));
            }
            PointOp::ColorGrading(e) => {
                let wb = e.wb_gains();
                words.extend([POINT_OP_COLOR_GRADING, 32]);
                words.extend(
                    [
                        wb[0],
                        wb[1],
                        wb[2],
                        e.exposure,
                        e.highlight_recovery,
                        e.contrast,
                        e.midpoint,
                        e.highlights,
                        e.shadows,
                        e.saturation,
                        e.hue_shift,
                        e.vibrance,
                        e.lift[0],
                        e.lift[1],
                        e.lift[2],
                        e.lift_saturation,
                        e.gamma[0],
                        e.gamma[1],
                        e.gamma[2],
                        e.gamma_saturation,
                        e.gain[0],
                        e.gain[1],
                        e.gain[2],
                        e.gain_saturation,
                        e.offset[0],
                        e.offset[1],
                        e.offset[2],
                        e.mix,
                        e.hue_center,
                        e.hue_range,
                        e.luma_min,
                        e.luma_max,
                    ]
                    .map(f32::to_bits),
                );
            }
            PointOp::Lut(e) => {
                let Some(lut) = &e.lut else {
                    continue;
                };
                let (lut_size, is_3d, dmin, dinv) = e.lut_layout();
                let texels = u32::try_from(lut.table.len()).unwrap_or(0);
                words.extend([
                    POINT_OP_LUT,
                    10,
                    lut_texel_offset,
                    lut_size,
                    is_3d,
                    e.intensity.to_bits(),
                    dmin[0].to_bits(),
                    dmin[1].to_bits(),
                    dmin[2].to_bits(),
                    dinv[0].to_bits(),
                    dinv[1].to_bits(),
                    dinv[2].to_bits(),
                ]);
                lut_texel_offset = lut_texel_offset.saturating_add(texels);
                luts.push(lut.clone());
            }
            PointOp::Pixel(effect) => match *effect {
                PixelEffect::Invert(amount) => {
                    words.extend([POINT_OP_INVERT, 1, amount.to_bits()]);
                }
                PixelEffect::Posterize(levels) => {
                    words.extend([POINT_OP_POSTERIZE, 1, levels.to_bits()]);
                }
                PixelEffect::ChannelMixer(m) => {
                    words.extend([POINT_OP_CHANNEL_MIXER, 9]);
                    words.extend(m.to_cols_array().map(f32::to_bits));
                }
                PixelEffect::ColorCorrection(c) => {
                    words.extend([POINT_OP_COLOR_CORRECTION, 9]);
                    words.extend(
                        [
                            c.brightness,
                            c.contrast,
                            c.saturation,
                            c.hue_turns,
                            c.exposure,
                            c.temperature,
                            c.tint,
                            c.gamma,
                            c.value,
                        ]
                        .map(f32::to_bits),
                    );
                }
                PixelEffect::ColorizeDuotone(d) => {
                    words.extend([POINT_OP_DUOTONE, 8]);
                    push_color(&mut words, d.shadow);
                    push_color(&mut words, d.highlight);
                }
                PixelEffect::Threshold(t) => {
                    words.extend([POINT_OP_THRESHOLD, 9, t.threshold.to_bits()]);
                    push_color(&mut words, t.low);
                    push_color(&mut words, t.high);
                }
                PixelEffect::ChromaKey(k) => {
                    words.extend([POINT_OP_CHROMA_KEY, 7]);
                    push_color(&mut words, k.key);
                    words.extend([k.similarity, k.softness, k.spill].map(f32::to_bits));
                }
                PixelEffect::LumaKey {
                    threshold,
                    softness,
                    invert,
                } => {
                    words.extend([
                        POINT_OP_LUMA_KEY,
                        3,
                        threshold.to_bits(),
                        softness.to_bits(),
                        u32::from(invert),
                    ]);
                }
                PixelEffect::Vignette {
                    amount,
                    midpoint,
                    softness,
                } => {
                    words.extend([
                        POINT_OP_VIGNETTE,
                        3,
                        amount.to_bits(),
                        midpoint.to_bits(),
                        softness.to_bits(),
                    ]);
                }
                PixelEffect::FilmGrain {
                    amount,
                    size,
                    colored,
                    seed,
                } => {
                    words.extend([
                        POINT_OP_FILM_GRAIN,
                        4,
                        amount.to_bits(),
                        size.to_bits(),
                        colored.to_bits(),
                        seed.to_bits(),
                    ]);
                }
                _ => {}
            },
        }
    }

    (!words.is_empty()).then_some(EncodedPointPipeline {
        op_words: words,
        luts,
    })
}

/// Concatenate multiple LUTs into one tightly packed `float4` buffer (or 16 zero bytes if empty).
pub fn pack_luts_bytes(luts: &[std::sync::Arc<crate::CubeLut>]) -> Vec<u8> {
    if luts.is_empty() {
        return vec![0; 16];
    }
    let mut out = Vec::new();
    for lut in luts {
        out.extend_from_slice(&lut.pack_rgba32f_bytes());
    }
    out
}

pub enum Value {
    Buffer(BufferSlot),
    Bytes(PackedBytes),
}

fn pack(build: impl FnOnce(&mut PackedBytes)) -> Value {
    let mut b = PackedBytes::new();
    build(&mut b);
    Value::Bytes(b)
}
fn vf(v: f32) -> Value {
    pack(|b| {
        b.f32(v);
    })
}
fn vu(v: u32) -> Value {
    pack(|b| {
        b.u32(v);
    })
}
fn vu64(v: u64) -> Value {
    pack(|b| {
        b.push(&v.to_ne_bytes());
    })
}
fn vb(v: bool) -> Value {
    pack(|b| {
        b.push(&[u8::from(v)]);
    })
}
fn vfs(v: &[f32]) -> Value {
    pack(|b| {
        b.f32s(v);
    })
}

pub struct Pass {
    pub kernel: &'static str,
    pub arguments: Vec<(&'static str, Value)>,
    pub extent: Option<[usize; 3]>,
}

const GAUSSIAN_FFT_HORIZONTAL: &str = "gaussian_fft_horizontal";
const GAUSSIAN_FFT_VERTICAL: &str = "gaussian_fft_vertical";
const GAUSSIAN_FFT_MIN_RADIUS: u32 = 48;
const GAUSSIAN_FFT_TILE: usize = 256;

impl Pass {
    fn with_extent(mut self, extent: [usize; 3]) -> Self {
        self.extent = Some(extent);
        self
    }

    pub fn dispatch_extent(&self, width: u32, height: u32) -> [usize; 3] {
        self.extent
            .unwrap_or([width as usize * height as usize, 1, 1])
    }
}

/// Forward raster state shared until a pixel pass requires a canvas-sized image.
#[derive(Clone, Copy)]
pub struct SpatialState {
    pub parameters: crate::Nv12LayerParams,
    pub transform: crate::math::Mat3,
    pub texture_edges: [f32; 4],
    pub modifier_crop: [f32; 4],
    pub modifier_crop_pixels: [f32; 4],
}

impl SpatialState {
    pub const fn new(parameters: crate::Nv12LayerParams, transform: crate::math::Mat3) -> Self {
        Self {
            parameters,
            transform,
            texture_edges: [0.0; 4],
            modifier_crop: [0.0; 4],
            modifier_crop_pixels: [0.0; 4],
        }
    }

    pub const fn identity(parameters: crate::Nv12LayerParams) -> Self {
        Self::new(parameters, crate::math::Mat3::IDENTITY)
    }

    pub fn sampled(self) -> crate::Nv12LayerParams {
        let mut p = self.parameters;
        (p.crop, p.padding) = crate::math::signed_edges_bounds(
            self.texture_edges,
            self.modifier_crop,
            self.modifier_crop_pixels,
            panko::Vec2::new(p.source_width as f32, p.source_height as f32),
        );
        match crate::math::inverse_affine(self.transform) {
            Some(inv) => p.inverse = inv,
            None => p.opacity = 0.0,
        }
        p
    }

    pub fn needs_materialization(self, size: (u32, u32)) -> bool {
        let p = self.parameters;
        (p.source_width, p.source_height) != size
            || p.kind != crate::LayerKind::Rgba
            || self.transform != crate::math::Mat3::IDENTITY
            || p.crop != [0.0; 4]
            || p.padding != [0.0; 4]
            || self.texture_edges != [0.0; 4]
            || self.modifier_crop != [0.0; 4]
            || self.modifier_crop_pixels != [0.0; 4]
            || p.address_mode != crate::TextureAddressMode::Transparent
            || p.motion_transform_count != 0
    }

    pub fn materialization(self, size: (u32, u32)) -> (crate::Nv12LayerParams, Self) {
        let (parameters, baked) = materialization(self.parameters, size.0, size.1);
        (Self { parameters, ..self }.sampled(), Self::identity(baked))
    }
}

pub struct MotionMaterialization {
    pub source: crate::Nv12LayerParams,
    pub baked: SpatialState,
    pub inverses: Vec<crate::math::Mat3>,
}

pub fn motion_materialization(
    state: SpatialState,
    samples: &[panko_geometry::ComposedTransform2D],
    size: (u32, u32),
) -> Result<MotionMaterialization, String> {
    let inverses = panko_geometry::motion_sample_inverses(state.transform, samples);
    let (mut source, baked) = state.materialization(size);
    source.inverse = crate::math::inverse_affine(state.transform)
        .or_else(|| inverses.first().copied())
        .unwrap_or(crate::math::Mat3::IDENTITY);
    source.motion_transform_offset = 0;
    source.motion_transform_count = inverses
        .len()
        .try_into()
        .map_err(|_| "Motion transform count overflow")?;
    source.motion_sample_count = samples
        .len()
        .try_into()
        .map_err(|_| "Motion sample count overflow")?;
    Ok(MotionMaterialization {
        source,
        baked,
        inverses,
    })
}

pub fn materialization(
    mut source: crate::Nv12LayerParams,
    width: u32,
    height: u32,
) -> (crate::Nv12LayerParams, crate::Nv12LayerParams) {
    let mut baked = source;
    source.opacity = 1.0;
    source.blend_mode = crate::LayerBlendMode::Normal;
    baked.source_width = width;
    baked.source_height = height;
    baked.rgba_pitch = width * size_of::<u32>() as u32;
    baked.inverse = crate::math::Mat3::IDENTITY;
    baked.crop = [0.0; 4];
    baked.padding = [0.0; 4];
    baked.address_mode = crate::TextureAddressMode::Transparent;
    baked.kind = crate::LayerKind::Rgba;
    baked.motion_transform_offset = 0;
    baked.motion_transform_count = 0;
    baked.motion_sample_count = 0;
    (source, baked)
}

type Arg = (&'static str, Value);
fn pass(kernel: &'static str, mut base: Vec<Arg>, extra: impl IntoIterator<Item = Arg>) -> Pass {
    base.extend(extra);
    Pass {
        kernel,
        arguments: base,
        extent: None,
    }
}

fn one(kernel: &'static str, base: Vec<Arg>, extra: impl IntoIterator<Item = Arg>) -> Vec<Pass> {
    vec![pass(kernel, base, extra)]
}

impl PixelEffect {
    pub fn is_identity(&self) -> bool {
        match self {
            Self::CornerPin(p) => p.corners == panko_geometry::UNIT_QUAD,
            Self::Erode(0) | Self::Dilate(0) | Self::Kuwahara { radius: 0, .. } => true,
            _ => false,
        }
    }

    fn dots_grid(width: u32, height: u32, size: f32) -> (f32, u32, u32) {
        let cell = size.clamp(1.0, 512.0);
        let [cols, rows] = [width, height].map(|n| {
            if n == 0 {
                0
            } else {
                ((n as f32) / cell).ceil().clamp(1.0, n as f32) as u32
            }
        });
        (cell, cols, rows)
    }

    pub fn scratch_words_per_pixel(&self, width: u32, height: u32) -> usize {
        match self {
            Self::Kuwahara { .. } => 8,
            Self::GlowBloom { .. } => 4,
            Self::Dots { size, .. } => {
                let pixels = (width as usize).saturating_mul(height as usize);
                if pixels == 0 {
                    return 0;
                }
                let (_, cols, rows) = Self::dots_grid(width, height, *size);
                (2 * cols as usize * (height as usize + rows as usize)).div_ceil(pixels)
            }
            Self::Diffraction { .. }
            | Self::LightRays { .. }
            | Self::DropShadow(_)
            | Self::GaussianBlur { .. }
            | Self::TransitionBlur(_)
            | Self::Sharpen { .. }
            | Self::AlphaOutline { .. }
            | Self::Erode(_)
            | Self::Dilate(_) => 1,
            _ => 0,
        }
    }

    pub fn passes(&self, width: u32, height: u32) -> Vec<Pass> {
        use BufferSlot::{Input, Output, Scratch};
        use Value::Buffer;

        let count = u64::from(width) * u64::from(height);
        let io = |slot, o, l| {
            vec![
                ("input", Buffer(Input)),
                (o, Buffer(slot)),
                (l, vu64(count)),
            ]
        };
        let iw = |i, o, on, ln| {
            vec![
                ("input", Buffer(i)),
                ("width", vu(width)),
                (on, Buffer(o)),
                (ln, vu64(count)),
            ]
        };
        let iwh = |i, w, h, o, on, ln| {
            vec![
                ("input", Buffer(i)),
                (w, vu(width)),
                (h, vu(height)),
                (on, Buffer(o)),
                (ln, vu64(count)),
            ]
        };
        let io_s = || io(Output, "out", "out_len");
        let io_l = || io(Output, "output", "output_count");
        let iwh_s = |w, h, o| iwh(Input, w, h, o, "out", "out_len");
        let iwh_l = || iwh(Input, "width", "height", Output, "output", "output_count");
        let iw_l = |i, o| iw(i, o, "output", "output_count");
        let vert = |in_n, mid_n, out_n, len_n| {
            vec![
                (in_n, Buffer(Input)),
                (mid_n, Buffer(Scratch)),
                ("width", vu(width)),
                ("height", vu(height)),
                (out_n, Buffer(Output)),
                (len_n, vu64(count)),
            ]
        };
        let blur_pair = |i, m, o, r| {
            vec![
                pass("sharpen_blur_horizontal", iw_l(i, m), [("radius", vu(r))]),
                pass(
                    "sharpen_blur_vertical",
                    iwh(m, "width", "height", o, "output", "output_count"),
                    [("radius", vu(r))],
                ),
            ]
        };
        let scatter = |kernel, threshold, args: [Arg; 5]| {
            vec![
                pass(
                    "lens_highlights",
                    io(Scratch, "out", "out_len"),
                    [("threshold", vf(threshold))],
                ),
                pass(kernel, vert("input", "highlights", "out", "out_len"), args),
            ]
        };
        let sampled_blur = |k, c: panko::Vec2, amounts: &[f32], samples| {
            one(
                k,
                iwh_l(),
                [(
                    "params",
                    pack(|b| {
                        b.f32s(&[c.x, c.y]).f32s(amounts).u32(samples);
                    }),
                )],
            )
        };

        match *self {
            Self::CornerPin(parameters) => one(
                "corner_pin",
                vec![
                    ("input", Buffer(Input)),
                    (
                        "params",
                        pack(|b| {
                            for point in parameters.corners {
                                b.f32s(&point.to_array());
                            }
                            b.u32(width)
                                .u32(height)
                                .f32s(&parameters.inverse_homography.to_cols_array())
                                .f32(parameters.perspective);
                        }),
                    ),
                    ("out", Buffer(Output)),
                    ("out_len", vu64(count)),
                ],
                [],
            ),
            Self::DropShadow(p) => {
                let prm = || {
                    pack(|b| {
                        b.f32s(&p.offset.to_array()).u32(p.radius).u32(p.color);
                    })
                };
                vec![
                    pass(
                        "drop_shadow_horizontal",
                        iwh_s("width", "height", Scratch),
                        [("params", prm())],
                    ),
                    pass(
                        "drop_shadow_vertical",
                        vert("input", "horizontal", "out", "out_len"),
                        [("params", prm())],
                    ),
                ]
            }
            Self::GlowBloom {
                halation_tint,
                threshold,
                radius,
                intensity,
            } => vec![
                pass(
                    "glow_bloom_horizontal",
                    iw_l(Input, Scratch),
                    [
                        ("threshold", vf(threshold)),
                        ("radius_u", vu(radius)),
                        ("halation", vu(u32::from(halation_tint.is_some()))),
                    ],
                ),
                pass(
                    "glow_bloom_vertical",
                    vert("input", "horizontal", "output", "output_count"),
                    [
                        ("radius_u", vu(radius)),
                        ("intensity", vf(intensity)),
                        ("halation", vu(u32::from(halation_tint.is_some()))),
                        ("tint", vu(halation_tint.unwrap_or_default())),
                    ],
                ),
            ],
            Self::TurbulentDisplacement {
                amount,
                scale,
                detail,
                evolution,
                seed,
            } => one(
                "turbulent_displacement",
                iwh_s("w", "h", Output),
                [
                    ("amount", vf(amount)),
                    ("scale", vf(scale)),
                    ("detail", vu(detail)),
                    ("evolution", vf(evolution)),
                    ("seed", vu(seed)),
                ],
            ),
            Self::ChromaKey(p) => one(
                "chroma_key",
                io_l(),
                [(
                    "params",
                    pack(|b| {
                        b.color(p.key).f32s(&[p.similarity, p.softness, p.spill]);
                    }),
                )],
            ),
            Self::BulgePinch {
                center,
                radius_fraction,
                strength: val,
            }
            | Self::Twirl {
                center,
                radius_fraction,
                angle: val,
            } => one(
                if matches!(self, Self::BulgePinch { .. }) {
                    "bulge_pinch"
                } else {
                    "twirl"
                },
                iwh_s("w", "h", Output),
                [(
                    "params",
                    vfs(&[
                        center.x,
                        center.y,
                        radius_fraction * width.min(height) as f32,
                        val,
                    ]),
                )],
            ),
            Self::WaveRipple(p) => one(
                "wave_ripple",
                iwh_s("w", "h", Output),
                [(
                    "params",
                    vfs(&[p.amplitude, p.wavelength, p.angle, p.phase]),
                )],
            ),
            Self::DisplacementMap {
                amount,
                scale,
                phase,
            } => one(
                "displacement_map",
                iwh_s("w", "h", Output),
                [
                    ("amount", vf(amount)),
                    ("scale", vf(scale)),
                    ("phase", vf(phase)),
                ],
            ),
            Self::Fisheye { intensity, center } => one(
                "fisheye",
                iwh_s("width", "height", Output),
                [
                    ("intensity", vf(intensity)),
                    ("center_value", vfs(&center.to_array())),
                ],
            ),
            Self::LensDistortion { distortion, center } => one(
                "lens_distortion",
                iwh_s("w", "h", Output),
                [
                    ("distortion", vf(distortion)),
                    ("center", vfs(&center.to_array())),
                ],
            ),
            Self::Kaleidoscope(p) => one(
                "kaleidoscope",
                iwh_s("w", "h", Output),
                [(
                    "params",
                    pack(|b| {
                        b.f32s(&p.center.to_array()).u32(p.segments).f32(p.rotation);
                    }),
                )],
            ),
            Self::ChannelMixer(m) => one(
                "channel_mixer",
                io_s(),
                [(
                    "params",
                    pack(|b| {
                        b.f32s(&m.to_cols_array());
                    }),
                )],
            ),
            Self::ColorizeDuotone(p) => one(
                "colorize_duotone",
                io_s(),
                [(
                    "params",
                    pack(|b| {
                        b.color(p.shadow).color(p.highlight);
                    }),
                )],
            ),
            Self::Threshold(p) => one(
                "threshold",
                io_s(),
                [(
                    "params",
                    pack(|b| {
                        b.color(p.low).color(p.high).f32(p.threshold);
                    }),
                )],
            ),
            Self::EdgeDetection(p) => one(
                "edge_detection",
                iwh_s("width", "height", Output),
                [(
                    "params",
                    pack(|b| {
                        b.color(p.edge).color(p.background).f32(p.amount);
                    }),
                )],
            ),
            Self::FilmGrain {
                amount,
                size,
                colored,
                seed,
            } => one(
                "film_grain",
                iw(Input, Output, "out", "out_len"),
                [
                    ("amount", vf(amount)),
                    ("size", vf(size)),
                    ("colored", vf(colored)),
                    ("seed", vf(seed)),
                ],
            ),
            Self::ScanlinesCrt(p) => one(
                "scanlines_crt",
                iwh_s("width", "height", Output),
                [(
                    "params",
                    vfs(&[p.spacing, p.intensity, p.curvature, p.mask]),
                )],
            ),
            Self::Halftone(p) => one(
                "halftone",
                iw(Input, Output, "out", "out_len"),
                [(
                    "params",
                    pack(|b| {
                        b.f32s(&[p.size, p.angle, p.contrast])
                            .u32(p.mode)
                            .f32s(&[p.channel_offset, p.channel_angle_offset]);
                    }),
                )],
            ),
            Self::AlphaOutline { radius, color } => vec![
                pass(
                    "alpha_outline_horizontal",
                    iw(Input, Scratch, "out", "out_len"),
                    [("radius", vu(radius))],
                ),
                pass(
                    "alpha_outline_vertical",
                    vert("input", "horizontal", "out", "out_len"),
                    [("radius", vu(radius)), ("outline_value", vu(color))],
                ),
            ],
            Self::Erode(r) | Self::Dilate(r) => {
                let (h, v) = if matches!(self, Self::Erode(_)) {
                    ("erode_horizontal", "erode_vertical")
                } else {
                    ("dilate_horizontal", "dilate_vertical")
                };
                vec![
                    pass(h, iw_l(Input, Scratch), [("radius", vu(r))]),
                    pass(
                        v,
                        vert("source", "horizontal", "output", "output_count"),
                        [("radius", vu(r))],
                    ),
                ]
            }
            Self::Kuwahara {
                radius,
                generalized,
            } => vec![
                pass(
                    "kuwahara_horizontal_statistics",
                    iw_l(Input, Scratch),
                    [("radius", vu(radius))],
                ),
                pass(
                    "kuwahara_vertical",
                    vert("input", "statistics", "output", "output_count"),
                    [("radius", vu(radius)), ("generalized", vb(generalized))],
                ),
            ],
            Self::PixelateMosaic {
                block_width,
                block_height,
            } => one(
                "pixelate_mosaic",
                iwh_s("width", "height", Output),
                [
                    ("block_width", vu(block_width)),
                    ("block_height", vu(block_height)),
                ],
            ),
            Self::Dots { size, background } => {
                let (cell, cols, rows) = Self::dots_grid(width, height, size);
                vec![
                    pass(
                        "dots_horizontal",
                        vec![
                            ("input", Buffer(Input)),
                            ("scratch", Buffer(Scratch)),
                            ("width", vu(width)),
                            ("height", vu(height)),
                            ("cols", vu(cols)),
                            ("cell", vf(cell)),
                        ],
                        [],
                    )
                    .with_extent([cols as usize, height as usize, 1]),
                    pass(
                        "dots_vertical",
                        vec![
                            ("scratch", Buffer(Scratch)),
                            ("height", vu(height)),
                            ("cols", vu(cols)),
                            ("rows", vu(rows)),
                            ("cell", vf(cell)),
                            ("background", vu(background)),
                        ],
                        [],
                    )
                    .with_extent([cols as usize, rows as usize, 1]),
                    pass(
                        "dots_render",
                        vec![
                            ("cells", Buffer(Scratch)),
                            ("out", Buffer(Output)),
                            ("width", vu(width)),
                            ("height", vu(height)),
                            ("cols", vu(cols)),
                            ("rows", vu(rows)),
                            ("cell", vf(cell)),
                            ("background", vu(background)),
                        ],
                        [],
                    )
                    .with_extent([width as usize, height as usize, 1]),
                ]
            }
            Self::TransitionPixelate(b) => Self::PixelateMosaic {
                block_width: b,
                block_height: b,
            }
            .passes(width, height),
            Self::ChromaticAberration(offsets) => one(
                "chromatic_aberration",
                iwh_s("width", "height", Output),
                [("params", vfs(&offsets))],
            ),
            Self::Emboss {
                direction,
                depth,
                amount,
            } => one(
                "emboss",
                iwh_s("width", "height", Output),
                [
                    ("direction", vf(direction)),
                    ("depth", vf(depth)),
                    ("amount", vf(amount)),
                ],
            ),
            Self::LumaKey {
                threshold,
                softness,
                invert,
            } => one(
                "luma_key",
                io_l(),
                [
                    ("threshold", vf(threshold)),
                    ("softness", vf(softness)),
                    ("invert", vb(invert)),
                ],
            ),
            Self::DirectionalBlur { radius, angle } => one(
                "directional_blur",
                iwh_l(),
                [("radius", vu(radius)), ("angle", vf(angle))],
            ),
            Self::LensFlare {
                center,
                scale,
                intensity,
                ghosts,
                tint,
            } => one(
                "lens_flare",
                iwh_s("w", "h", Output),
                [
                    ("center", vfs(&center.to_array())),
                    ("scale", vf(scale)),
                    ("intensity", vf(intensity)),
                    ("ghosts", vf(ghosts)),
                    ("tint", vu(tint)),
                ],
            ),
            Self::Diffraction {
                threshold,
                radius,
                angle,
                axes,
                intensity,
                tint,
            } => scatter(
                "diffraction",
                threshold,
                [
                    ("radius", vf(radius)),
                    ("angle", vf(angle)),
                    ("axes", vu(axes)),
                    ("intensity", vf(intensity)),
                    ("tint", vu(tint)),
                ],
            ),
            Self::LightRays {
                center,
                threshold,
                distance,
                intensity,
                samples,
                tint,
            } => scatter(
                "light_rays",
                threshold,
                [
                    ("center", vfs(&center.to_array())),
                    ("reach", vf(distance)),
                    ("intensity", vf(intensity)),
                    ("samples", vu(samples)),
                    ("tint", vu(tint)),
                ],
            ),
            Self::LightLeaks {
                center,
                scale,
                angle,
                phase,
                intensity,
                tint,
            } => one(
                "light_leaks",
                iwh_s("w", "h", Output),
                [
                    ("center", vfs(&center.to_array())),
                    ("scale", vf(scale)),
                    ("angle", vf(angle)),
                    ("phase", vf(phase)),
                    ("intensity", vf(intensity)),
                    ("tint", vu(tint)),
                ],
            ),
            Self::LightSweep {
                center,
                width: band,
                angle,
                intensity,
                tint,
            } => one(
                "light_sweep",
                iwh_s("w", "h", Output),
                [
                    ("center", vfs(&center.to_array())),
                    ("band", vf(band)),
                    ("angle", vf(angle)),
                    ("intensity", vf(intensity)),
                    ("tint", vu(tint)),
                ],
            ),
            Self::ApertureBlur {
                radius,
                blades,
                roundness,
                angle,
                gain,
                samples,
                focus,
            } => one(
                "aperture_blur",
                iwh_s("w", "h", Output),
                [
                    ("radius", vf(radius)),
                    ("blades", vu(blades)),
                    ("roundness", vf(roundness)),
                    ("angle", vf(angle)),
                    ("gain", vf(gain)),
                    ("samples", vu(samples)),
                    ("tilt", vu(u32::from(focus.is_some()))),
                    (
                        "center",
                        vfs(&focus.map_or(panko::Vec2::ZERO, |f| f.center).to_array()),
                    ),
                    ("band", vf(focus.map_or(0.0, |f| f.width))),
                    ("feather", vf(focus.map_or(0.0, |f| f.feather))),
                ],
            ),
            Self::ZoomBlur(p) => sampled_blur(
                "zoom_blur",
                p.center,
                &[p.strength, p.color_split],
                p.samples,
            ),
            Self::RadialBlur(p) => sampled_blur("radial_blur", p.center, &[p.angle], p.samples),
            Self::Sharpen { amount, radius } => {
                let mut passes = blur_pair(Input, Output, Scratch, radius);
                passes.push(pass(
                    "unsharp_mask",
                    vec![
                        ("original", Buffer(Input)),
                        ("blurred", Buffer(Scratch)),
                        ("output", Buffer(Output)),
                        ("output_count", vu64(count)),
                        ("amount", vf(amount)),
                    ],
                    [],
                ));
                passes
            }
            Self::Glitch {
                strength,
                color_split,
                blocks,
                seed,
            } => one(
                "glitch",
                iwh_s("w", "h", Output),
                [
                    ("strength", vf(strength)),
                    ("color_split", vf(color_split)),
                    ("blocks", vf(blocks)),
                    ("seed", vu(seed)),
                ],
            ),
            Self::TransitionBlur(radius) => blur_pair(Input, Scratch, Output, radius),
            Self::TransitionMask(m) => {
                let c = if m.normalized_center {
                    m.center * panko::Vec2::new(width as f32, height as f32)
                } else {
                    m.center
                };
                one(
                    "visual_transition_mask",
                    iwh_l(),
                    [(
                        "params",
                        pack(|b| {
                            b.u32(m.kind as u32)
                                .f32s(&[m.visibility, m.angle_degrees, m.softness, c.x, c.y])
                                .u32(m.grain_size)
                                .f32s(&[
                                    m.line_variation,
                                    m.grid_direction.x,
                                    m.grid_direction.y,
                                    m.grid_midpoint_radius,
                                ])
                                .u32(m.grid_shape as u32);
                        }),
                    )],
                )
            }
            Self::Posterize(levels) => one("posterize", io_s(), [("levels", vf(levels))]),
            Self::Mirror {
                horizontal,
                vertical,
            } => one(
                "mirror",
                iwh_s("w", "h", Output),
                [("horizontal", vu(horizontal)), ("vertical", vu(vertical))],
            ),
            Self::Vignette {
                amount,
                midpoint,
                softness,
            } => one(
                "vignette",
                iwh_s("width", "height", Output),
                [
                    ("amount", vf(amount)),
                    ("midpoint", vf(midpoint)),
                    ("softness", vf(softness)),
                ],
            ),
            Self::Invert(amount) => one("invert", io_s(), [("amount", vf(amount))]),
            Self::ColorCorrection(p) => one(
                "color_correction",
                io_s(),
                [(
                    "params",
                    vfs(&[
                        p.exposure,
                        p.gamma,
                        p.temperature,
                        p.tint,
                        p.brightness,
                        p.contrast,
                        p.hue_turns,
                        p.saturation,
                        p.value,
                    ]),
                )],
            ),
            Self::GaussianBlur {
                radius_x,
                radius_y,
                blur_rgb,
                blur_alpha,
            } => {
                let (fft_x, fft_y) = (
                    radius_x >= GAUSSIAN_FFT_MIN_RADIUS,
                    radius_y >= GAUSSIAN_FFT_MIN_RADIUS,
                );
                let mut h = vec![
                    ("input", Buffer(Input)),
                    ("width", vu(width)),
                    ("output", Buffer(Scratch)),
                ];
                h.extend((!fft_x).then_some(("output_count", vu64(count))));
                h.push(("radius", vu(radius_x)));
                let mut v = vec![
                    ("input", Buffer(Scratch)),
                    ("original", Buffer(Input)),
                    ("width", vu(width)),
                    ("height", vu(height)),
                    ("output", Buffer(Output)),
                ];
                v.extend((!fft_y).then_some(("output_count", vu64(count))));
                let [w, h_len] = [width as usize, height as usize];
                let mut horiz = pass(
                    if fft_x {
                        GAUSSIAN_FFT_HORIZONTAL
                    } else {
                        "gaussian_blur_horizontal"
                    },
                    h,
                    [],
                );
                if fft_x {
                    horiz = horiz.with_extent([w.next_multiple_of(GAUSSIAN_FFT_TILE), h_len, 1]);
                }
                let mut vert = pass(
                    if fft_y {
                        GAUSSIAN_FFT_VERTICAL
                    } else {
                        "gaussian_blur_vertical"
                    },
                    v,
                    [
                        ("radius", vu(radius_y)),
                        ("blur_rgb", vb(blur_rgb)),
                        ("blur_alpha", vb(blur_alpha)),
                    ],
                );
                if fft_y {
                    vert = vert.with_extent([h_len.next_multiple_of(GAUSSIAN_FFT_TILE), w, 1]);
                }
                vec![horiz, vert]
            }
        }
    }
}
