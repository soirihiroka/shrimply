macro_rules! center_preview {
    ($ty:ty) => {
        #[cfg(feature = "preview")]
        impl $ty {
            pub(crate) fn preview_provider(
                &self,
                target: shrimply_preview_provider_nori::PreviewTarget,
                builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
            ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
                crate::modifiers::preview::center_point(
                    self,
                    target,
                    builder,
                    |m| &m.center,
                    |m| &mut m.center,
                )
            }
        }
    };
}

macro_rules! ray_preview {
    ($ty:ty, $scale:expr, $mag:ident, $ang:ident) => {
        #[cfg(feature = "preview")]
        impl $ty {
            pub(crate) fn preview_provider(
                &self,
                target: shrimply_preview_provider_nori::PreviewTarget,
                builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
            ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
                crate::modifiers::preview::ray_angle(
                    self,
                    target,
                    builder,
                    $scale,
                    |m| (&m.$mag, &m.$ang),
                    |m| (&mut m.$mag, &mut m.$ang),
                )
            }
        }
    };
}

pub mod alpha_outline {
    use shrimply_property_model::{Color, NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct AlphaOutlineModifier("Alpha outline", ["stroke", "border", "contour", "edge"]) {
            number width = 3.0,
            color color = Color::<u8>::BLACK,
        }
        params(self) => vec![
            Param::scalar("width", "Width", &self.width, R::range(0.0, 100.0, "px")),
            Param::color("color", "Color", &self.color),
        ];
    }
}

pub mod bulge_pinch {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct BulgePinchModifier("Bulge", ["pinch", "warp", "distortion", "inflate", "squeeze"]) {
            number2 center = panko::Vec2::splat(0.5),
            number radius = 0.5,
            number strength = 0.5,
        }
        params(self) => vec![
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
            Param::scalar("radius", "Radius", &self.radius, R::UNIT_X),
            Param::scalar("strength", "Strength", &self.strength, R::SIGNED_UNIT),
        ];
    }
    center_preview!(BulgePinchModifier);
}

pub mod channel_mixer {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct ChannelMixerModifier("Channel mixer", ["RGB", "color channels", "colour channels"]) {
            number rr = 1.0, number rg = 0.0, number rb = 0.0,
            number gr = 0.0, number gg = 1.0, number gb = 0.0,
            number br = 0.0, number bg = 0.0, number bb = 1.0,
        }
        params(self) => [
            ("rr", "Red ← red", &self.rr), ("rg", "Red ← green", &self.rg), ("rb", "Red ← blue", &self.rb),
            ("gr", "Green ← red", &self.gr), ("gg", "Green ← green", &self.gg), ("gb", "Green ← blue", &self.gb),
            ("br", "Blue ← red", &self.br), ("bg", "Blue ← green", &self.bg), ("bb", "Blue ← blue", &self.bb),
        ].into_iter().map(|(f, l, v)| Param::scalar(f, l, v, R::range(-2.0, 2.0, ""))).collect();
    }
}

pub mod chroma_key {
    use shrimply_property_model::{Color, NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct ChromaKeyModifier("Chroma key", ["green screen", "blue screen", "keying"]) {
            color key_color = Color::<u8>::from_rgb(0, 255, 0),
            number similarity = 0.35,
            number softness = 0.1,
            number spill_suppression = 0.5,
        }
        params(self) => vec![
            Param::color("key_color", "Key color", &self.key_color),
            Param::scalar("similarity", "Similarity", &self.similarity, R::UNIT),
            Param::scalar("softness", "Softness", &self.softness, R::UNIT),
            Param::scalar("spill_suppression", "Spill", &self.spill_suppression, R::UNIT),
        ];
    }
}

pub mod color_correction {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct ColorCorrectionModifier("Color correction", ["color grade", "colour grade", "grading", "exposure", "contrast"]) {
            number exposure = 0.0,
            number gamma = 1.0,
            number temperature = 0.0,
            number tint = 0.0,
            number brightness = 0.0,
            number contrast = 0.0,
            number hue_degrees = 0.0,
            number saturation = 1.0,
            number value = 1.0,
        }
        params(self) => vec![
            Param::scalar("exposure", "Exposure", &self.exposure, R::range(-10.0, 10.0, "stops")),
            Param::scalar("gamma", "Gamma", &self.gamma, R::range(0.01, 10.0, "")),
            Param::scalar("temperature", "Temperature", &self.temperature, R::SIGNED_UNIT),
            Param::scalar("tint", "Tint", &self.tint, R::SIGNED_UNIT),
            Param::scalar("brightness", "Brightness", &self.brightness, R::SIGNED_UNIT),
            Param::scalar("contrast", "Contrast", &self.contrast, R::SIGNED_UNIT),
            Param::angle("hue_degrees", "Hue", &self.hue_degrees, R::DEG),
            Param::scalar("saturation", "Saturation", &self.saturation, R::range(0.0, 2.0, "")),
            Param::scalar("value", "Value", &self.value, R::range(0.0, 2.0, "")),
        ];
    }
}

