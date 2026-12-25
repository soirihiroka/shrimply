macro_rules! preview_impl {
    ($ty:ty => |$this:ident, $target:ident, $builder:ident| $body:expr) => {
        #[cfg(feature = "preview")]
        impl $ty {
            pub(crate) fn preview_provider(
                &$this,
                $target: shrimply_preview_provider_nori::PreviewTarget,
                $builder: &impl shrimply_preview_provider_nori::PreviewBuilder,
            ) -> Option<Box<dyn shrimply_preview_provider_nori::PreviewProvider>> {
                $body
            }
        }
    };
}

macro_rules! center_preview {
    ($ty:ty) => {
        preview_impl!($ty => |self, target, builder| {
            crate::modifiers::preview::center_point(self, target, builder, |m| &m.center, |m| &mut m.center)
        });
    };
}

macro_rules! ray_preview {
    ($ty:ty, $scale:expr, $mag:ident, $ang:ident) => {
        preview_impl!($ty => |self, target, builder| {
            crate::modifiers::preview::ray_angle(
                self, target, builder, $scale,
                |m| (&m.$mag, &m.$ang), |m| (&mut m.$mag, &mut m.$ang),
            )
        });
    };
}

#[cfg(feature = "preview")]
macro_rules! scalar_handle {
    ($ty:ty, (x_axis $f:ident, $c:ident)) => {
        scalar_handle!(
            $ty,
            (
                $f,
                $c,
                ResizeHorizontal,
                |v, _| panko::Vec2::X * v,
                |d, _| d.x
            )
        )
    };
    ($ty:ty, (x_min_one $f:ident, $c:ident)) => {
        scalar_handle!(
            $ty,
            (
                $f,
                $c,
                ResizeHorizontal,
                |v, _| panko::Vec2::X * v.max(1.0),
                |d, _| d.x.max(1.0)
            )
        )
    };
    ($ty:ty, (y_min_one $f:ident, $c:ident)) => {
        scalar_handle!(
            $ty,
            (
                $f,
                $c,
                ResizeVertical,
                |v, _| panko::Vec2::Y * v.max(1.0),
                |d, _| d.y.max(1.0)
            )
        )
    };
    ($ty:ty, ($f:ident, $c:ident, $cur:ident, $off:expr, $delta:expr)) => {
        crate::modifiers::preview::ScalarHandle {
            color: crate::modifiers::preview::$c,
            cursor: shrimply_preview_provider_nori::Cursor::$cur,
            get: |m: &$ty| &m.$f,
            get_mut: |m: &mut $ty| &mut m.$f,
            offset: $off,
            from_delta: $delta,
        }
    };
}

macro_rules! scalar_preview {
    ($ty:ty => [$($spec:tt),+ $(,)?]) => {
        preview_impl!($ty => |self, target, builder| {
            crate::modifiers::preview::scalar_handles(self, target, builder, [$(scalar_handle!($ty, $spec)),+])
        });
    };
}

macro_rules! catalog_mod_parse {
    (
        @hdr [$(#[$meta:meta])*] $name:ident ($display:expr, [$($kw:expr),*]) $s:ident
        @fields [$($fields:tt)*]
        @params [$($params:expr,)*]
        @rest
    ) => {
        shrimply_property_model::define_modifier! {
            $(#[$meta])*
            pub struct $name ($display, [$($kw),*]) {
                $($fields)*
            }
            params($s) => vec![$($params),*];
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest scalar $fn:ident = $def:expr => ($lbl:literal, $rng:expr) $(, $($rest:tt)*)?) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* number $fn = $def,]
            @params [$($p,)* Param::scalar(stringify!($fn), $lbl, &$s.$fn, $rng),]
            @rest $($($rest)*)?
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest int $fn:ident = $def:expr => ($lbl:literal, $rng:expr) $(, $($rest:tt)*)?) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* number $fn = $def,]
            @params [$($p,)* Param::int_scalar(stringify!($fn), $lbl, &$s.$fn, $rng),]
            @rest $($($rest)*)?
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest angle $fn:ident = $def:expr => ($lbl:literal, $rng:expr) $(, $($rest:tt)*)?) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* number $fn = $def,]
            @params [$($p,)* Param::angle(stringify!($fn), $lbl, &$s.$fn, $rng),]
            @rest $($($rest)*)?
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest vec2 $fn:ident = $def:expr => ($lbl:literal, $rng:expr, $lock:expr) $(, $($rest:tt)*)?) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* number2 $fn = $def,]
            @params [$($p,)* Param::vec2(stringify!($fn), $lbl, &$s.$fn, $rng, $lock),]
            @rest $($($rest)*)?
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest color $fn:ident = $def:expr => $lbl:literal $(, $($rest:tt)*)?) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* color $fn = $def,]
            @params [$($p,)* Param::color(stringify!($fn), $lbl, &$s.$fn),]
            @rest $($($rest)*)?
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest plain $fn:ident : $ty:ty = $def:expr, $($rest:tt)*) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* plain $fn: $ty = $def,]
            @params [$($p,)*]
            @rest $($rest)*
        }
    };
    (@hdr $h:tt $n:ident $m:tt $s:ident @fields [$($f:tt)*] @params [$($p:expr,)*]
     @rest bool $fn:ident = $def:expr => ($lbl:literal, $commit:literal) $(, $($rest:tt)*)?) => {
        catalog_mod_parse! {
            @hdr $h $n $m $s
            @fields [$($f)* plain $fn: bool = $def,]
            @params [$($p,)* Param::boolean(stringify!($fn), $lbl, $s.$fn, $commit),]
            @rest $($($rest)*)?
        }
    };
}

