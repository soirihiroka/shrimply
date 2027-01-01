use panko_core::{Fraction, Time, fraction_new, frame_rate_from_f64};
use shrimply_audio_modifiers::{AudioModifierEffect, FilterMode, FilterModifier, GainModifier};
use shrimply_project_document::{
    AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AudioClipTransitionCurve, Color,
    CommentColor, Interpolation, LayerBlendMode, VisualClipTransitionKind,
};
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineCurveKeyframe, TimelineValue, TimelineValueType,
};
use shrimply_visual_modifiers::{
    RasterModifierEffect, chroma_key::ChromaKeyModifier, directional_blur::DirectionalBlurModifier,
    drop_shadow::DropShadowModifier, edge_detection::EdgeDetectionModifier, emboss::EmbossModifier,
    film_grain::FilmGrainModifier, gaussian_blur::GaussianBlurModifier,
    glow_bloom::GlowBloomModifier, invert::InvertModifier, lens_distortion::LensDistortionModifier,
    luma_key::LumaKeyModifier, mirror::MirrorModifier, pixelate_mosaic::PixelateMosaicModifier,
    posterize::PosterizeModifier, radial_blur::RadialBlurModifier, sharpen::SharpenModifier,
    threshold::ThresholdModifier, vignette::VignetteModifier, zoom_blur::ZoomBlurModifier,
};
use uuid::Uuid;

pub fn frame_rate(rate: f64) -> Option<Fraction> {
    // Some editors store nominal or fractional NTSC rates as IEEE doubles.
    for numerator in [24_000, 30_000, 48_000, 60_000, 120_000] {
        if (rate - f64::from(numerator) / 1001.0).abs() < 0.001 {
            return Some(fraction_new(i64::from(numerator), 1001));
        }
    }
    frame_rate_from_f64(rate)
}

pub fn gain_db_clamped(level: f32, min_db: f32, max_db: f32) -> f32 {
    (20.0 * level.max(f32::MIN_POSITIVE).log10()).clamp(min_db, max_db)
}

pub fn gain_db(level: f32) -> f32 {
    gain_db_clamped(level, AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB)
}

pub fn comment_color(rgb: Color<u8>) -> CommentColor {
    let rgb = rgb
        .to_rgb_array()
        .map(|c| f32::from(c) / f32::from(u8::MAX));
    [
        (CommentColor::Red, panko::Color::RED3),
        (CommentColor::Orange, panko::Color::ORANGE3),
        (CommentColor::Yellow, panko::Color::YELLOW3),
        (CommentColor::Green, panko::Color::GREEN3),
        (CommentColor::Blue, panko::Color::BLUE3),
        (CommentColor::Purple, panko::Color::PURPLE3),
    ]
    .into_iter()
    .min_by(|(_, a), (_, b)| {
        let dist = |c: panko::Color| {
            c.to_rgb_array()
                .into_iter()
                .zip(rgb)
                .map(|(l, r)| (l - r).powi(2))
                .sum::<f32>()
        };
        dist(*a).total_cmp(&dist(*b))
    })
    .expect("comment palette is nonempty")
    .0
}

pub fn named_comment_color(name: &str) -> CommentColor {
    match name.trim().to_ascii_uppercase().as_str() {
        "RED" | "PINK" | "ROSE" => CommentColor::Red,
        "ORANGE" | "AMBER" | "PEACH" => CommentColor::Orange,
        "GREEN" | "MINT" | "TEAL" | "LIME" => CommentColor::Green,
        "BLUE" | "CYAN" | "SKY" | "NAVY" => CommentColor::Blue,
        "PURPLE" | "MAGENTA" | "VIOLET" | "LAVENDER" => CommentColor::Purple,
        _ => CommentColor::Yellow,
    }
}

pub fn blend_mode_by_name(name: &str) -> Option<LayerBlendMode> {
    let key: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    Some(match key.as_str() {
        "normal" | "sourceover" | "over" | "alpha" | "copy" => LayerBlendMode::Normal,
        "passthrough" => LayerBlendMode::PassThrough,
        "dissolve" => LayerBlendMode::Dissolve,
        "darken" => LayerBlendMode::Darken,
        "multiply" => LayerBlendMode::Multiply,
        "colorburn" | "colourburn" => LayerBlendMode::ColorBurn,
        "linearburn" => LayerBlendMode::LinearBurn,
        "darkercolor" | "darkercolour" => LayerBlendMode::DarkerColor,
        "lighten" => LayerBlendMode::Lighten,
        "screen" => LayerBlendMode::Screen,
        "colordodge" | "colourdodge" => LayerBlendMode::ColorDodge,
        "add" | "addition" | "plus" | "lineardodge" | "lineardodgeadd" => LayerBlendMode::Add,
        "lightercolor" | "lightercolour" => LayerBlendMode::LighterColor,
        "overlay" => LayerBlendMode::Overlay,
        "softlight" => LayerBlendMode::SoftLight,
        "hardlight" => LayerBlendMode::HardLight,
        "vividlight" => LayerBlendMode::VividLight,
        "linearlight" => LayerBlendMode::LinearLight,
        "pinlight" => LayerBlendMode::PinLight,
        "hardmix" => LayerBlendMode::HardMix,
        "difference" => LayerBlendMode::Difference,
        "exclusion" => LayerBlendMode::Exclusion,
        "subtract" => LayerBlendMode::Subtract,
        "divide" => LayerBlendMode::Divide,
        "reflect" => LayerBlendMode::Reflect,
        "hue" => LayerBlendMode::Hue,
        "saturation" => LayerBlendMode::Saturation,
        "color" | "colour" => LayerBlendMode::Color,
        "luminosity" => LayerBlendMode::Luminosity,
        _ => return None,
    })
}