pub mod colorize_duotone {
    use shrimply_property_model::{Color, Param};
    shrimply_property_model::define_modifier! {
        pub struct ColorizeDuotoneModifier("Duotone", ["colorize", "tint", "recolor", "two color", "two colour"]) {
            color shadow_color = Color::<u8>::BLACK,
            color highlight_color = Color::<u8>::WHITE,
        }
        params(self) => vec![
            Param::color("shadow_color", "Shadow color", &self.shadow_color),
            Param::color("highlight_color", "Highlight color", &self.highlight_color),
        ];
    }
}

pub mod directional_blur {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct DirectionalBlurModifier("Directional blur") {
            number radius = 10.0,
            number angle_degrees = 0.0,
        }
        params(self) => vec![
            Param::scalar("radius", "Radius", &self.radius, R::range(0.0, 100.0, "px")),
            Param::angle("angle_degrees", "Angle", &self.angle_degrees, R::DEG),
        ];
    }
    ray_preview!(DirectionalBlurModifier, 1.0, radius, angle_degrees);
}

pub mod displacement_map {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct DisplacementMapModifier("Displacement map", ["warp", "distortion", "height map", "texture displacement"]) {
            number amount = 10.0,
            number scale = 50.0,
            number phase = 0.0,
        }
        params(self) => vec![
            Param::scalar("amount", "Amount", &self.amount, R::PX_F32),
            Param::scalar("scale", "Scale", &self.scale, R::range(0.0, R::UNBOUNDED_MAX, "px")),
            Param::angle("phase", "Phase", &self.phase, R::DEG),
        ];
    }
    #[cfg(feature = "preview")]
    impl DisplacementMapModifier {
        pub(crate) fn preview_provider(
            &self,
            target: shrimply_preview_provider_nori::PreviewTarget,
            builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
        ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
            use crate::modifiers::preview::{
                PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, TERTIARY_COLOR, scalar_handles,
            };
            use shrimply_preview_provider_nori::Cursor;
            scalar_handles(
                self,
                target,
                builder,
                [
                    ScalarHandle {
                        color: PRIMARY_COLOR,
                        cursor: Cursor::ResizeHorizontal,
                        get: |m: &Self| &m.amount,
                        get_mut: |m: &mut Self| &mut m.amount,
                        offset: |v, _| panko::Vec2::X * v,
                        from_delta: |d, _| d.x,
                    },
                    ScalarHandle {
                        color: SECONDARY_COLOR,
                        cursor: Cursor::ResizeVertical,
                        get: |m: &Self| &m.scale,
                        get_mut: |m: &mut Self| &mut m.scale,
                        offset: |v, _| panko::Vec2::Y * v.max(1.0),
                        from_delta: |d, _| d.y.max(1.0),
                    },
                    ScalarHandle {
                        color: TERTIARY_COLOR,
                        cursor: Cursor::Grab,
                        get: |m: &Self| &m.phase,
                        get_mut: |m: &mut Self| &mut m.phase,
                        offset: |v, s| {
                            panko::Vec2::from_angle(v.to_radians())
                                * (s.min_element() * 0.18).max(48.0)
                        },
                        from_delta: |d, _| d.y.atan2(d.x).to_degrees(),
                    },
                ],
            )
        }
    }
}

pub mod drop_shadow {
    use shrimply_property_model::{Color, NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct DropShadowModifier("Drop shadow") {
            number2 offset = panko::Vec2::splat(10.0),
            number blur_radius = 10.0,
            color color = Color::<u8>::BLACK.with_alpha(128),
        }
        params(self) => vec![
            Param::vec2("offset", "Offset", &self.offset, R::PX_INT, false),
            Param::scalar("blur_radius", "Blur", &self.blur_radius, R::range(0.0, 100.0, "px")),
            Param::color("color", "Color", &self.color),
        ];
    }
}

