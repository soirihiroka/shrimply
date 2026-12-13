//! Ordered dispatch inputs for the existing Slang pixel kernels. Backends own
//! allocation and argument binding; pass order and resolved values are shared.
use crate::ColorCorrectionParams;

#[derive(Clone, Copy)]
pub struct CornerPin {
    pub inverse_homography: panko::Mat3,
    pub corners: [panko::Vec2; 4],
    pub perspective: f32,
}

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

pub enum Value {
    CornerPin {
        parameters: CornerPin,
        width: u32,
        height: u32,
    },
    DropShadow(crate::DropShadowParams),
    Kaleidoscope(crate::KaleidoscopeParams),
    ChannelMixer(panko::Mat3),
    Halftone(crate::HalftoneParams),
    Buffer(BufferSlot),
    U32(u32),
    U64(u64),
    F32(f32),
    Floats(Vec<f32>),
    SampledBlur {
        center: panko::Vec2,
        amount: f32,
        samples: u32,
    },
    Bool(bool),
    ColorCorrection(ColorCorrectionParams),
    TransitionMask(crate::VisualTransitionMaskParams),
}

fn push_f32s(bytes: &mut Vec<u8>, values: &[f32]) {
    bytes.extend(values.iter().flat_map(|value| value.to_ne_bytes()));
}

impl Value {
    /// Encode declaration-order CUDA arguments. Metal reuses matching scalar and
    /// vector layouts; matrix-containing blocks use named backend reflection.
    pub fn bytes(&self, buffer_address: impl FnOnce(BufferSlot) -> u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        match *self {
            Self::CornerPin {
                parameters,
                width,
                height,
            } => {
                for corner in parameters.corners {
                    push_f32s(&mut bytes, &corner.to_array());
                }
                bytes.extend(buffer_address(BufferSlot::Input).to_ne_bytes());
                bytes.extend(width.to_ne_bytes());
                bytes.extend(height.to_ne_bytes());
                push_f32s(&mut bytes, &parameters.inverse_homography.to_cols_array());
                bytes.extend(parameters.perspective.to_ne_bytes());
            }
            Self::DropShadow(params) => {
                push_f32s(&mut bytes, &params.offset.to_array());
                bytes.extend(params.radius.to_ne_bytes());
                bytes.extend(params.color.to_ne_bytes());
            }
            Self::Kaleidoscope(params) => {
                push_f32s(&mut bytes, &params.center.to_array());
                bytes.extend(params.segments.to_ne_bytes());
                bytes.extend(params.rotation.to_ne_bytes());
            }
            Self::ChannelMixer(matrix) => push_f32s(&mut bytes, &matrix.to_cols_array()),
            Self::Halftone(params) => {
                push_f32s(&mut bytes, &[params.size, params.angle, params.contrast]);
                bytes.extend(params.mode.to_ne_bytes());
                push_f32s(
                    &mut bytes,
                    &[params.channel_offset, params.channel_angle_offset],
                );
            }
            Self::Buffer(slot) => bytes.extend(buffer_address(slot).to_ne_bytes()),
            Self::U32(value) => bytes.extend(value.to_ne_bytes()),
            Self::U64(value) => bytes.extend(value.to_ne_bytes()),
            Self::F32(value) => bytes.extend(value.to_ne_bytes()),
            Self::Floats(ref values) => push_f32s(&mut bytes, values),
            Self::SampledBlur {
                center,
                amount,
                samples,
            } => {
                push_f32s(&mut bytes, &[center.x, center.y, amount]);
                bytes.extend(samples.to_ne_bytes());
            }
            Self::Bool(value) => bytes.push(u8::from(value)),
            Self::TransitionMask(p) => {
                bytes.extend((p.kind as u32).to_ne_bytes());
                push_f32s(
                    &mut bytes,
                    &[
                        p.visibility,
                        p.angle_degrees,
                        p.softness,
                        p.center.x,
                        p.center.y,
                    ],
                );
                bytes.extend(p.grain_size.to_ne_bytes());
                push_f32s(
                    &mut bytes,
                    &[
                        p.line_variation,
                        p.circle_direction.x,
                        p.circle_direction.y,
                        p.circle_growth_feather,
                    ],
                );
            }
            Self::ColorCorrection(p) => push_f32s(
                &mut bytes,
                &[
                    p.exposure,
                    p.gamma,
                    p.temperature,
                    p.tint,
                    p.brightness,
                    p.contrast,
                    p.hue_turns,
                    p.saturation,
                    p.value,
                ],
            ),
        }
        bytes
    }
}

