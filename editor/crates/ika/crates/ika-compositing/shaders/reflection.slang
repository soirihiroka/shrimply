import abi;

[shader("compute")] void reflect_abi(
    uniform AffineStabilizationParams affine_stabilization,
    uniform CornerPinParams corner_pin,
    uniform BulgePinchParams bulge_pinch,
    uniform ChannelMixerParams channel_mixer,
    uniform ChromaticAberrationParams chromatic_aberration,
    uniform ColorCorrectionParams color_correction,
    uniform ColorGradingSettings color_grading,
    uniform ColorizeDuotoneParams colorize_duotone,
    uniform RadialBlurParams radial_blur, uniform ZoomBlurParams zoom_blur,
    uniform DitheringParams dithering, uniform DropShadowParams drop_shadow,
    uniform EdgeDetectionParams edge_detection,
    uniform KaleidoscopeParams kaleidoscope, uniform MaskParams mask,
    uniform AlphaMaskParams alpha_mask,
    uniform ShapeAlphaMaskParams shape_alpha_mask,
    uniform ScanlinesCrtParams scanlines_crt, uniform HalftoneParams halftone,
    uniform ThresholdParams threshold, uniform TwirlParams twirl,
    uniform WaveRippleParams wave_ripple, uniform Nv12LayerParams nv12_layer,
    uniform ChromaKeyParams chroma_key,
    uniform VisualTransitionMaskParams visual_transition,
    uniform Sam2ProxyParams sam2_proxy, uniform Sam2MaskParams sam2_mask,
    uniform TransparentFillMaskParams transparent_fill,
    [RustType("shrimply_project_types::GridShape")]
    uniform GridShape grid_shape,
    [RustType("panko::LayerBlendMode")]
    uniform LayerBlendMode layer_blend_mode,
    [RustType("ika_compositing::VideoSampleMethod")]
    uniform VideoSampleMethod video_sample_method,
    [RustType("ika_compositing::ColorGradingTransfer")]
    uniform ColorGradingTransfer color_grading_transfer,
    [RustType("ika_compositing::ColorGradingGamut")]
    uniform ColorGradingGamut color_grading_gamut) {}
