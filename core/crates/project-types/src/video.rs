#[crate::model_enum(hash)]
#[repr(u8)]
pub enum VideoSampleMethod {
    #[default]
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
}

impl VideoSampleMethod {
    pub fn samples_texel_centers_exactly(self) -> bool {
        matches!(self, Self::Nearest | Self::Bilinear | Self::Bicubic)
    }
}

macro_rules! video_choices {
    ($name:ident { $($(#[$attribute:meta])* $variant:ident = $id:literal => $key:literal, $label:literal;)+ }) => {
        #[repr(u32)]
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize)]
        pub enum $name {
            $($(#[$attribute])* #[serde(rename = $key)] $variant = $id,)+
        }

        impl $name {
            pub const CHOICES: &'static [(&'static str, &'static str)] = &[$(($key, $label),)+];
        }
    };
}

video_choices! {
    GridShape {
        #[default]
        Circle = 0 => "circle", "Circle";
        Square = 1 => "square", "Square";
        Diamond = 2 => "diamond", "Diamond";
        Hexagon = 3 => "hexagon", "Hexagon";
    }
}

video_choices! {
    ColorGradingTransfer {
        #[default]
        Srgb = 0 => "srgb", "sRGB";
        Linear = 1 => "linear", "Linear";
        BmdFilmGen5 = 2 => "bmd_film_gen5", "Blackmagic Film Gen 5";
        BmdFilmGen4 = 3 => "bmd_film_gen4", "Blackmagic Film Gen 4";
        BmdExtendedVideo = 4 => "bmd_extended_video", "Blackmagic Extended Video (curve)";
        AcesCct = 5 => "aces_cct", "ACEScct";
        RedLog3G10 = 6 => "red_log3g10", "RED Log3G10";
        Rec709 = 7 => "rec709", "Rec.709 (camera)";
        Gamma22 = 8 => "gamma_2_2", "Gamma 2.2";
        Gamma24 = 9 => "gamma_2_4", "Gamma 2.4";
        ArriLogC3 = 10 => "arri_log_c3", "ARRI LogC3 (EI 800)";
        ArriLogC4 = 11 => "arri_log_c4", "ARRI LogC4";
        SonySLog3 = 12 => "sony_s_log3", "Sony S-Log3";
        PanasonicVLog = 13 => "panasonic_v_log", "Panasonic V-Log";
        CanonLog2 = 14 => "canon_log2", "Canon Log 2";
        CanonLog3 = 15 => "canon_log3", "Canon Log 3";
        AppleLog = 16 => "apple_log", "Apple Log / Apple Log 2";
        DavinciIntermediate = 17 => "davinci_intermediate", "DaVinci Intermediate";
        Pq = 18 => "pq", "PQ (100-nit linear reference)";
        Hlg = 19 => "hlg", "HLG (scene)";
    }
}

video_choices! {
    ColorGradingGamut {
        #[default]
        Rec709 = 0 => "rec709", "sRGB / Rec.709";
        Rec2020 = 1 => "rec2020", "Rec.2020";
        RedWideGamutRgb = 2 => "red_wide_gamut_rgb", "REDWideGamutRGB";
        BmdWideGamutGen5 = 3 => "bmd_wide_gamut_gen5", "Blackmagic Wide Gamut Gen 5";
        P3D65 = 4 => "p3_d65", "P3-D65 (Display P3 primaries)";
        AcesAp0 = 5 => "aces_ap0", "ACES AP0 (ACES2065-1)";
        AcesAp1 = 6 => "aces_ap1", "ACES AP1 (ACEScg / ACEScct)";
        ArriWideGamut3 = 7 => "arri_wide_gamut_3", "ARRI Wide Gamut 3";
        ArriWideGamut4 = 8 => "arri_wide_gamut_4", "ARRI Wide Gamut 4";
        SonySGamut3 = 9 => "sony_s_gamut3", "Sony S-Gamut3";
        SonySGamut3Cine = 10 => "sony_s_gamut3_cine", "Sony S-Gamut3.Cine";
        PanasonicVGamut = 11 => "panasonic_v_gamut", "Panasonic V-Gamut";
        CanonCinemaGamut = 12 => "canon_cinema_gamut", "Canon Cinema Gamut (D65)";
        DavinciWideGamut = 13 => "davinci_wide_gamut", "DaVinci Wide Gamut";
        AppleWideGamut = 14 => "apple_wide_gamut", "Apple Wide Gamut (Apple Log 2)";
    }
}