pub mod edge_detection {
    use shrimply_property_model::{Color, NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct EdgeDetectionModifier("Edge detection") {
            number amount = 1.0,
            color edge_color = Color::<u8>::WHITE,
            color background_color = Color::<u8>::BLACK,
        }
        params(self) => vec![
            Param::scalar("amount", "Amount", &self.amount, R::UNIT),
            Param::color("edge_color", "Edge color", &self.edge_color),
            Param::color("background_color", "Background color", &self.background_color),
        ];
    }
}

pub mod emboss {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct EmbossModifier("Emboss") {
            number direction_degrees = 135.0,
            number depth = 1.0,
            number amount = 1.0,
        }
        params(self) => vec![
            Param::angle("direction_degrees", "Direction", &self.direction_degrees, R::DEG),
            Param::scalar("depth", "Depth", &self.depth, R::range(0.0, 20.0, "")),
            Param::scalar("amount", "Amount", &self.amount, R::UNIT),
        ];
    }
    ray_preview!(EmbossModifier, 8.0, depth, direction_degrees);
}

pub mod erode_dilate {
    use serde::{Deserialize, Serialize};
    use shrimply_property_model::timeline_value::*;

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum ErodeDilateOperation {
        Erode,
        #[default]
        Dilate,
    }

    shrimply_property_model::timeline_value::timeline_step_type!(
        ErodeDilateOperation,
        ErodeDilateOperation::Dilate,
        &[
            TimelineStepVariant {
                value: ErodeDilateOperation::Erode,
                key: "erode",
                label: "Erode",
                icon: None
            },
            TimelineStepVariant {
                value: ErodeDilateOperation::Dilate,
                key: "dilate",
                label: "Dilate",
                icon: None
            },
        ]
    );

    shrimply_property_model::define_modifier! {
        pub struct ErodeDilateModifier("Erode", ["dilate", "morphology", "expand mask", "contract mask", "grow", "shrink"]) {
            #[serde(deserialize_with = "deserialize_timeline_value")]
            other operation: ErodeDilateOperation = ErodeDilateOperation::Dilate,
            number radius = 5.0,
        }
    }
    #[cfg(feature = "preview")]
    impl ErodeDilateModifier {
        pub(crate) fn preview_provider(
            &self,
            target: shrimply_preview_provider_nori::PreviewTarget,
            builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
        ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
            use crate::modifiers::preview::{PRIMARY_COLOR, ScalarHandle, scalar_handles};
            scalar_handles(
                self,
                target,
                builder,
                [ScalarHandle {
                    color: PRIMARY_COLOR,
                    cursor: shrimply_preview_provider_nori::Cursor::ResizeHorizontal,
                    get: |m: &Self| &m.radius,
                    get_mut: |m: &mut Self| &mut m.radius,
                    offset: |v, _| panko::Vec2::X * v.max(0.0),
                    from_delta: |d, _| d.x.max(0.0),
                }],
            )
        }
    }
}

pub mod film_grain {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct FilmGrainModifier("Noise", ["film grain", "grain", "analog", "texture"]) {
            number amount = 0.1,
            number size = 1.0,
            number colored = 0.0,
            number seed = 0.0,
        }
        params(self) => vec![
            Param::scalar("amount", "Amount", &self.amount, R::UNIT),
            Param::scalar("size", "Size", &self.size, R::range(0.1, 20.0, "")),
            Param::scalar("colored", "Color", &self.colored, R::UNIT),
            Param::int_scalar("seed", "Seed", &self.seed, R::int_range(0.0, R::UNBOUNDED_MAX, "")),
        ];
    }
}

pub mod fisheye {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct FisheyeModifier("Fisheye", ["lens", "wide angle", "distortion", "warp"]) {
            number intensity = 0.5,
            number2 center = panko::Vec2::splat(0.5),
        }
        params(self) => vec![
            Param::scalar("intensity", "Intensity", &self.intensity, R::SIGNED_UNIT),
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
        ];
    }
    center_preview!(FisheyeModifier);
}

pub mod gaussian_blur {
    use serde::{Deserialize, Serialize};
    use shrimply_property_model::{NumberRange as R, Param};

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum GaussianBlurChannels {
        #[default]
        Rgba,
        Rgb,
        Alpha,
    }

