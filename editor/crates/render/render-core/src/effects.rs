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
pub enum PixelEffect {
    CornerPin(CornerPin),
    DropShadow(crate::DropShadowParams),
    GlowBloom {
        threshold: f32,
        radius: u32,
        intensity: f32,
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
    ZoomBlur(crate::ZoomBlurParams),
    RadialBlur(crate::RadialBlurParams),
    TransitionMask(TransitionMask),
    TransitionGlitch {
        strength: f32,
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

/// Word order follows ColorGradingSettings in ika_types.slang. Reflected
/// fields account for backend padding before the four-component vectors.
pub fn grading_settings(e: &crate::ColorGradingSpec) -> Vec<[u8; 4]> {
    let (lut_size, is_3d, min, inv) = e.lut_layout();
    let mut words = Vec::new();
    words.extend(
        [
            e.exposure,
            e.highlight_recovery,
            e.contrast,
            e.midpoint,
            e.highlights,
            e.shadows,
            e.saturation,
            e.lut_intensity,
        ]
        .map(f32::to_ne_bytes),
    );
    words.extend(e.wb_gains().map(f32::to_ne_bytes));
    words.extend(
        [
            e.input_transfer as u32,
            e.output_transfer as u32,
            lut_size,
            is_3d,
        ]
        .map(u32::to_ne_bytes),
    );
    for values in [min, inv] {
        words.extend(values.map(f32::to_ne_bytes));
    }
    for [r, g, b] in [e.lift, e.gamma, e.gain, e.offset] {
        words.extend([r, g, b, 0.].map(f32::to_ne_bytes));
    }
    words.extend(
        [
            e.hue_shift,
            e.vibrance,
            e.mix,
            e.hue_center,
            e.hue_range,
            e.luma_min,
            e.luma_max,
        ]
        .map(f32::to_ne_bytes),
    );
    words.extend(
        [
            e.input_gamut as u32,
            e.output_gamut as u32,
            u32::from(e.lut_before_grade),
        ]
        .map(u32::to_ne_bytes),
    );
    words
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
}

const GAUSSIAN_FFT_HORIZONTAL: &str = "gaussian_fft_horizontal";
const GAUSSIAN_FFT_VERTICAL: &str = "gaussian_fft_vertical";
const GAUSSIAN_FFT_MIN_RADIUS: u32 = 48;
const GAUSSIAN_FFT_TILE: usize = 256;

impl Pass {
    pub fn dispatch_extent(&self, width: u32, height: u32) -> [usize; 3] {
        let [w, h] = [width as usize, height as usize];
        match self.kernel {
            GAUSSIAN_FFT_HORIZONTAL => [w.next_multiple_of(GAUSSIAN_FFT_TILE), h, 1],
            GAUSSIAN_FFT_VERTICAL => [h.next_multiple_of(GAUSSIAN_FFT_TILE), w, 1],
            _ => [w * h, 1, 1],
        }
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

    pub fn scratch_words_per_pixel(&self) -> usize {
        match self {
            Self::Kuwahara { .. } => 8,
            Self::GlowBloom { .. } => 4,
            Self::DropShadow(_)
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
        let io = |o, l| {
            vec![
                ("input", Buffer(Input)),
                (o, Buffer(Output)),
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
        let io_s = || io("out", "out_len");
        let io_l = || io("output", "output_count");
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
        let sampled_blur = |k, c: panko::Vec2, amt, samples| {
            one(
                k,
                iwh_l(),
                [(
                    "params",
                    pack(|b| {
                        b.f32s(&[c.x, c.y, amt]).u32(samples);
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
                threshold,
                radius,
                intensity,
            } => vec![
                pass(
                    "glow_bloom_horizontal",
                    iw_l(Input, Scratch),
                    [("threshold", vf(threshold)), ("radius_u", vu(radius))],
                ),
                pass(
                    "glow_bloom_vertical",
                    vert("input", "horizontal", "output", "output_count"),
                    [("radius_u", vu(radius)), ("intensity", vf(intensity))],
                ),
            ],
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
            Self::ZoomBlur(p) => sampled_blur("zoom_blur", p.center, p.strength, p.samples),
            Self::RadialBlur(p) => sampled_blur("radial_blur", p.center, p.angle, p.samples),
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
            Self::TransitionGlitch { strength, seed } => one(
                "transition_glitch",
                iwh_s("w", "h", Output),
                [("strength", vf(strength)), ("seed", vu(seed))],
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
                vec![
                    pass(
                        if fft_x {
                            GAUSSIAN_FFT_HORIZONTAL
                        } else {
                            "gaussian_blur_horizontal"
                        },
                        h,
                        [],
                    ),
                    pass(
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
                    ),
                ]
            }
        }
    }
}