macro_rules! catalog_mods {
    ($(
        pub mod $mod_name:ident {
            $(#[$meta:meta])*
            pub struct $name:ident ($display:expr $(, [$($kw:expr),* $(,)?])?) {
                $($body:tt)*
            }
            $($extra:item)*
        }
    )+) => {
        $(
            pub mod $mod_name {
                #[allow(unused_imports)]
                use shrimply_property_model::{Color, NumberRange as R, Param};
                catalog_mod_parse! {
                    @hdr [$(#[$meta])*] $name ($display, [$($($kw),*)?]) self
                    @fields []
                    @params []
                    @rest $($body)*
                }
                $($extra)*
            }
        )+
    };
}

catalog_mods! {
    pub mod alpha_outline {
        pub struct AlphaOutlineModifier("Alpha outline", ["stroke", "border", "contour", "edge"]) {
            scalar width = 3.0 => ("Width", R::range(0.0, 100.0, "px")),
            color color = Color::<u8>::BLACK => "Color",
        }
    }

    pub mod bulge_pinch {
        pub struct BulgePinchModifier("Bulge", ["pinch", "warp", "distortion", "inflate", "squeeze"]) {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            scalar radius = 0.5 => ("Radius", R::UNIT_X),
            scalar strength = 0.5 => ("Strength", R::SIGNED_UNIT),
        }
        center_preview!(BulgePinchModifier);
    }

    pub mod channel_mixer {
        pub struct ChannelMixerModifier("Channel mixer", ["RGB", "color channels", "colour channels"]) {
            scalar rr = 1.0 => ("Red ← red", R::range(-2.0, 2.0, "")),
            scalar rg = 0.0 => ("Red ← green", R::range(-2.0, 2.0, "")),
            scalar rb = 0.0 => ("Red ← blue", R::range(-2.0, 2.0, "")),
            scalar gr = 0.0 => ("Green ← red", R::range(-2.0, 2.0, "")),
            scalar gg = 1.0 => ("Green ← green", R::range(-2.0, 2.0, "")),
            scalar gb = 0.0 => ("Green ← blue", R::range(-2.0, 2.0, "")),
            scalar br = 0.0 => ("Blue ← red", R::range(-2.0, 2.0, "")),
            scalar bg = 0.0 => ("Blue ← green", R::range(-2.0, 2.0, "")),
            scalar bb = 1.0 => ("Blue ← blue", R::range(-2.0, 2.0, "")),
        }
    }

    pub mod chroma_key {
        pub struct ChromaKeyModifier("Chroma key", ["green screen", "blue screen", "keying"]) {
            color key_color = Color::<u8>::from_rgb(0, 255, 0) => "Key color",
            scalar similarity = 0.35 => ("Similarity", R::UNIT),
            scalar softness = 0.1 => ("Softness", R::UNIT),
            scalar spill_suppression = 0.5 => ("Spill", R::UNIT),
        }
    }

    pub mod color_correction {
        pub struct ColorCorrectionModifier("Color correction", ["color grade", "colour grade", "grading", "exposure", "contrast"]) {
            scalar exposure = 0.0 => ("Exposure", R::range(-10.0, 10.0, "stops")),
            scalar gamma = 1.0 => ("Gamma", R::range(0.01, 10.0, "")),
            scalar temperature = 0.0 => ("Temperature", R::SIGNED_UNIT),
            scalar tint = 0.0 => ("Tint", R::SIGNED_UNIT),
            scalar brightness = 0.0 => ("Brightness", R::SIGNED_UNIT),
            scalar contrast = 0.0 => ("Contrast", R::SIGNED_UNIT),
            angle hue_degrees = 0.0 => ("Hue", R::DEG),
            scalar saturation = 1.0 => ("Saturation", R::range(0.0, 2.0, "")),
            scalar value = 1.0 => ("Value", R::range(0.0, 2.0, "")),
        }
    }

    pub mod colorize_duotone {
        pub struct ColorizeDuotoneModifier("Duotone", ["colorize", "tint", "recolor", "two color", "two colour"]) {
            color shadow_color = Color::<u8>::BLACK => "Shadow color",
            color highlight_color = Color::<u8>::WHITE => "Highlight color",
        }
    }

    pub mod directional_blur {
        pub struct DirectionalBlurModifier("Directional blur") {
            scalar radius = 10.0 => ("Radius", R::range(0.0, 100.0, "px")),
            angle angle_degrees = 0.0 => ("Angle", R::DEG),
        }
        ray_preview!(DirectionalBlurModifier, 1.0, radius, angle_degrees);
    }

    pub mod displacement_map {
        #[serde(default)]
        pub struct DisplacementMapModifier("Displacement map", ["warp", "distortion", "height map", "texture displacement"]) {
            plain item_id: Option<uuid::Uuid> = None,
            scalar amount = 10.0 => ("Amount", R::PX_F32),
            scalar scale = DEFAULT_SCALE => ("Scale", R::range(0.0, R::UNBOUNDED_MAX, "px")),
            angle phase = 0.0 => ("Phase", R::DEG),
        }
        pub const DEFAULT_SCALE: f32 = 50.0;
        scalar_preview!(DisplacementMapModifier => [
            (x_axis amount, PRIMARY_COLOR),
            (y_min_one scale, SECONDARY_COLOR),
            (
                phase,
                TERTIARY_COLOR,
                Grab,
                |v, s| panko::Vec2::from_angle(v.to_radians()) * (s.min_element() * 0.18).max(48.0),
                |d, _| d.y.atan2(d.x).to_degrees()
            ),
        ]);
    }

    pub mod echo {
        pub struct EchoModifier("Echo", ["trails", "ghost", "afterimage", "temporal"]) {
            int count = 3.0 => ("Copies", R::int_range(1.0, 12.0, "")),
            int spacing = 2.0 => ("Frame spacing", R::int_range(1.0, 120.0, "")),
            scalar decay = 0.65 => ("Decay", R::UNIT),
        }
    }

    pub mod time_displacement {
        pub struct TimeDisplacementModifier("Time displacement", ["slit scan", "time warp", "temporal"]) {
            int frames = 3.0 => ("Frames", R::int_range(1.0, 16.0, "")),
            angle angle_degrees = 90.0 => ("Angle", R::DEG),
            scalar amount = 1.0 => ("Amount", R::UNIT),
        }
    }

    pub mod video_denoise {
        pub struct VideoDenoiseModifier("Video denoise", ["noise reduction", "temporal", "spatial", "remove grain"]) {
            scalar spatial = 0.35 => ("Spatial strength", R::UNIT),
            scalar temporal = 0.8 => ("Temporal strength", R::UNIT),
            int frames = 2.0 => ("Frames", R::int_range(1.0, 4.0, "")),
            scalar threshold = 0.12 => ("Threshold", R::UNIT),
        }
    }

    pub mod dots {
        pub struct DotsModifier("Dots", ["dot matrix", "led", "mosaic", "pixelate", "circles", "pointillism", "grid"]) {
            scalar size = 16.0 => ("Size", R::range(1.0, 512.0, "px")),
            color background_color = Color::<u8>::BLACK => "Background color",
        }
        scalar_preview!(DotsModifier => [
            (x_min_one size, PRIMARY_COLOR),
        ]);
    }

    pub mod drop_shadow {
        pub struct DropShadowModifier("Drop shadow") {
            vec2 offset = panko::Vec2::splat(10.0) => ("Offset", R::PX_INT, false),
            scalar blur_radius = 10.0 => ("Blur", R::range(0.0, 100.0, "px")),
            color color = Color::<u8>::BLACK.with_alpha(128) => "Color",
        }
    }

    pub mod edge_detection {
        pub struct EdgeDetectionModifier("Edge detection") {
            scalar amount = 1.0 => ("Amount", R::UNIT),
            color edge_color = Color::<u8>::WHITE => "Edge color",
            color background_color = Color::<u8>::BLACK => "Background color",
        }
    }

    pub mod emboss {
        pub struct EmbossModifier("Emboss") {
            angle direction_degrees = 135.0 => ("Direction", R::DEG),
            scalar depth = 1.0 => ("Depth", R::range(0.0, 20.0, "")),
            scalar amount = 1.0 => ("Amount", R::UNIT),
        }
        ray_preview!(EmbossModifier, 8.0, depth, direction_degrees);
    }

    pub mod film_grain {
        pub struct FilmGrainModifier("Noise", ["film grain", "grain", "analog", "texture"]) {
            scalar amount = 0.1 => ("Amount", R::UNIT),
            scalar size = 1.0 => ("Size", R::range(0.1, 20.0, "")),
            scalar colored = 0.0 => ("Color", R::UNIT),
            int seed = 0.0 => ("Seed", R::int_range(0.0, R::UNBOUNDED_MAX, "")),
        }
    }

    pub mod fisheye {
        pub struct FisheyeModifier("Fisheye", ["lens", "wide angle", "distortion", "warp"]) {
            scalar intensity = 0.5 => ("Intensity", R::SIGNED_UNIT),
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
        }
        center_preview!(FisheyeModifier);
    }

    pub mod glow_bloom {
        pub struct GlowBloomModifier("Glow", ["bloom", "glare", "halo", "light spill"]) {
            scalar threshold = 0.7 => ("Threshold", R::UNIT),
            scalar radius = 10.0 => ("Radius", R::range(0.0, 100.0, "px")),
            scalar intensity = 1.0 => ("Intensity", R::range(0.0, 10.0, "")),
        }
    }

    pub mod hsv {
        pub struct HsvModifier("HSV", ["hue", "saturation", "value", "color", "colour"]) {
            angle hue_degrees = 0.0 => ("Hue", R::DEG),
            scalar saturation = 1.0 => ("Saturation", R::range(0.0, 2.0, "")),
            scalar value = 1.0 => ("Value", R::range(0.0, 2.0, "")),
        }
    }

    pub mod invert {
        pub struct InvertModifier("Invert") {
            scalar amount = 1.0 => ("Amount", R::UNIT),
        }
    }

    pub mod kaleidoscope {
        pub struct KaleidoscopeModifier("Kaleidoscope", ["symmetry", "mirror", "pattern"]) {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            int segments = 6.0 => ("Segments", R::int_range(2.0, 64.0, "")),
            angle rotation_degrees = 0.0 => ("Rotation", R::DEG),
        }
        center_preview!(KaleidoscopeModifier);
    }

    pub mod lens_distortion {
        pub struct LensDistortionModifier("Lens distortion", ["barrel", "pincushion", "warp", "optics"]) {
            scalar distortion = 0.2 => ("Distortion", R::SIGNED_UNIT),
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
        }
        center_preview!(LensDistortionModifier);
    }

    pub mod luma_key {
        pub struct LumaKeyModifier("Luma key", ["luminance key", "brightness key", "keying", "matte"]) {
            scalar threshold = 0.5 => ("Threshold", R::UNIT),
            scalar softness = 0.1 => ("Softness", R::UNIT),
            bool invert = false => ("Invert", "edit-luma-key-invert"),
        }
    }

    pub mod mirror {
        pub struct MirrorModifier("Mirror") {
            bool horizontal = true => ("Horizontal", "edit-mirror"),
            bool vertical = false => ("Vertical", "edit-mirror"),
        }
    }

    pub mod opacity {
        pub struct OpacityModifier("Opacity") {
            scalar opacity = 1.0 => ("Opacity", R::UNIT),
        }
    }

    pub mod path_offset {
        #[serde(default)]
        pub struct PathOffsetModifier("Path offset", ["wiggle", "wave", "displace", "distortion", "warp"]) {
            scalar amplitude = 2.0 => ("Amplitude", R::range(0.0, R::UNBOUNDED_MAX, "px")),
            scalar spacing = 12.0 => ("Spacing", R::range(0.1, R::UNBOUNDED_MAX, "px")),
            int seed = 0.0 => ("Seed", R::int_range(0.0, R::UNBOUNDED_MAX, "")),
            int evolution = 0.0 => ("Evolution", R::int_range(R::UNBOUNDED_MIN, R::UNBOUNDED_MAX, "")),
        }
    }

    pub mod pixelate_mosaic {
        pub struct PixelateMosaicModifier("Mosaic", ["pixelate", "pixels", "blocky", "censor"]) {
            int block_width = 16.0 => ("Block width", R::int_range(1.0, 512.0, "")),
            int block_height = 16.0 => ("Block height", R::int_range(1.0, 512.0, "")),
        }
        scalar_preview!(PixelateMosaicModifier => [
            (x_min_one block_width, PRIMARY_COLOR),
            (y_min_one block_height, SECONDARY_COLOR),
        ]);
    }

    pub mod posterize {
        pub struct PosterizeModifier("Posterize") {
            int levels = 8.0 => ("Levels", R::int_range(2.0, 256.0, "")),
        }
    }

    pub mod radial_blur {
        pub struct RadialBlurModifier("Radial blur") {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            angle angle_degrees = 10.0 => ("Angle", R::new(-360.0, 360.0, 1.0, 2, "deg")),
            int samples = 16.0 => ("Samples", R::int_range(2.0, 128.0, "")),
        }
        center_preview!(RadialBlurModifier);
    }

    pub mod scanlines_crt {
        pub struct ScanlinesCrtModifier("CRT", ["scanlines", "television", "TV", "monitor", "retro", "VHS"]) {
            scalar spacing = 4.0 => ("Spacing", R::range(1.0, 100.0, "px")),
            scalar intensity = 0.3 => ("Intensity", R::UNIT),
            scalar curvature = 0.0 => ("Curvature", R::UNIT),
            scalar mask_strength = 0.25 => ("Mask strength", R::UNIT),
        }
        scalar_preview!(ScanlinesCrtModifier => [
            (x_min_one spacing, PRIMARY_COLOR),
            (
                curvature,
                SECONDARY_COLOR,
                ResizeVertical,
                |v, s| panko::Vec2::Y * v * s.y * 0.25,
                |d, s| d.y / (s.y * 0.25).max(1.0)
            ),
        ]);
    }

    pub mod shaky_path {
        #[serde(default)]
        pub struct ShakyPathModifier("Shaky path", ["shake", "jitter", "wiggle", "distortion", "warp", "roughen"]) {
            scalar amplitude = 4.0 => ("Amplitude", R::range(0.0, R::UNBOUNDED_MAX, "px")),
            scalar step_size = 10.0 => ("Step size", R::range(0.1, R::UNBOUNDED_MAX, "px")),
            int seed = 0.0 => ("Seed", R::int_range(0.0, R::UNBOUNDED_MAX, "")),
            int evolution = 0.0 => ("Evolution", R::int_range(R::UNBOUNDED_MIN, R::UNBOUNDED_MAX, "")),
        }
    }

    pub mod sharpen {
        pub struct SharpenModifier("Sharpen") {
            scalar amount = 0.5 => ("Amount", R::range(0.0, 2.0, "")),
            scalar radius = 2.0 => ("Radius", R::range(0.0, 20.0, "px")),
        }
    }

    pub mod threshold {
        pub struct ThresholdModifier("Threshold") {
            scalar threshold = 0.5 => ("Threshold", R::UNIT),
            color low_color = Color::<u8>::BLACK => "Low color",
            color high_color = Color::<u8>::WHITE => "High color",
        }
    }

    pub mod twirl {
        pub struct TwirlModifier("Twirl") {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            scalar radius = 0.5 => ("Radius", R::UNIT_X),
            angle angle_degrees = 90.0 => ("Angle", R::DEG),
        }
        center_preview!(TwirlModifier);
    }

    pub mod vignette {
        pub struct VignetteModifier("Vignette", ["edge darkening", "dark corners", "spotlight"]) {
            scalar amount = 0.5 => ("Amount", R::UNIT),
            scalar midpoint = 0.5 => ("Midpoint", R::UNIT),
            scalar softness = 0.5 => ("Softness", R::UNIT),
        }
        scalar_preview!(VignetteModifier => [
            (
                midpoint,
                PRIMARY_COLOR,
                ResizeHorizontal,
                |v, s| panko::Vec2::X * v.clamp(0.0, 1.0) * s.x * 0.5 * core::f32::consts::SQRT_2,
                |d, s| (d.x / (s.x * 0.5).max(1.0) / core::f32::consts::SQRT_2).clamp(0.0, 1.0)
            ),
            (
                softness,
                SECONDARY_COLOR,
                ResizeVertical,
                |v, s| panko::Vec2::Y * v.clamp(0.0, 1.0) * s.y * 0.5,
                |d, s| (d.y / (s.y * 0.5).max(1.0)).clamp(0.0, 1.0)
            ),
        ]);
    }

    pub mod wave_ripple {
        pub struct WaveRippleModifier("Wave", ["ripple", "distortion", "warp", "displacement", "water"]) {
            scalar amplitude = 10.0 => ("Amplitude", R::PX_F32),
            scalar wavelength = 50.0 => ("Wavelength", R::range(0.0, R::UNBOUNDED_MAX, "px")),
            angle angle_degrees = 0.0 => ("Angle", R::DEG),
            angle phase = 0.0 => ("Phase", R::DEG),
        }
        ray_preview!(WaveRippleModifier, 1.0, amplitude, angle_degrees);
    }

    pub mod zoom_blur {
        #[serde(default)]
        pub struct ZoomBlurModifier("Zoom blur", ["color split", "RGB split", "chromatic aberration"]) {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            scalar strength = 0.2 => ("Strength", R::SIGNED_UNIT),
            scalar color_split = 0.0 => ("Color split", R::UNIT),
            int samples = 16.0 => ("Samples", R::int_range(2.0, 128.0, "")),
        }
        center_preview!(ZoomBlurModifier);
    }
}

catalog_mods! {
    pub mod camera_shake {
        pub struct CameraShakeModifier("Camera shake", ["handheld", "wiggle", "impact", "jitter"]) {
            scalar strength = 0.5 => ("Strength", R::UNIT),
            vec2 amplitude = panko::Vec2::new(24.0, 16.0) => ("Amplitude", R::range(0.0, 4096.0, "px"), false),
            angle rotation = 1.0 => ("Rotation", R::range(0.0, 45.0, "deg")),
            scalar speed = 6.0 => ("Speed", R::range(0.0, 120.0, "Hz")),
            int seed = 0.0 => ("Seed", R::int_range(0.0, R::UNBOUNDED_MAX, "")),
            bool auto_zoom = true => ("Auto zoom", "edit-camera-shake"),
        }
    }

    pub mod glitch {
        pub struct GlitchModifier("Glitch", ["digital", "RGB split", "corruption", "tearing"]) {
            scalar strength = 0.35 => ("Strength", R::UNIT),
            scalar color_split = 0.5 => ("Color split", R::UNIT),
            scalar blocks = 0.25 => ("Blocks", R::UNIT),
            scalar speed = 15.0 => ("Speed", R::range(0.0, 120.0, "Hz")),
            int seed = 0.0 => ("Seed", R::int_range(0.0, R::UNBOUNDED_MAX, "")),
        }
    }

    pub mod turbulent_displacement {
        pub struct TurbulentDisplacementModifier("Turbulent displacement", ["turbulent displace", "heat haze", "water", "warp", "noise"]) {
            scalar amount = 30.0 => ("Amount", R::range(-1024.0, 1024.0, "px")),
            scalar scale = 120.0 => ("Scale", R::range(1.0, 4096.0, "px")),
            int detail = 4.0 => ("Detail", R::int_range(1.0, 8.0, "")),
            scalar evolution = 0.0 => ("Evolution", R::range(R::UNBOUNDED_MIN, R::UNBOUNDED_MAX, "")),
            scalar speed = 0.5 => ("Speed", R::range(-120.0, 120.0, "Hz")),
            int seed = 0.0 => ("Seed", R::int_range(0.0, R::UNBOUNDED_MAX, "")),
        }
    }
}

pub mod erode_dilate {
    use shrimply_property_model::timeline_value::deserialize_timeline_value;

    step_enum! {
        pub enum ErodeDilateOperation {
            Erode => ("erode", "Erode"),
            #[default]
            Dilate => ("dilate", "Dilate"),
        }
    }

    shrimply_property_model::define_modifier! {
        pub struct ErodeDilateModifier(
            "Erode",
            ["dilate", "morphology", "expand mask", "contract mask", "grow", "shrink"]
        ) {
            #[serde(deserialize_with = "deserialize_timeline_value")]
            other operation: ErodeDilateOperation = ErodeDilateOperation::Dilate,
            number radius = 5.0,
        }
    }

    scalar_preview!(ErodeDilateModifier => [
        (
            radius,
            PRIMARY_COLOR,
            ResizeHorizontal,
            |v, _| panko::Vec2::X * v.max(0.0),
            |d, _| d.x.max(0.0)
        ),
    ]);
}

pub mod gaussian_blur {
    use shrimply_property_model::{NumberRange as R, Param};

    #[shrimply_property_model::model_enum]
    pub enum GaussianBlurChannels {
        #[default]
        Rgba,
        Rgb,
        Alpha,
    }

    shrimply_property_model::define_modifier! {
        #[serde(default)]
        pub struct GaussianBlurModifier("Gaussian blur") {
            number2 radius = panko::Vec2::splat(10.0),
            plain channels: GaussianBlurChannels = GaussianBlurChannels::Rgba,
        }
        params(self) => vec![
            Param::vec2("radius", "Radius", &self.radius, R::int_range(0.0, 100.0, "px"), true),
        ];
    }
}

pub mod halftone {
    use shrimply_property_model::timeline_value::deserialize_timeline_value;

    step_enum! {
        pub enum HalftoneMode {
            #[default]
            Monochrome => ("monochrome", "Monochrome"),
            RgbDots => ("rgb_dots", "RGB dots"),
            CmykDots => ("cmyk_dots", "CMYK dots"),
        }
    }

    shrimply_property_model::define_modifier! {
        #[serde(default)]
        pub struct HalftoneModifier("Halftone", ["dots", "comic", "print", "newspaper"]) {
            number size = 8.0,
            number angle_degrees = 45.0,
            number contrast = 1.0,
            #[serde(deserialize_with = "deserialize_timeline_value")]
            other mode: HalftoneMode = HalftoneMode::Monochrome,
            number rgb_distance = 4.0,
            number channel_angle_offset = 30.0,
        }
    }
}

pub mod kuwahara {
    use shrimply_property_model::timeline_value::deserialize_timeline_value;

    step_enum! {
        pub enum KuwaharaVersion {
            #[default]
            Classic => ("classic", "Classic"),
            Generalized => ("generalized", "Generalized"),
        }
    }

    shrimply_property_model::define_modifier! {
        pub struct KuwaharaModifier("Kuwahara", ["painterly", "oil paint", "painting", "stylize"]) {
            #[serde(deserialize_with = "deserialize_timeline_value")]
            other version: KuwaharaVersion = KuwaharaVersion::Classic,
            number radius = 4.0,
        }
    }
}

pub mod rasterize {
    use shrimply_property_model::{
        VideoSampleMethod,
        timeline_value::{TimelineValue, deserialize_timeline_value},
    };

    shrimply_property_model::define_modifier! {
        #[serde(default)]
        pub struct RasterizeModifier("Rasterize") {
            plain marker: bool = false,
            #[serde(deserialize_with = "deserialize_timeline_value")]
            sample_method sample_method = VideoSampleMethod::default(),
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

catalog_mods! {
    pub mod lens_flare {
        pub struct LensFlareModifier("Lens flare", ["glare", "ghosts", "lens reflections"]) {
            vec2 center = panko::Vec2::new(0.25, 0.3) => ("Center", R::UNIT_X, false),
            scalar scale = 1.0 => ("Scale", R::range(0.0, 4.0, "")),
            scalar intensity = 1.0 => ("Intensity", R::range(0.0, 5.0, "")),
            scalar ghosts = 0.6 => ("Ghosts", R::UNIT),
            color tint = Color::<u8>::from_rgb(255, 225, 180) => "Tint",
        }
        center_preview!(LensFlareModifier);
    }

    pub mod anamorphic_streaks {
        pub struct AnamorphicStreaksModifier("Anamorphic streaks", ["flare", "glare", "light streaks"]) {
            scalar threshold = 0.8 => ("Threshold", R::UNIT),
            scalar radius = 96.0 => ("Radius", R::range(0.0, 256.0, "px")),
            angle angle_degrees = 0.0 => ("Angle", R::DEG),
            scalar intensity = 1.0 => ("Intensity", R::range(0.0, 5.0, "")),
            color tint = Color::<u8>::from_rgb(80, 156, 255) => "Tint",
        }
        ray_preview!(AnamorphicStreaksModifier, 1.0, radius, angle_degrees);
    }

    pub mod starburst {
        pub struct StarburstModifier("Starburst", ["glint", "glare", "aperture diffraction"]) {
            scalar threshold = 0.85 => ("Threshold", R::UNIT),
            scalar radius = 32.0 => ("Radius", R::range(0.0, 96.0, "px")),
            int axes = 3.0 => ("Ray pairs", R::int_range(2.0, 8.0, "")),
            angle angle_degrees = 15.0 => ("Angle", R::DEG),
            scalar intensity = 1.0 => ("Intensity", R::range(0.0, 5.0, "")),
            color tint = Color::<u8>::WHITE => "Tint",
        }
        ray_preview!(StarburstModifier, 1.0, radius, angle_degrees);
    }

    pub mod halation {
        pub struct HalationModifier("Halation", ["film", "halo", "glow", "bloom"]) {
            scalar threshold = 0.7 => ("Threshold", R::UNIT),
            int radius = 12.0 => ("Radius", R::int_range(0.0, 64.0, "px")),
            scalar intensity = 0.8 => ("Intensity", R::range(0.0, 5.0, "")),
            color tint = Color::<u8>::from_rgb(255, 54, 12) => "Tint",
        }
    }

    pub mod light_rays {
        pub struct LightRaysModifier("Light rays", ["sunbeams", "volumetric", "god rays", "shafts"]) {
            vec2 center = panko::Vec2::new(0.5, 0.2) => ("Center", R::UNIT_X, false),
            scalar threshold = 0.65 => ("Threshold", R::UNIT),
            scalar distance = 0.6 => ("Distance", R::UNIT),
            scalar intensity = 0.8 => ("Intensity", R::range(0.0, 5.0, "")),
            int samples = 64.0 => ("Samples", R::int_range(2.0, 256.0, "")),
            color tint = Color::<u8>::WHITE => "Tint",
        }
        center_preview!(LightRaysModifier);
    }

    pub mod light_leaks {
        pub struct LightLeaksModifier("Light leaks", ["film", "burn", "exposure"]) {
            vec2 center = panko::Vec2::new(0.0, 0.5) => ("Center", R::UNIT_X, false),
            scalar scale = 1.0 => ("Scale", R::range(0.0, 4.0, "")),
            scalar intensity = 0.75 => ("Intensity", R::range(0.0, 5.0, "")),
            angle angle_degrees = 0.0 => ("Angle", R::DEG),
            scalar speed = 1.0 => ("Speed", R::range(-10.0, 10.0, "")),
            angle phase = 0.0 => ("Phase", R::DEG),
            color tint = Color::<u8>::from_rgb(255, 93, 25) => "Tint",
        }
        center_preview!(LightLeaksModifier);
    }

    pub mod light_sweep {
        pub struct LightSweepModifier("Light sweep", ["shine", "reflection", "glint"]) {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            scalar width = 100.0 => ("Width", R::range(0.0, 2048.0, "px")),
            angle angle_degrees = 20.0 => ("Angle", R::DEG),
            scalar intensity = 0.8 => ("Intensity", R::range(0.0, 5.0, "")),
            color tint = Color::<u8>::WHITE => "Tint",
        }
        center_preview!(LightSweepModifier);
    }

    pub mod bokeh_blur {
        pub struct BokehBlurModifier("Bokeh blur", ["defocus", "lens blur", "aperture"]) {
            scalar radius = 10.0 => ("Radius", R::range(0.0, 100.0, "px")),
            int blades = 6.0 => ("Aperture blades", R::int_range(3.0, 16.0, "")),
            scalar roundness = 0.2 => ("Roundness", R::UNIT),
            angle rotation = 0.0 => ("Rotation", R::DEG),
            scalar gain = 2.0 => ("Gain", R::range(0.0, 10.0, "")),
            int samples = 96.0 => ("Samples", R::int_range(8.0, 256.0, "")),
        }
        ray_preview!(BokehBlurModifier, 1.0, radius, rotation);
    }

    pub mod tilt_shift {
        pub struct TiltShiftModifier("Tilt-shift", ["miniature", "focus blur", "lens blur"]) {
            vec2 center = panko::Vec2::splat(0.5) => ("Center", R::UNIT_X, false),
            angle angle_degrees = 0.0 => ("Angle", R::DEG),
            scalar band_width = 0.2 => ("Band width", R::UNIT),
            scalar feather = 0.3 => ("Feather", R::UNIT),
            scalar radius = 12.0 => ("Radius", R::range(0.0, 100.0, "px")),
            scalar gain = 1.0 => ("Gain", R::range(0.0, 10.0, "")),
            int samples = 64.0 => ("Samples", R::int_range(8.0, 256.0, "")),
        }
        center_preview!(TiltShiftModifier);
    }
}