    shrimply_property_model::define_modifier! {
        pub struct GaussianBlurModifier("Gaussian blur") {
            number2 radius = panko::Vec2::splat(10.0),
            #[serde(default)]
            plain channels: GaussianBlurChannels = GaussianBlurChannels::Rgba,
        }
        params(self) => vec![
            Param::vec2("radius", "Radius", &self.radius, R::int_range(0.0, 100.0, "px"), true),
        ];
    }
}

pub mod glow_bloom {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct GlowBloomModifier("Glow", ["bloom", "glare", "halo", "light spill"]) {
            number threshold = 0.7,
            number radius = 10.0,
            number intensity = 1.0,
        }
        params(self) => vec![
            Param::scalar("threshold", "Threshold", &self.threshold, R::UNIT),
            Param::scalar("radius", "Radius", &self.radius, R::range(0.0, 100.0, "px")),
            Param::scalar("intensity", "Intensity", &self.intensity, R::range(0.0, 10.0, "")),
        ];
    }
}

pub mod halftone {
    use serde::{Deserialize, Serialize};
    use shrimply_property_model::timeline_value::*;

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum HalftoneMode {
        #[default]
        Monochrome,
        RgbDots,
        CmykDots,
    }

    shrimply_property_model::timeline_value::timeline_step_type!(
        HalftoneMode,
        HalftoneMode::Monochrome,
        &[
            TimelineStepVariant {
                value: HalftoneMode::Monochrome,
                key: "monochrome",
                label: "Monochrome",
                icon: None
            },
            TimelineStepVariant {
                value: HalftoneMode::RgbDots,
                key: "rgb_dots",
                label: "RGB dots",
                icon: None
            },
            TimelineStepVariant {
                value: HalftoneMode::CmykDots,
                key: "cmyk_dots",
                label: "CMYK dots",
                icon: None
            },
        ]
    );

    fn default_rgb_distance() -> TimelineValue<f32> {
        TimelineValue::new_const(4.0)
    }
    fn default_channel_angle_offset() -> TimelineValue<f32> {
        TimelineValue::new_const(30.0)
    }

    shrimply_property_model::define_modifier! {
        pub struct HalftoneModifier("Halftone", ["dots", "comic", "print", "newspaper"]) {
            number size = 8.0,
            number angle_degrees = 45.0,
            number contrast = 1.0,
            #[serde(default, deserialize_with = "deserialize_timeline_value")]
            other mode: HalftoneMode = HalftoneMode::Monochrome,
            #[serde(default = "default_rgb_distance")]
            number rgb_distance = 4.0,
            #[serde(default = "default_channel_angle_offset")]
            number channel_angle_offset = 30.0,
        }
    }
}

pub mod hsv {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct HsvModifier("HSV", ["hue", "saturation", "value", "color", "colour"]) {
            number hue_degrees = 0.0,
            number saturation = 1.0,
            number value = 1.0,
        }
        params(self) => vec![
            Param::angle("hue_degrees", "Hue", &self.hue_degrees, R::DEG),
            Param::scalar("saturation", "Saturation", &self.saturation, R::range(0.0, 2.0, "")),
            Param::scalar("value", "Value", &self.value, R::range(0.0, 2.0, "")),
        ];
    }
}

pub mod invert {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct InvertModifier("Invert") {
            number amount = 1.0,
        }
        params(self) => vec![Param::scalar("amount", "Amount", &self.amount, R::UNIT)];
    }
}

pub mod kaleidoscope {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct KaleidoscopeModifier("Kaleidoscope", ["symmetry", "mirror", "pattern"]) {
            number2 center = panko::Vec2::splat(0.5),
            number segments = 6.0,
            number rotation_degrees = 0.0,
        }
        params(self) => vec![
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
            Param::int_scalar("segments", "Segments", &self.segments, R::int_range(2.0, 64.0, "")),
            Param::angle("rotation_degrees", "Rotation", &self.rotation_degrees, R::DEG),
        ];
    }
    center_preview!(KaleidoscopeModifier);
}

pub mod kuwahara {
    use serde::{Deserialize, Serialize};
    use shrimply_property_model::timeline_value::*;

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum KuwaharaVersion {
        #[default]
        Classic,
        Generalized,
    }

    shrimply_property_model::timeline_value::timeline_step_type!(
        KuwaharaVersion,
        KuwaharaVersion::Classic,
        &[
            TimelineStepVariant {
                value: KuwaharaVersion::Classic,
                key: "classic",
                label: "Classic",
                icon: None
            },
            TimelineStepVariant {
                value: KuwaharaVersion::Generalized,
                key: "generalized",
                label: "Generalized",
                icon: None
            },
        ]
    );