pub struct Pass {
    pub kernel: &'static str,
    /// CUDA follows declaration order; Metal looks up these names in reflection.
    pub arguments: Vec<(&'static str, Value)>,
}

const GAUSSIAN_FFT_HORIZONTAL: &str = "gaussian_fft_horizontal";
const GAUSSIAN_FFT_VERTICAL: &str = "gaussian_fft_vertical";
const GAUSSIAN_FFT_MIN_RADIUS: u32 = 48;
const GAUSSIAN_FFT_TILE: usize = 256;

impl Pass {
    pub fn dispatch_extent(&self, width: u32, height: u32) -> [usize; 3] {
        let [width, height] = [width, height].map(|side| side as usize);
        match self.kernel {
            GAUSSIAN_FFT_HORIZONTAL => [width.next_multiple_of(GAUSSIAN_FFT_TILE), height, 1],
            GAUSSIAN_FFT_VERTICAL => [height.next_multiple_of(GAUSSIAN_FFT_TILE), width, 1],
            _ => [width * height, 1, 1],
        }
    }
}

pub fn needs_canvas_materialization(
    source_size: (u32, u32),
    canvas_size: (u32, u32),
    spatial_identity: bool,
) -> bool {
    !spatial_identity || source_size != canvas_size
}

/// Forward raster state shared by GPU backends until a pixel pass requires a
/// concrete canvas-sized image.
#[derive(Clone, Copy)]
pub struct SpatialState {
    pub parameters: crate::Nv12LayerParams,
    pub transform: crate::math::Mat3,
    pub texture_edges: [f32; 4],
    pub modifier_crop: [f32; 4],
    pub modifier_crop_pixels: [f32; 4],
}

impl SpatialState {
    pub fn sampled(self) -> crate::Nv12LayerParams {
        let mut parameters = self.parameters;
        (parameters.crop, parameters.padding) = crate::math::signed_edges_bounds(
            self.texture_edges,
            self.modifier_crop,
            self.modifier_crop_pixels,
            panko::Vec2::new(
                parameters.source_width as f32,
                parameters.source_height as f32,
            ),
        );
        if let Some(inverse) = crate::math::inverse_affine(self.transform) {
            parameters.inverse = inverse;
        } else {
            parameters.opacity = 0.0;
        }
        parameters
    }

    pub fn needs_materialization(self, size: (u32, u32)) -> bool {
        let parameters = self.parameters;
        let spatial_identity = parameters.kind == crate::LayerKind::Rgba
            && self.transform == crate::math::Mat3::IDENTITY
            && parameters.crop == [0.0; 4]
            && parameters.padding == [0.0; 4]
            && self.texture_edges == [0.0; 4]
            && self.modifier_crop == [0.0; 4]
            && self.modifier_crop_pixels == [0.0; 4]
            && parameters.address_mode == crate::TextureAddressMode::Transparent
            && parameters.motion_transform_count == 0;
        needs_canvas_materialization(
            (parameters.source_width, parameters.source_height),
            size,
            spatial_identity,
        )
    }

    pub fn materialization(self, size: (u32, u32)) -> (crate::Nv12LayerParams, Self) {
        let (parameters, baked) = materialization(self.parameters, size.0, size.1);
        (
            Self { parameters, ..self }.sampled(),
            Self {
                parameters: baked,
                transform: crate::math::Mat3::IDENTITY,
                texture_edges: [0.0; 4],
                modifier_crop: [0.0; 4],
                modifier_crop_pixels: [0.0; 4],
            },
        )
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

impl PixelEffect {
    pub fn is_identity(&self) -> bool {
        match self {
            Self::CornerPin(parameters) => parameters.corners == panko_geometry::UNIT_QUAD,
            Self::Erode(0) | Self::Dilate(0) | Self::Kuwahara { radius: 0, .. } => true,
            _ => false,
        }
    }

    pub fn scratch_words_per_pixel(&self) -> usize {
        // Kuwahara stores left/right RGB sums and squared luminance in the float[8]
        // statistics buffer; bloom stores a four-float premultiplied color.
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
}

/// Pixel effects operate on a canvas-sized image before layer opacity and blend
/// mode. Preserve those final compositing values while baking spatial state once.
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
    baked.rgba_pitch = width as usize * size_of::<u32>();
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

#[derive(Clone, Copy)]
pub struct TransitionMask {
    pub kind: crate::VisualTransitionMaskKind,
    pub visibility: f32,
    pub angle_degrees: f32,
    pub softness: f32,
    pub center: panko::Vec2,
    pub normalized_center: bool,
    pub grain_size: u32,
    pub line_variation: f32,
    pub circle_direction: panko::Vec2,
    pub circle_growth_feather: f32,
}

mod passes;