pub fn classify_visual_transition(name: &str) -> (VisualClipTransitionKind, Option<Color<u8>>) {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("white") && (lower.contains("dip") || lower.contains("fade")) {
        return (
            VisualClipTransitionKind::FadeThroughColor,
            Some(Color::<u8>::WHITE),
        );
    }
    if (lower.contains("dip") || lower.contains("fade"))
        && (lower.contains("black") || lower.contains("color") || lower.contains("colour"))
    {
        return (
            VisualClipTransitionKind::FadeThroughColor,
            Some(Color::<u8>::BLACK),
        );
    }
    if lower.contains("clock") || lower.contains("radial wipe") {
        return (VisualClipTransitionKind::ClockWipe, None);
    }
    if lower.contains("iris") || lower.contains("circle") {
        return (VisualClipTransitionKind::Iris, None);
    }
    if lower.contains("wipe") || lower.contains("barn") || lower.contains("venetian") {
        return (VisualClipTransitionKind::Wipe, None);
    }
    if lower.contains("push") {
        return (VisualClipTransitionKind::Push, None);
    }
    if lower.contains("slide") {
        return (VisualClipTransitionKind::Slide, None);
    }
    if lower.contains("whip") {
        return (VisualClipTransitionKind::WhipPan, None);
    }
    if lower.contains("crash zoom") {
        return (VisualClipTransitionKind::CrashZoom, None);
    }
    if lower.contains("zoom") {
        return (VisualClipTransitionKind::Zoom, None);
    }
    if lower.contains("spin") {
        return (VisualClipTransitionKind::Spin, None);
    }
    if lower.contains("flip") || lower.contains("page peel") {
        return (VisualClipTransitionKind::Flip, None);
    }
    if lower.contains("glitch") {
        return (VisualClipTransitionKind::Glitch, None);
    }
    if lower.contains("morph") {
        return (VisualClipTransitionKind::Morph, None);
    }
    if lower.contains("dither") || lower.contains("pixel") || lower.contains("grain") {
        return (VisualClipTransitionKind::Dissolve, None);
    }
    (VisualClipTransitionKind::CrossFade, None)
}

pub fn classify_audio_transition(name: &str) -> AudioClipTransitionCurve {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("linear")
        || lower.contains("constant gain")
        || lower.contains("0db")
        || lower.contains("0 db")
    {
        AudioClipTransitionCurve::Linear
    } else {
        AudioClipTransitionCurve::EqualPower
    }
}