    shrimply_property_model::define_modifier! {
        pub struct KuwaharaModifier("Kuwahara", ["painterly", "oil paint", "painting", "stylize"]) {
            #[serde(deserialize_with = "deserialize_timeline_value")]
            other version: KuwaharaVersion = KuwaharaVersion::Classic,
            number radius = 4.0,
        }
    }
}

pub mod lens_distortion {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct LensDistortionModifier("Lens distortion", ["barrel", "pincushion", "warp", "optics"]) {
            number distortion = 0.2,
            number2 center = panko::Vec2::splat(0.5),
        }
        params(self) => vec![
            Param::scalar("distortion", "Distortion", &self.distortion, R::SIGNED_UNIT),
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
        ];
    }
    center_preview!(LensDistortionModifier);
}

pub mod luma_key {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct LumaKeyModifier("Luma key", ["luminance key", "brightness key", "keying", "matte"]) {
            number threshold = 0.5,
            number softness = 0.1,
            plain invert: bool = false,
        }
        params(self) => vec![
            Param::scalar("threshold", "Threshold", &self.threshold, R::UNIT),
            Param::scalar("softness", "Softness", &self.softness, R::UNIT),
            Param::boolean("invert", "Invert", self.invert, "edit-luma-key-invert"),
        ];
    }
}

pub mod mirror {
    use shrimply_property_model::Param;
    shrimply_property_model::define_modifier! {
        pub struct MirrorModifier("Mirror") {
            plain horizontal: bool = true,
            plain vertical: bool = false,
        }
        params(self) => vec![
            Param::boolean("horizontal", "Horizontal", self.horizontal, "edit-mirror"),
            Param::boolean("vertical", "Vertical", self.vertical, "edit-mirror"),
        ];
    }
}

pub mod opacity {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct OpacityModifier("Opacity") {
            number opacity = 1.0,
        }
        params(self) => vec![Param::scalar("opacity", "Opacity", &self.opacity, R::UNIT)];
    }
}

pub mod path_offset {
    use shrimply_property_model::{NumberRange as R, Param, timeline_value::TimelineValue};
    fn default_amplitude() -> TimelineValue<f32> {
        TimelineValue::new_const(2.0)
    }
    fn default_spacing() -> TimelineValue<f32> {
        TimelineValue::new_const(12.0)
    }
    shrimply_property_model::define_modifier! {
        pub struct PathOffsetModifier("Path offset", ["wiggle", "wave", "displace", "distortion", "warp"]) {
            #[serde(default = "default_amplitude")]
            number amplitude = 2.0,
            #[serde(default = "default_spacing")]
            number spacing = 12.0,
            #[serde(default)]
            number seed = 0.0,
            #[serde(default)]
            number evolution = 0.0,
        }
        params(self) => vec![
            Param::scalar("amplitude", "Amplitude", &self.amplitude, R::range(0.0, R::UNBOUNDED_MAX, "px")),
            Param::scalar("spacing", "Spacing", &self.spacing, R::range(0.1, R::UNBOUNDED_MAX, "px")),
            Param::int_scalar("seed", "Seed", &self.seed, R::int_range(0.0, R::UNBOUNDED_MAX, "")),
            Param::int_scalar("evolution", "Evolution", &self.evolution, R::int_range(R::UNBOUNDED_MIN, R::UNBOUNDED_MAX, "")),
        ];
    }
}

pub mod pixelate_mosaic {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct PixelateMosaicModifier("Mosaic", ["pixelate", "pixels", "blocky", "censor"]) {
            number block_width = 16.0,
            number block_height = 16.0,
        }
        params(self) => vec![
            Param::int_scalar("block_width", "Block width", &self.block_width, R::int_range(1.0, 512.0, "")),
            Param::int_scalar("block_height", "Block height", &self.block_height, R::int_range(1.0, 512.0, "")),
        ];
    }
    #[cfg(feature = "preview")]
    impl PixelateMosaicModifier {
        pub(crate) fn preview_provider(
            &self,
            target: shrimply_preview_provider_nori::PreviewTarget,
            builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
        ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
            use crate::modifiers::preview::{
                PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, scalar_handles,
            };
            use shrimply_preview_provider_nori::Cursor;
            scalar_handles(
                self,
                target,
                builder,
                [
                    ScalarHandle {
                        color: PRIMARY_COLOR,
                        cursor: Cursor::ResizeHorizontal,
                        get: |m: &Self| &m.block_width,
                        get_mut: |m: &mut Self| &mut m.block_width,
                        offset: |v, _| panko::Vec2::X * v.max(1.0),
                        from_delta: |d, _| d.x.max(1.0),
                    },
                    ScalarHandle {
                        color: SECONDARY_COLOR,
                        cursor: Cursor::ResizeVertical,
                        get: |m: &Self| &m.block_height,
                        get_mut: |m: &mut Self| &mut m.block_height,
                        offset: |v, _| panko::Vec2::Y * v.max(1.0),
                        from_delta: |d, _| d.y.max(1.0),
                    },
                ],
            )
        }
    }
}

