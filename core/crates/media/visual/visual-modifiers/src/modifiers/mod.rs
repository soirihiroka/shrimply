use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use std::any::Any;

#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{PreviewBuilder, PreviewProvider, PreviewTarget};

pub use shrimply_property_model::modifier_model::*;
use shrimply_property_model::{define_modifier_enum, impl_modifier_model_enum};

macro_rules! step_enum {
    (
        pub enum $name:ident {
            $($(#[$vmeta:meta])* $var:ident => ($key:literal, $label:literal)),+ $(,)?
        }
    ) => {
        #[shrimply_property_model::model_enum]
        pub enum $name {
            $($(#[$vmeta])* $var,)+
        }

        shrimply_property_model::timeline_value::timeline_step_type!(
            $name,
            $name::default(),
            &[$(
                shrimply_property_model::timeline_value::TimelineStepVariant {
                    value: $name::$var,
                    key: $key,
                    label: $label,
                    icon: None,
                },
            )+]
        );
    };
}

pub mod cache;
mod catalog;
pub mod chromatic_aberration;
pub mod color_curves;
pub mod color_grading;
pub mod corner_pin;
pub mod crop;
pub mod dithering;
pub mod inochi;
pub mod mask;
#[cfg(feature = "preview")]
mod preview;
pub mod repeat;
pub mod sam2;
pub use shrimply_scene_3d_modifiers as scene_3d;
pub mod texture_bounds;
pub mod transform;
pub mod transparent_fill;
pub mod vectorize;

pub use catalog::{
    alpha_outline, anamorphic_streaks, bokeh_blur, bulge_pinch, camera_shake, channel_mixer,
    chroma_key, color_correction, colorize_duotone, directional_blur, displacement_map, dots,
    drop_shadow, echo, edge_detection, emboss, erode_dilate, film_grain, fisheye, gaussian_blur,
    glitch, glow_bloom, halation, halftone, hsv, invert, kaleidoscope, kuwahara, lens_distortion,
    lens_flare, light_leaks, light_rays, light_sweep, luma_key, mirror, opacity, path_offset,
    pixelate_mosaic, posterize, radial_blur, rasterize, sampling, scanlines_crt, shaky_path,
    sharpen, starburst, text_mask, threshold, tilt_shift, time_displacement,
    turbulent_displacement, twirl, video_denoise, vignette, wave_ripple, zoom_blur,
};

#[cfg(feature = "preview")]
pub use preview::MODIFIER_PREVIEW_FACET;

pub(crate) fn prompt_hash(value: &impl Serialize) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_string(value)
        .expect("serialize modifier prompts")
        .hash(&mut hasher);
    hasher.finish()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualKind {
    Scene3d,
    Vector,
    Manim,
    Background,
    Raster,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModifierSource {
    Other,
    Video,
    Image,
    Paint,
    Text,
    Obj,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModifierState {
    pub source: ModifierSource,
    pub kind: VisualKind,
    pub pristine: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModifierOutput {
    Preserve,
    Raster,
    Vector,
}

#[derive(Clone, Copy, Debug)]
pub struct ModifierContract {
    pub scene_3d: bool,
    pub vector: bool,
    pub manim: bool,
    pub background: bool,
    pub raster: bool,
    pub source: Option<ModifierSource>,
    pub output: ModifierOutput,
    pub requires_pristine: bool,
}

impl ModifierContract {
    const EMPTY: Self = Self {
        scene_3d: false,
        vector: false,
        manim: false,
        background: false,
        raster: false,
        source: None,
        output: ModifierOutput::Preserve,
        requires_pristine: false,
    };
    pub const SCENE_3D: Self = Self {
        scene_3d: true,
        source: Some(ModifierSource::Obj),
        ..Self::EMPTY
    };
    pub const VECTOR: Self = Self {
        vector: true,
        ..Self::EMPTY
    };
    pub const PAINT: Self = Self {
        source: Some(ModifierSource::Paint),
        ..Self::VECTOR
    };
    pub const TEXT: Self = Self {
        source: Some(ModifierSource::Text),
        ..Self::VECTOR
    };
    pub const SHARED: Self = Self {
        vector: true,
        raster: true,
        ..Self::EMPTY
    };
    pub const RASTER: Self = Self {
        output: ModifierOutput::Raster,
        ..Self::SHARED
    };
    pub const RASTERIZE: Self = Self {
        scene_3d: true,
        manim: true,
        background: true,
        ..Self::RASTER
    };
    pub const VECTORIZE: Self = Self {
        raster: true,
        source: Some(ModifierSource::Image),
        output: ModifierOutput::Vector,
        requires_pristine: true,
        ..Self::EMPTY
    };

    pub fn accepts(self, state: ModifierState) -> bool {
        self.source.is_none_or(|source| source == state.source)
            && (!self.requires_pristine || state.pristine)
            && match state.kind {
                VisualKind::Scene3d => self.scene_3d,
                VisualKind::Vector => self.vector,
                VisualKind::Manim => self.manim,
                VisualKind::Background => self.background,
                VisualKind::Raster => self.raster,
            }
    }

    pub fn output(self, mut input: ModifierState) -> ModifierState {
        match self.output {
            ModifierOutput::Preserve => {}
            ModifierOutput::Raster => input.kind = VisualKind::Raster,
            ModifierOutput::Vector => input.kind = VisualKind::Vector,
        }
        input.pristine = false;
        input
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "stage", content = "effect", rename_all = "snake_case")]
pub enum ModifierEffect {
    Scene3d(Box<scene_3d::Scene3dModifierEffect>),
    #[serde(rename = "inochi2d")]
    Inochi2D(Box<inochi::Inochi2DModifier>),
    Vectorize(vectorize::VectorizeModifier),
    Vector(Box<VectorModifierEffect>),
    Rasterize(rasterize::RasterizeModifier),
    Raster(Box<RasterModifierEffect>),
}

define_modifier_enum! {
    #[serde(tag = "kind", content = "config", rename_all = "snake_case")]
    pub enum VectorModifierEffect {
        Transform(Box<transform::TransformModifier>),
        Opacity(opacity::OpacityModifier),
        Repeat(Box<repeat::RepeatModifier>),
        ShakyPath(Box<shaky_path::ShakyPathModifier>),
        PathOffset(Box<path_offset::PathOffsetModifier>),
        Hsv(hsv::HsvModifier),
        TextMask(text_mask::TextMaskModifier),
    }
}

define_modifier_enum! {
    #[serde(tag = "kind", content = "config", rename_all = "snake_case")]
    pub enum RasterModifierEffect {
        Cache(cache::CacheModifier),
        #[no_catalog]
        Transform(Box<transform::TransformModifier>),
        TextureBounds(texture_bounds::TextureBoundsModifier),
        Sampling(sampling::SamplingModifier),
        Crop(crop::CropModifier),
        CornerPin(corner_pin::CornerPinModifier),
        #[no_catalog]
        Opacity(opacity::OpacityModifier),
        CameraShake(camera_shake::CameraShakeModifier),
        ColorCurves(Box<color_curves::ColorCurvesModifier>),
        Glitch(glitch::GlitchModifier),
        TurbulentDisplacement(turbulent_displacement::TurbulentDisplacementModifier),
        ChromaKey(chroma_key::ChromaKeyModifier),
        Kuwahara(kuwahara::KuwaharaModifier),
        GaussianBlur(gaussian_blur::GaussianBlurModifier),
        Fisheye(fisheye::FisheyeModifier),
        Sharpen(sharpen::SharpenModifier),
        Vignette(vignette::VignetteModifier),
        PixelateMosaic(pixelate_mosaic::PixelateMosaicModifier),
        Dots(dots::DotsModifier),
        Posterize(posterize::PosterizeModifier),
        Threshold(threshold::ThresholdModifier),
        FilmGrain(film_grain::FilmGrainModifier),
        ChromaticAberration(chromatic_aberration::ChromaticAberrationModifier),
        EdgeDetection(edge_detection::EdgeDetectionModifier),
        Emboss(emboss::EmbossModifier),
        DirectionalBlur(directional_blur::DirectionalBlurModifier),
        Dithering(dithering::DitheringModifier),
        GlowBloom(glow_bloom::GlowBloomModifier),
        Twirl(twirl::TwirlModifier),
        BulgePinch(bulge_pinch::BulgePinchModifier),
        WaveRipple(wave_ripple::WaveRippleModifier),
        Mirror(mirror::MirrorModifier),
        Kaleidoscope(kaleidoscope::KaleidoscopeModifier),
        ColorizeDuotone(colorize_duotone::ColorizeDuotoneModifier),
        Invert(invert::InvertModifier),
        ChannelMixer(Box<channel_mixer::ChannelMixerModifier>),
        AlphaOutline(alpha_outline::AlphaOutlineModifier),
        DropShadow(drop_shadow::DropShadowModifier),
        Halftone(halftone::HalftoneModifier),
        ScanlinesCrt(scanlines_crt::ScanlinesCrtModifier),
        LensDistortion(lens_distortion::LensDistortionModifier),
        DisplacementMap(displacement_map::DisplacementMapModifier),
        Echo(echo::EchoModifier),
        TimeDisplacement(time_displacement::TimeDisplacementModifier),
        VideoDenoise(video_denoise::VideoDenoiseModifier),
        LumaKey(luma_key::LumaKeyModifier),
        Mask(mask::MaskModifier),
        Sam2(sam2::Sam2Modifier),
        TransparentFill(transparent_fill::TransparentFillModifier),
        RadialBlur(radial_blur::RadialBlurModifier),
        ZoomBlur(zoom_blur::ZoomBlurModifier),
        LensFlare(lens_flare::LensFlareModifier),
        AnamorphicStreaks(anamorphic_streaks::AnamorphicStreaksModifier),
        Starburst(starburst::StarburstModifier),
        Halation(halation::HalationModifier),
        LightRays(light_rays::LightRaysModifier),
        LightLeaks(light_leaks::LightLeaksModifier),
        LightSweep(light_sweep::LightSweepModifier),
        BokehBlur(bokeh_blur::BokehBlurModifier),
        TiltShift(tilt_shift::TiltShiftModifier),
        ErodeDilate(erode_dilate::ErodeDilateModifier),
        ColorCorrection(Box<color_correction::ColorCorrectionModifier>),
        ColorGrading(Box<color_grading::ColorGradingModifier>),
        ColorSpaceTransform(color_grading::ColorSpaceTransformModifier),
        Lut(color_grading::LutModifier),
    }
}

impl_modifier_model_enum!(
    ModifierEffect,
    Scene3d,
    Inochi2D,
    Vectorize,
    Vector,
    Rasterize,
    Raster
);

#[cfg(feature = "preview")]
macro_rules! impl_preview_dispatch {
    (
        $ty:ty,
        boxed: [$($bvar:ident),* $(,)?],
        inline: [$($ivar:ident),* $(,)?],
        provider_only: [$($pvar:ident),* $(,)?] $(,)?
    ) => {
        impl $ty {
            fn preview_provider(
                &self,
                target: PreviewTarget,
                builder: &impl PreviewBuilder,
            ) -> Option<Box<dyn PreviewProvider>> {
                match self {
                    $(Self::$bvar(e) => e.preview_provider(target, builder),)*
                    $(Self::$ivar(e) => e.preview_provider(target, builder),)*
                    $(Self::$pvar(e) => e.preview_provider(target, builder),)*
                    _ => None,
                }
            }

            fn preview_target_mut(&mut self) -> Option<&mut dyn Any> {
                match self {
                    $(Self::$bvar(e) => Some(e.as_mut()),)*
                    $(Self::$ivar(e) => Some(e),)*
                    _ => None,
                }
            }
        }
    };
}

#[cfg(feature = "preview")]
impl_preview_dispatch!(
    VectorModifierEffect,
    boxed: [Transform, Repeat],
    inline: [],
    provider_only: [],
);

#[cfg(feature = "preview")]
impl_preview_dispatch!(
    RasterModifierEffect,
    boxed: [Transform],
    inline: [
        TextureBounds, Crop, CornerPin, Fisheye, Twirl, BulgePinch, Kaleidoscope,
        LensDistortion, RadialBlur, ZoomBlur, DirectionalBlur, Emboss, WaveRipple,
        LensFlare, AnamorphicStreaks, Starburst, LightRays, LightLeaks, LightSweep, BokehBlur, TiltShift,
        Sam2, TransparentFill, ChromaticAberration, PixelateMosaic, Dots, Vignette,
        ScanlinesCrt, ErodeDilate, DisplacementMap,
    ],
    provider_only: [Mask],
);

/// Both historical storage tags describe the same editable operation.
pub enum SharedEffect<'a> {
    Transform(&'a transform::TransformModifier),
    Opacity(&'a opacity::OpacityModifier),
}

impl ModifierEffect {
    pub fn shared(&self) -> Option<SharedEffect<'_>> {
        match self {
            Self::Vector(v) => match &**v {
                VectorModifierEffect::Transform(t) => Some(SharedEffect::Transform(t)),
                VectorModifierEffect::Opacity(o) => Some(SharedEffect::Opacity(o)),
                _ => None,
            },
            Self::Raster(r) => match &**r {
                RasterModifierEffect::Transform(t) => Some(SharedEffect::Transform(t)),
                RasterModifierEffect::Opacity(o) => Some(SharedEffect::Opacity(o)),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn transform_mut(&mut self) -> Option<&mut transform::TransformModifier> {
        match self {
            Self::Vector(v) => match &mut **v {
                VectorModifierEffect::Transform(t) => Some(t),
                _ => None,
            },
            Self::Raster(r) => match &mut **r {
                RasterModifierEffect::Transform(t) => Some(t),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn scene_3d(effect: scene_3d::Scene3dModifierEffect) -> Self {
        Self::Scene3d(Box::new(effect))
    }

    pub fn vector(effect: VectorModifierEffect) -> Self {
        Self::Vector(Box::new(effect))
    }

    pub fn raster(effect: RasterModifierEffect) -> Self {
        Self::Raster(Box::new(effect))
    }

    pub fn catalog() -> impl Iterator<Item = Self> {
        scene_3d::Scene3dModifierEffect::CATALOG
            .iter()
            .map(|new| Self::scene_3d(new()))
            .chain((!cfg!(target_arch = "wasm32")).then(|| Self::Inochi2D(Default::default())))
            .chain(std::iter::once_with(|| Self::Vectorize(Default::default())))
            .chain(
                VectorModifierEffect::CATALOG
                    .iter()
                    .map(|new| Self::vector(new())),
            )
            .chain(std::iter::once_with(|| Self::Rasterize(Default::default())))
            .chain(
                RasterModifierEffect::CATALOG
                    .iter()
                    .map(|new| Self::raster(new())),
            )
    }

    pub fn contract(&self) -> ModifierContract {
        match self {
            Self::Scene3d(_) => ModifierContract::SCENE_3D,
            Self::Inochi2D(_) => ModifierContract {
                raster: true,
                source: Some(ModifierSource::Video),
                requires_pristine: true,
                output: ModifierOutput::Vector,
                ..ModifierContract::EMPTY
            },
            Self::Vectorize(_) => ModifierContract::VECTORIZE,
            Self::Vector(effect) => match &**effect {
                VectorModifierEffect::Transform(_) | VectorModifierEffect::Opacity(_) => {
                    ModifierContract::SHARED
                }
                VectorModifierEffect::PathOffset(_) => ModifierContract::PAINT,
                VectorModifierEffect::TextMask(_) => ModifierContract::TEXT,
                _ => ModifierContract::VECTOR,
            },
            Self::Rasterize(_) => ModifierContract::RASTERIZE,
            Self::Raster(_) if self.shared().is_some() => ModifierContract::SHARED,
            Self::Raster(_) => ModifierContract::RASTER,
        }
    }

    pub fn adapted_for(&self, input: ModifierState) -> Option<Self> {
        if !self.contract().accepts(input) {
            return None;
        }
        // Keep saved modifier tags compatible with existing projects.
        Some(match (self.shared(), input.kind) {
            (Some(SharedEffect::Transform(t)), VisualKind::Raster) => {
                Self::raster(RasterModifierEffect::Transform(Box::new(t.clone())))
            }
            (Some(SharedEffect::Opacity(o)), VisualKind::Raster) => {
                Self::raster(RasterModifierEffect::Opacity(o.clone()))
            }
            (Some(SharedEffect::Transform(t)), VisualKind::Vector) => {
                Self::vector(VectorModifierEffect::Transform(Box::new(t.clone())))
            }
            (Some(SharedEffect::Opacity(o)), VisualKind::Vector) => {
                Self::vector(VectorModifierEffect::Opacity(o.clone()))
            }
            _ => self.clone(),
        })
    }

    #[cfg(feature = "preview")]
    pub fn preview_target_mut(&mut self, target: PreviewTarget) -> Option<&mut dyn Any> {
        if !preview::is_target(target) {
            return None;
        }
        match self {
            Self::Vector(effect) => effect.preview_target_mut(),
            Self::Raster(effect) => effect.preview_target_mut(),
            Self::Scene3d(_) | Self::Inochi2D(_) | Self::Vectorize(_) | Self::Rasterize(_) => None,
        }
    }

    #[cfg(feature = "preview")]
    pub fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        match self {
            Self::Vector(effect) => effect.preview_provider(target, builder),
            Self::Raster(effect) => effect.preview_provider(target, builder),
            Self::Scene3d(_) | Self::Inochi2D(_) | Self::Vectorize(_) | Self::Rasterize(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModifierLifecycle {
    state: ModifierState,
}

impl ModifierLifecycle {
    pub fn new(state: ModifierState) -> Self {
        Self { state }
    }

    pub fn state(self) -> ModifierState {
        self.state
    }

    pub fn apply(&mut self, index: usize, contract: ModifierContract) -> Result<(), String> {
        if !contract.accepts(self.state) {
            if contract.source == Some(ModifierSource::Video) {
                return Err(format!(
                    "modifier {} requires Inochi2D to be the first enabled modifier on a video",
                    index + 1
                ));
            }
            if contract.requires_pristine {
                return Err(format!(
                    "modifier {} requires Vectorize to be the first enabled modifier on an image",
                    index + 1,
                ));
            }
            let expected = match contract.source {
                Some(ModifierSource::Paint) => "Paint",
                Some(ModifierSource::Text) => "text",
                Some(ModifierSource::Obj) => "OBJ scene",
                _ if contract.vector && contract.raster => "vector or raster",
                _ if contract.scene_3d => "scene 3D",
                _ if contract.vector => "vector",
                _ if contract.manim => "Manim",
                _ => "raster",
            };
            return Err(format!(
                "modifier {} requires {expected} input after {:?}",
                index + 1,
                self.state.kind,
            ));
        }
        self.state = contract.output(self.state);
        Ok(())
    }
}
