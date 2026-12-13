use super::*;

type Arg = (&'static str, Value);

fn pass(kernel: &'static str, mut base: Vec<Arg>, extra: impl IntoIterator<Item = Arg>) -> Pass {
    base.extend(extra);
    Pass {
        kernel,
        arguments: base,
    }
}

fn color_floats(color: panko::Color<f32>) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

impl PixelEffect {
    pub fn passes(&self, width: u32, height: u32) -> Vec<Pass> {
        use BufferSlot::{Input, Output, Scratch};
        use Value::{Bool, Buffer, F32, Floats, U32, U64};

        let count = u64::from(width) * u64::from(height);
        let io_short = || {
            vec![
                ("input", Buffer(Input)),
                ("out", Buffer(Output)),
                ("out_len", U64(count)),
            ]
        };
        let io_long = || {
            vec![
                ("input", Buffer(Input)),
                ("output", Buffer(Output)),
                ("output_count", U64(count)),
            ]
        };
        let iwh_short = |w_name, h_name, out_slot| {
            vec![
                ("input", Buffer(Input)),
                (w_name, U32(width)),
                (h_name, U32(height)),
                ("out", Buffer(out_slot)),
                ("out_len", U64(count)),
            ]
        };
        let iwh_long = || {
            vec![
                ("input", Buffer(Input)),
                ("width", U32(width)),
                ("height", U32(height)),
                ("output", Buffer(Output)),
                ("output_count", U64(count)),
            ]
        };
        let iw_long = |in_slot, out_slot| {
            vec![
                ("input", Buffer(in_slot)),
                ("width", U32(width)),
                ("output", Buffer(out_slot)),
                ("output_count", U64(count)),
            ]
        };
        let blur_pair = |in_slot, mid_slot, out_slot, radius| {
            vec![
                pass(
                    "sharpen_blur_horizontal",
                    iw_long(in_slot, mid_slot),
                    [("radius", U32(radius))],
                ),
                pass(
                    "sharpen_blur_vertical",
                    vec![
                        ("input", Buffer(mid_slot)),
                        ("width", U32(width)),
                        ("height", U32(height)),
                        ("output", Buffer(out_slot)),
                        ("output_count", U64(count)),
                        ("radius", U32(radius)),
                    ],
                    [],
                ),
            ]
        };

        match *self {
            Self::CornerPin(parameters) => vec![pass(
                "corner_pin",
                vec![
                    (
                        "params",
                        Value::CornerPin {
                            parameters,
                            width,
                            height,
                        },
                    ),
                    ("out", Buffer(Output)),
                    ("out_len", U64(count)),
                ],
                [],
            )],
            Self::DropShadow(params) => vec![
                pass(
                    "drop_shadow_horizontal",
                    iwh_short("width", "height", Scratch),
                    [("params", Value::DropShadow(params))],
                ),
                pass(
                    "drop_shadow_vertical",
                    vec![
                        ("input", Buffer(Input)),
                        ("horizontal", Buffer(Scratch)),
                        ("width", U32(width)),
                        ("height", U32(height)),
                        ("out", Buffer(Output)),
                        ("out_len", U64(count)),
                        ("params", Value::DropShadow(params)),
                    ],
                    [],
                ),
            ],
            Self::GlowBloom {
                threshold,
                radius,
                intensity,
            } => vec![
                pass(
                    "glow_bloom_horizontal",
                    iw_long(Input, Scratch),
                    [("threshold", F32(threshold)), ("radius_u", U32(radius))],
                ),
                pass(
                    "glow_bloom_vertical",
                    vec![
                        ("input", Buffer(Input)),
                        ("horizontal", Buffer(Scratch)),
                        ("width", U32(width)),
                        ("height", U32(height)),
                        ("output", Buffer(Output)),
                        ("output_count", U64(count)),
                        ("radius_u", U32(radius)),
                        ("intensity", F32(intensity)),
                    ],
                    [],
                ),
            ],
            Self::ChromaKey(p) => {
                let mut floats = color_floats(p.key).to_vec();
                floats.extend([p.similarity, p.softness, p.spill]);
                vec![pass("chroma_key", io_long(), [("params", Floats(floats))])]
            }
            Self::BulgePinch {
                center,
                radius_fraction,
                strength: value,
            }
            | Self::Twirl {
                center,
                radius_fraction,
                angle: value,
            } => vec![pass(
                if matches!(self, Self::BulgePinch { .. }) {
                    "bulge_pinch"
                } else {
                    "twirl"
                },
                iwh_short("w", "h", Output),
                [(
                    "params",
                    Floats(vec![
                        center.x,
                        center.y,
                        radius_fraction * width.min(height) as f32,
                        value,
                    ]),
                )],
            )],
            Self::WaveRipple(p) => vec![pass(
                "wave_ripple",
                iwh_short("w", "h", Output),
                [(
                    "params",
                    Floats(vec![p.amplitude, p.wavelength, p.angle, p.phase]),
                )],
            )],
            Self::DisplacementMap {
                amount,
                scale,
                phase,
            } => vec![pass(
                "displacement_map",
                iwh_short("w", "h", Output),
                [
                    ("amount", F32(amount)),
                    ("scale", F32(scale)),
                    ("phase", F32(phase)),
                ],
            )],
            Self::Fisheye { intensity, center } => vec![pass(
                "fisheye",
                iwh_short("width", "height", Output),
                [
                    ("intensity", F32(intensity)),
                    ("center_value", Floats(center.to_array().to_vec())),
                ],
            )],
            Self::LensDistortion { distortion, center } => vec![pass(
                "lens_distortion",
                iwh_short("w", "h", Output),
                [
                    ("distortion", F32(distortion)),
                    ("center", Floats(center.to_array().to_vec())),
                ],
            )],
            Self::Kaleidoscope(params) => vec![pass(
                "kaleidoscope",
                iwh_short("w", "h", Output),
                [("params", Value::Kaleidoscope(params))],
            )],
            Self::ChannelMixer(matrix) => vec![pass(
                "channel_mixer",
                io_short(),
                [("params", Value::ChannelMixer(matrix))],
            )],
            Self::ColorizeDuotone(p) => {
                let mut floats = color_floats(p.shadow).to_vec();
                floats.extend(color_floats(p.highlight));
                vec![pass(
                    "colorize_duotone",
                    io_short(),
                    [("params", Floats(floats))],
                )]
            }
            Self::Threshold(p) => {
                let mut floats = color_floats(p.low).to_vec();
                floats.extend(color_floats(p.high));
                floats.push(p.threshold);
                vec![pass("threshold", io_short(), [("params", Floats(floats))])]
            }
            Self::EdgeDetection(p) => {
                let mut floats = color_floats(p.edge).to_vec();
                floats.extend(color_floats(p.background));
                floats.push(p.amount);
                vec![pass(
                    "edge_detection",
                    iwh_short("width", "height", Output),
                    [("params", Floats(floats))],
                )]
            }
            Self::FilmGrain {
                amount,
                size,
                colored,
                seed,
            } => vec![pass(
                "film_grain",
                vec![
                    ("input", Buffer(Input)),
                    ("width", U32(width)),
                    ("out", Buffer(Output)),
                    ("out_len", U64(count)),
                ],
                [
                    ("amount", F32(amount)),
                    ("size", F32(size)),
                    ("colored", F32(colored)),
                    ("seed", F32(seed)),
                ],
            )],
            Self::ScanlinesCrt(p) => vec![pass(
                "scanlines_crt",
                iwh_short("width", "height", Output),
                [(
                    "params",
                    Floats(vec![p.spacing, p.intensity, p.curvature, p.mask]),
                )],
            )],
            Self::Halftone(params) => vec![pass(
                "halftone",
                vec![
                    ("input", Buffer(Input)),
                    ("width", U32(width)),
                    ("out", Buffer(Output)),
                    ("out_len", U64(count)),
                ],
                [("params", Value::Halftone(params))],
            )],
            Self::AlphaOutline { radius, color } => vec![
                pass(
                    "alpha_outline_horizontal",
                    vec![
                        ("input", Buffer(Input)),
                        ("width", U32(width)),
                        ("out", Buffer(Scratch)),
                        ("out_len", U64(count)),
                        ("radius", U32(radius)),
                    ],
                    [],
                ),
                pass(
                    "alpha_outline_vertical",
                    vec![
                        ("input", Buffer(Input)),
                        ("horizontal", Buffer(Scratch)),
                        ("width", U32(width)),
                        ("height", U32(height)),
                        ("out", Buffer(Output)),
                        ("out_len", U64(count)),
                        ("radius", U32(radius)),
                        ("outline_value", U32(color)),
                    ],
                    [],
                ),
            ],
            Self::Erode(radius) | Self::Dilate(radius) => {
                let (h, v) = if matches!(self, Self::Erode(_)) {
                    ("erode_horizontal", "erode_vertical")
                } else {
                    ("dilate_horizontal", "dilate_vertical")
                };
                vec![
                    pass(h, iw_long(Input, Scratch), [("radius", U32(radius))]),
                    pass(
                        v,
                        vec![
                            ("source", Buffer(Input)),
                            ("horizontal", Buffer(Scratch)),
                            ("width", U32(width)),
                            ("height", U32(height)),
                            ("output", Buffer(Output)),
                            ("output_count", U64(count)),
                            ("radius", U32(radius)),
                        ],
                        [],
                    ),
                ]
            }
            Self::Kuwahara {
                radius,
                generalized,
            } => vec![
                pass(
                    "kuwahara_horizontal_statistics",
                    iw_long(Input, Scratch),
                    [("radius", U32(radius))],
                ),
                pass(
                    "kuwahara_vertical",
                    vec![
                        ("input", Buffer(Input)),
                        ("statistics", Buffer(Scratch)),
                        ("width", U32(width)),
                        ("height", U32(height)),
                        ("output", Buffer(Output)),
                        ("output_count", U64(count)),
                        ("radius", U32(radius)),
                        ("generalized", Bool(generalized)),
                    ],
                    [],
                ),
            ],
            Self::PixelateMosaic {
                block_width,
                block_height,
            } => vec![pass(
                "pixelate_mosaic",
                iwh_short("width", "height", Output),
                [
                    ("block_width", U32(block_width)),
                    ("block_height", U32(block_height)),
                ],
            )],
            Self::TransitionPixelate(block_size) => Self::PixelateMosaic {
                block_width: block_size,
                block_height: block_size,
            }
            .passes(width, height),
            Self::ChromaticAberration(offsets) => vec![pass(
                "chromatic_aberration",
                iwh_short("width", "height", Output),
                [("params", Floats(offsets.to_vec()))],
            )],
            Self::Emboss {
                direction,
                depth,
                amount,
            } => vec![pass(
                "emboss",
                iwh_short("width", "height", Output),
                [
                    ("direction", F32(direction)),
                    ("depth", F32(depth)),
                    ("amount", F32(amount)),
                ],
            )],
            Self::LumaKey {
                threshold,
                softness,
                invert,
            } => vec![pass(
                "luma_key",
                io_long(),
                [
                    ("threshold", F32(threshold)),
                    ("softness", F32(softness)),
                    ("invert", Bool(invert)),
                ],
            )],
            Self::DirectionalBlur { radius, angle } => vec![pass(
                "directional_blur",
                iwh_long(),
                [("radius", U32(radius)), ("angle", F32(angle))],
            )],
            Self::ZoomBlur(p) => vec![pass(
                "zoom_blur",
                iwh_long(),
                [(
                    "params",
                    Value::SampledBlur {
                        center: p.center,
                        amount: p.strength,
                        samples: p.samples,
                    },
                )],
            )],
            Self::RadialBlur(p) => vec![pass(
                "radial_blur",
                iwh_long(),
                [(
                    "params",
                    Value::SampledBlur {
                        center: p.center,
                        amount: p.angle,
                        samples: p.samples,
                    },
                )],
            )],
            Self::Sharpen { amount, radius } => {
                let mut passes = blur_pair(Input, Output, Scratch, radius);
                passes.push(pass(
                    "unsharp_mask",
                    vec![
                        ("original", Buffer(Input)),
                        ("blurred", Buffer(Scratch)),
                        ("output", Buffer(Output)),
                        ("output_count", U64(count)),
                        ("amount", F32(amount)),
                    ],
                    [],
                ));
                passes
            }
            Self::TransitionBlur(radius) => blur_pair(Input, Scratch, Output, radius),
            Self::TransitionMask(mask) => vec![pass(
                "visual_transition_mask",
                iwh_long(),
                [(
                    "params",
                    Value::TransitionMask(crate::VisualTransitionMaskParams {
                        kind: mask.kind,
                        visibility: mask.visibility,
                        angle_degrees: mask.angle_degrees,
                        softness: mask.softness,
                        center: if mask.normalized_center {
                            mask.center * panko::Vec2::new(width as f32, height as f32)
                        } else {
                            mask.center
                        },
                        grain_size: mask.grain_size,
                        line_variation: mask.line_variation,
                        circle_direction: mask.circle_direction,
                        circle_growth_feather: mask.circle_growth_feather,
                    }),
                )],
            )],
            Self::Posterize(levels) => {
                vec![pass("posterize", io_short(), [("levels", F32(levels))])]
            }
            Self::Mirror {
                horizontal,
                vertical,
            } => vec![pass(
                "mirror",
                iwh_short("w", "h", Output),
                [("horizontal", U32(horizontal)), ("vertical", U32(vertical))],
            )],
            Self::Vignette {
                amount,
                midpoint,
                softness,
            } => vec![pass(
                "vignette",
                iwh_short("width", "height", Output),
                [
                    ("amount", F32(amount)),
                    ("midpoint", F32(midpoint)),
                    ("softness", F32(softness)),
                ],
            )],
            Self::Invert(amount) => vec![pass("invert", io_short(), [("amount", F32(amount))])],
            Self::ColorCorrection(params) => vec![pass(
                "color_correction",
                io_short(),
                [("params", Value::ColorCorrection(params))],
            )],
            Self::GaussianBlur {
                radius_x,
                radius_y,
                blur_rgb,
                blur_alpha,
            } => {
                let fft_x = radius_x >= GAUSSIAN_FFT_MIN_RADIUS;
                let fft_y = radius_y >= GAUSSIAN_FFT_MIN_RADIUS;
                let mut h = vec![
                    ("input", Buffer(Input)),
                    ("width", U32(width)),
                    ("output", Buffer(Scratch)),
                ];
                h.extend((!fft_x).then_some(("output_count", U64(count))));
                h.push(("radius", U32(radius_x)));
                let mut v = vec![
                    ("input", Buffer(Scratch)),
                    ("original", Buffer(Input)),
                    ("width", U32(width)),
                    ("height", U32(height)),
                    ("output", Buffer(Output)),
                ];
                v.extend((!fft_y).then_some(("output_count", U64(count))));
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
                            ("radius", U32(radius_y)),
                            ("blur_rgb", Bool(blur_rgb)),
                            ("blur_alpha", Bool(blur_alpha)),
                        ],
                    ),
                ]
            }
        }
    }
}