pub mod posterize {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct PosterizeModifier("Posterize") {
            number levels = 8.0,
        }
        params(self) => vec![Param::int_scalar("levels", "Levels", &self.levels, R::int_range(2.0, 256.0, ""))];
    }
}

pub mod radial_blur {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct RadialBlurModifier("Radial blur") {
            number2 center = panko::Vec2::splat(0.5),
            number angle_degrees = 10.0,
            number samples = 16.0,
        }
        params(self) => vec![
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
            Param::angle("angle_degrees", "Angle", &self.angle_degrees, R::new(-360.0, 360.0, 1.0, 2, "deg")),
            Param::int_scalar("samples", "Samples", &self.samples, R::int_range(2.0, 128.0, "")),
        ];
    }
    center_preview!(RadialBlurModifier);
}

pub mod rasterize {
    use shrimply_property_model::{VideoSampleMethod, timeline_value::TimelineValue};
    shrimply_property_model::define_modifier! {
        pub struct RasterizeModifier("Rasterize") {
            #[serde(default)]
            plain marker: bool = false,
            #[serde(default, deserialize_with = "shrimply_property_model::timeline_value::deserialize_timeline_value")]
            sample_method sample_method = VideoSampleMethod::default(),
            #[serde(default)]
            number2 size = panko::Vec2::ZERO,
        }
    }
    impl RasterizeModifier {
        pub fn new(size: panko::Vec2) -> Self {
            Self {
                size: TimelineValue::new_const(size),
                ..Self::default()
            }
        }
        pub fn size(&self) -> &TimelineValue<panko::Vec2> {
            &self.size
        }
    }
}

pub mod sampling {
    use shrimply_property_model::VideoSampleMethod;
    shrimply_property_model::define_modifier! {
        pub struct SamplingModifier("Sampling", ["filtering", "nearest", "linear", "interpolation"]) {
            sample_method method = VideoSampleMethod::Lanczos3,
        }
    }
}

pub mod scanlines_crt {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct ScanlinesCrtModifier("CRT", ["scanlines", "television", "TV", "monitor", "retro", "VHS"]) {
            number spacing = 4.0,
            number intensity = 0.3,
            number curvature = 0.0,
            number mask_strength = 0.25,
        }
        params(self) => vec![
            Param::scalar("spacing", "Spacing", &self.spacing, R::range(1.0, 100.0, "px")),
            Param::scalar("intensity", "Intensity", &self.intensity, R::UNIT),
            Param::scalar("curvature", "Curvature", &self.curvature, R::UNIT),
            Param::scalar("mask_strength", "Mask strength", &self.mask_strength, R::UNIT),
        ];
    }
    #[cfg(feature = "preview")]
    impl ScanlinesCrtModifier {
        pub(crate) fn preview_provider(
            &self,
            target: shrimply_preview_provider_nori::PreviewTarget,
            builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
        ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
            use crate::modifiers::preview::{
                PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, scalar_handles,
            };
            use shrimply_preview_provider_nori::Cursor;
            const CURVATURE_SCALE: f32 = 0.25;
            scalar_handles(
                self,
                target,
                builder,
                [
                    ScalarHandle {
                        color: PRIMARY_COLOR,
                        cursor: Cursor::ResizeHorizontal,
                        get: |m: &Self| &m.spacing,
                        get_mut: |m: &mut Self| &mut m.spacing,
                        offset: |v, _| panko::Vec2::X * v.max(1.0),
                        from_delta: |d, _| d.x.max(1.0),
                    },
                    ScalarHandle {
                        color: SECONDARY_COLOR,
                        cursor: Cursor::ResizeVertical,
                        get: |m: &Self| &m.curvature,
                        get_mut: |m: &mut Self| &mut m.curvature,
                        offset: |v, s| panko::Vec2::Y * v * s.y * CURVATURE_SCALE,
                        from_delta: |d, s| d.y / (s.y * CURVATURE_SCALE).max(1.0),
                    },
                ],
            )
        }
    }
}