pub fn classify_video_filter_by_name(
    name: &str,
    blur_radius: Option<f32>,
    angle: Option<f32>,
    sharpen_amount: Option<f32>,
) -> Option<RasterModifierEffect> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("gaussian") && lower.contains("blur") {
        let r = blur_radius.unwrap_or(10.0).clamp(0.0, 100.0);
        Some(RasterModifierEffect::GaussianBlur(GaussianBlurModifier {
            radius: TimelineValue::new_const(panko::Vec2::splat(r)),
            ..Default::default()
        }))
    } else if lower.contains("directional") && lower.contains("blur") {
        Some(RasterModifierEffect::DirectionalBlur(
            DirectionalBlurModifier {
                radius: TimelineValue::new_const(blur_radius.unwrap_or(10.0).clamp(0.0, 100.0)),
                angle_degrees: TimelineValue::new_const(angle.unwrap_or(0.0)),
            },
        ))
    } else if lower.contains("radial") && lower.contains("blur") {
        Some(RasterModifierEffect::RadialBlur(
            RadialBlurModifier::default(),
        ))
    } else if lower.contains("zoom") && lower.contains("blur") {
        Some(RasterModifierEffect::ZoomBlur(ZoomBlurModifier::default()))
    } else if lower.contains("sharpen") {
        Some(RasterModifierEffect::Sharpen(SharpenModifier {
            amount: TimelineValue::new_const(sharpen_amount.unwrap_or(0.5).clamp(0.0, 2.0)),
            ..Default::default()
        }))
    } else if lower.contains("vignette") {
        Some(RasterModifierEffect::Vignette(VignetteModifier::default()))
    } else if lower.contains("invert") || lower.contains("negative") {
        Some(RasterModifierEffect::Invert(InvertModifier::default()))
    } else if lower.contains("glow") || lower.contains("bloom") {
        Some(RasterModifierEffect::GlowBloom(GlowBloomModifier::default()))
    } else if lower.contains("luma") && lower.contains("key") {
        Some(RasterModifierEffect::LumaKey(LumaKeyModifier::default()))
    } else if lower.contains("chroma") || lower.contains("keyer") || lower.contains("ultra key") {
        Some(RasterModifierEffect::ChromaKey(ChromaKeyModifier::default()))
    } else if lower.contains("mosaic") || lower.contains("pixelate") || lower.contains("censor") {
        Some(RasterModifierEffect::PixelateMosaic(
            PixelateMosaicModifier::default(),
        ))
    } else if lower.contains("drop shadow") {
        Some(RasterModifierEffect::DropShadow(
            DropShadowModifier::default(),
        ))
    } else if lower.contains("grain") || lower.contains("noise") {
        Some(RasterModifierEffect::FilmGrain(FilmGrainModifier::default()))
    } else if lower.contains("horizontal flip") {
        Some(RasterModifierEffect::Mirror(MirrorModifier {
            horizontal: true,
            vertical: false,
        }))
    } else if lower.contains("vertical flip") {
        Some(RasterModifierEffect::Mirror(MirrorModifier {
            horizontal: false,
            vertical: true,
        }))
    } else if lower.contains("flipped") || lower.contains("mirror") {
        Some(RasterModifierEffect::Mirror(MirrorModifier::default()))
    } else if lower.contains("fisheye") || lower.contains("lens") {
        Some(RasterModifierEffect::LensDistortion(
            LensDistortionModifier::default(),
        ))
    } else if lower.contains("posterize") {
        Some(RasterModifierEffect::Posterize(PosterizeModifier::default()))
    } else if lower.contains("threshold") {
        Some(RasterModifierEffect::Threshold(ThresholdModifier::default()))
    } else if lower.contains("emboss") {
        Some(RasterModifierEffect::Emboss(EmbossModifier::default()))
    } else if lower.contains("edge") {
        Some(RasterModifierEffect::EdgeDetection(
            EdgeDetectionModifier::default(),
        ))
    } else if lower.contains("color")
        || lower.contains("saturation")
        || lower.contains("hue")
        || lower.contains("proc amp")
        || lower.contains("lumetri")
    {
        Some(RasterModifierEffect::ColorCorrection(Box::default()))
    } else {
        None
    }
}

pub fn classify_audio_filter_by_name(name: &str) -> Option<AudioModifierEffect> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("gain") {
        Some(AudioModifierEffect::Gain(GainModifier::default()))
    } else if lower.contains("highpass")
        || lower.contains("high pass")
        || lower.contains("high-pass")
    {
        Some(AudioModifierEffect::Filter(Box::new(FilterModifier {
            mode: FilterMode::HighPass,
            ..Default::default()
        })))
    } else if lower.contains("lowpass") || lower.contains("low pass") || lower.contains("low-pass")
    {
        Some(AudioModifierEffect::Filter(Box::new(FilterModifier {
            mode: FilterMode::LowPass,
            ..Default::default()
        })))
    } else if lower.contains("compressor") || lower.contains("dynamics") {
        Some(AudioModifierEffect::Compressor(Box::default()))
    } else if lower.contains("limiter") {
        Some(AudioModifierEffect::Limiter(Box::default()))
    } else if lower.contains("echo") || lower.contains("delay") {
        Some(AudioModifierEffect::Echo(Box::default()))
    } else if lower.contains("reverb") || lower.contains("space") {
        Some(AudioModifierEffect::Reverb(Box::default()))
    } else if lower.contains("pitch") {
        Some(AudioModifierEffect::Pitch(Box::default()))
    } else if lower.contains("tremolo") {
        Some(AudioModifierEffect::Tremolo(Box::default()))
    } else if lower.contains("chorus") {
        Some(AudioModifierEffect::Chorus(Box::default()))
    } else if lower.contains("distortion") || lower.contains("overdrive") {
        Some(AudioModifierEffect::Distortion(Box::default()))
    } else if lower.contains("eq") || lower.contains("equalizer") {
        Some(AudioModifierEffect::Equalizer(Box::default()))
    } else if lower.contains("gate") {
        Some(AudioModifierEffect::NoiseGate(Box::default()))
    } else {
        None
    }
}

pub fn timeline_value<T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>>>(
    mut values: Vec<(Time, T, Interpolation)>,
) -> TimelineValue<T> {
    if values.len() == 1 {
        return TimelineValue::new_const(values.pop().expect("single keyframe").1);
    }
    values.sort_by_key(|(time, _, _)| *time);
    TimelineValue::new(TimelineBase::Keyframes(
        values
            .into_iter()
            .map(
                |(time, value, interpolation_to_next)| TimelineCurveKeyframe {
                    id: Uuid::new_v4(),
                    time,
                    value,
                    interpolation_to_next,
                },
            )
            .collect(),
    ))
}