pub mod shaky_path {
    use shrimply_property_model::{NumberRange as R, Param, timeline_value::TimelineValue};
    fn default_amplitude() -> TimelineValue<f32> {
        TimelineValue::new_const(4.0)
    }
    fn default_step_size() -> TimelineValue<f32> {
        TimelineValue::new_const(10.0)
    }
    shrimply_property_model::define_modifier! {
        pub struct ShakyPathModifier("Shaky path", ["shake", "jitter", "wiggle", "distortion", "warp", "roughen"]) {
            #[serde(default = "default_amplitude")]
            number amplitude = 4.0,
            #[serde(default = "default_step_size")]
            number step_size = 10.0,
            #[serde(default)]
            number seed = 0.0,
            #[serde(default)]
            number evolution = 0.0,
        }
        params(self) => vec![
            Param::scalar("amplitude", "Amplitude", &self.amplitude, R::range(0.0, R::UNBOUNDED_MAX, "px")),
            Param::scalar("step_size", "Step size", &self.step_size, R::range(0.1, R::UNBOUNDED_MAX, "px")),
            Param::int_scalar("seed", "Seed", &self.seed, R::int_range(0.0, R::UNBOUNDED_MAX, "")),
            Param::int_scalar("evolution", "Evolution", &self.evolution, R::int_range(R::UNBOUNDED_MIN, R::UNBOUNDED_MAX, "")),
        ];
    }
}

pub mod sharpen {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct SharpenModifier("Sharpen") {
            number amount = 0.5,
            number radius = 2.0,
        }
        params(self) => vec![
            Param::scalar("amount", "Amount", &self.amount, R::range(0.0, 2.0, "")),
            Param::scalar("radius", "Radius", &self.radius, R::range(0.0, 20.0, "px")),
        ];
    }
}

pub mod text_mask {
    use serde::{Deserialize, Serialize};
    use shrimply_property_model::{NumberRange as R, Param};
    use strum::{Display, EnumIter};

    pub const SNAP_THRESHOLD: f32 = 0.5;

    #[derive(
        Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Display, EnumIter,
    )]
    #[serde(rename_all = "snake_case")]
    pub enum TextMaskPartialMode {
        #[default]
        Clip,
        Fade,
        Snap,
    }

    #[derive(
        Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Display, EnumIter,
    )]
    #[serde(rename_all = "snake_case")]
    pub enum TextMaskDirection {
        #[default]
        #[strum(to_string = "Left to right")]
        LeftToRight,
        #[strum(to_string = "Right to left")]
        RightToLeft,
        #[strum(to_string = "Top to bottom")]
        TopToBottom,
        #[strum(to_string = "Bottom to top")]
        BottomToTop,
    }

    shrimply_property_model::define_modifier! {
        pub struct TextMaskModifier("Text mask", ["text", "reveal", "typewriter", "alpha", "clip"]) {
            number amount = 1.0,
            plain partial_mode: TextMaskPartialMode = TextMaskPartialMode::Clip,
            plain direction: TextMaskDirection = TextMaskDirection::LeftToRight,
        }
        params(self) => vec![
            Param::scalar("amount", "Amount", &self.amount, R::UNIT),
            Param::selector(
                "partial_mode",
                "Partial mode",
                match self.partial_mode {
                    TextMaskPartialMode::Clip => "clip",
                    TextMaskPartialMode::Fade => "fade",
                    TextMaskPartialMode::Snap => "snap",
                },
                &[("clip", "Clip"), ("fade", "Fade"), ("snap", "Snap")],
                "edit-text-mask",
            ),
            Param::selector(
                "direction",
                "Direction",
                match self.direction {
                    TextMaskDirection::LeftToRight => "left_to_right",
                    TextMaskDirection::RightToLeft => "right_to_left",
                    TextMaskDirection::TopToBottom => "top_to_bottom",
                    TextMaskDirection::BottomToTop => "bottom_to_top",
                },
                &[
                    ("left_to_right", "Left to right"),
                    ("right_to_left", "Right to left"),
                    ("top_to_bottom", "Top to bottom"),
                    ("bottom_to_top", "Bottom to top"),
                ],
                "edit-text-mask",
            ),
        ];
    }
}

pub mod threshold {
    use shrimply_property_model::{Color, NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct ThresholdModifier("Threshold") {
            number threshold = 0.5,
            color low_color = Color::<u8>::BLACK,
            color high_color = Color::<u8>::WHITE,
        }
        params(self) => vec![
            Param::scalar("threshold", "Threshold", &self.threshold, R::UNIT),
            Param::color("low_color", "Low color", &self.low_color),
            Param::color("high_color", "High color", &self.high_color),
        ];
    }
}

pub mod twirl {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct TwirlModifier("Twirl") {
            number2 center = panko::Vec2::splat(0.5),
            number radius = 0.5,
            number angle_degrees = 90.0,
        }
        params(self) => vec![
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
            Param::scalar("radius", "Radius", &self.radius, R::UNIT_X),
            Param::angle("angle_degrees", "Angle", &self.angle_degrees, R::DEG),
        ];
    }
    center_preview!(TwirlModifier);
}

pub mod vignette {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct VignetteModifier("Vignette", ["edge darkening", "dark corners", "spotlight"]) {
            number amount = 0.5,
            number midpoint = 0.5,
            number softness = 0.5,
        }
        params(self) => vec![
            Param::scalar("amount", "Amount", &self.amount, R::UNIT),
            Param::scalar("midpoint", "Midpoint", &self.midpoint, R::UNIT),
            Param::scalar("softness", "Softness", &self.softness, R::UNIT),
        ];
    }
    #[cfg(feature = "preview")]
    impl VignetteModifier {
        pub(crate) fn preview_provider(
            &self,
            target: shrimply_preview_provider_nori::PreviewTarget,
            builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
        ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
            use crate::modifiers::preview::{
                PRIMARY_COLOR, SECONDARY_COLOR, ScalarHandle, scalar_handles,
            };
            use shrimply_preview_provider_nori::Cursor;
            scalar_handles(
                self,
                target,
                builder,
                [
                    ScalarHandle {
                        color: PRIMARY_COLOR,
                        cursor: Cursor::ResizeHorizontal,
                        get: |m: &Self| &m.midpoint,
                        get_mut: |m: &mut Self| &mut m.midpoint,
                        offset: |v, s| {
                            panko::Vec2::X
                                * v.clamp(0.0, 1.0)
                                * s.x
                                * 0.5
                                * core::f32::consts::SQRT_2
                        },
                        from_delta: |d, s| {
                            (d.x / (s.x * 0.5).max(1.0) / core::f32::consts::SQRT_2).clamp(0.0, 1.0)
                        },
                    },
                    ScalarHandle {
                        color: SECONDARY_COLOR,
                        cursor: Cursor::ResizeVertical,
                        get: |m: &Self| &m.softness,
                        get_mut: |m: &mut Self| &mut m.softness,
                        offset: |v, s| panko::Vec2::Y * v.clamp(0.0, 1.0) * s.y * 0.5,
                        from_delta: |d, s| (d.y / (s.y * 0.5).max(1.0)).clamp(0.0, 1.0),
                    },
                ],
            )
        }
    }
}

pub mod wave_ripple {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct WaveRippleModifier("Wave", ["ripple", "distortion", "warp", "displacement", "water"]) {
            number amplitude = 10.0,
            number wavelength = 50.0,
            number angle_degrees = 0.0,
            number phase = 0.0,
        }
        params(self) => vec![
            Param::scalar("amplitude", "Amplitude", &self.amplitude, R::PX_F32),
            Param::scalar("wavelength", "Wavelength", &self.wavelength, R::range(0.0, R::UNBOUNDED_MAX, "px")),
            Param::angle("angle_degrees", "Angle", &self.angle_degrees, R::DEG),
            Param::angle("phase", "Phase", &self.phase, R::DEG),
        ];
    }
    ray_preview!(WaveRippleModifier, 1.0, amplitude, angle_degrees);
}

pub mod zoom_blur {
    use shrimply_property_model::{NumberRange as R, Param};
    shrimply_property_model::define_modifier! {
        pub struct ZoomBlurModifier("Zoom blur") {
            number2 center = panko::Vec2::splat(0.5),
            number strength = 0.2,
            number samples = 16.0,
        }
        params(self) => vec![
            Param::vec2("center", "Center", &self.center, R::UNIT_X, false),
            Param::scalar("strength", "Strength", &self.strength, R::SIGNED_UNIT),
            Param::int_scalar("samples", "Samples", &self.samples, R::int_range(2.0, 128.0, "")),
        ];
    }
    center_preview!(ZoomBlurModifier);
}
