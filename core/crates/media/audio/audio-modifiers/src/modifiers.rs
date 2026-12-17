use shrimply_property_model::{NumberRange, Param, define_modifier, timeline_value::TimelineValue};

const fn sp<'a>(
    field: &'static str,
    label: &'static str,
    value: &'a TimelineValue<f32>,
    min: f64,
    max: f64,
    unit: &'static str,
) -> Param<'a> {
    Param::scalar(field, label, value, NumberRange::range(min, max, unit))
}

selector_enum! {
    #[serde(rename_all = "snake_case")]
    pub enum DenoiseEngine {
        #[default]
        Rnnoise => ("rnnoise", "RNNoise"),
        DeepFilterNet => ("deep_filter_net", "DeepFilterNet"),
    }
}

selector_enum! {
    #[serde(rename_all = "snake_case")]
    pub enum FilterMode {
        #[default]
        LowPass => ("low_pass", "Low-pass"),
        HighPass => ("high_pass", "High-pass"),
    }
}

selector_enum! {
    #[serde(rename_all = "snake_case")]
    pub enum PitchQuality {
        #[default]
        Balanced => ("balanced", "Balanced"),
        LowLatency => ("low_latency", "Low latency"),
    }
}

selector_enum! {
    #[serde(rename_all = "snake_case")]
    pub enum ReverbMode {
        RoomCapture => ("room_capture", "Room capture"),
        #[default]
        Classic => ("classic", "Classic"),
    }
}

macro_rules! audio_modifier_parse {
    (
        @hdr $name:ident ($display:expr, [$($kw:expr),*]) $s:ident
        @fields [$($fields:tt)*]
        @params [$($params:expr,)*]
        @rest
    ) => {
        define_modifier! {
            #[serde(default)]
            pub struct $name ($display, [$($kw),*]) {
                $($fields)*
            }
            params($s) => vec![$($params),*];
        }
    };
    (
        @hdr $name:ident $meta:tt $s:ident
        @fields [$($fields:tt)*]
        @params [$($params:expr,)*]
        @rest number $fname:ident = $def:expr => ($label:literal, $min:expr, $max:expr, $unit:literal) $(, $($rest:tt)*)?
    ) => {
        audio_modifier_parse! {
            @hdr $name $meta $s
            @fields [$($fields)* number $fname = $def,]
            @params [$($params,)* sp(stringify!($fname), $label, &$s.$fname, $min, $max, $unit),]
            @rest $($($rest)*)?
        }
    };
    (
        @hdr $name:ident $meta:tt $s:ident
        @fields [$($fields:tt)*]
        @params [$($params:expr,)*]
        @rest select $fname:ident : $ty:ty = $def:expr => $label:literal $(, $($rest:tt)*)?
    ) => {
        audio_modifier_parse! {
            @hdr $name $meta $s
            @fields [$($fields)* plain $fname: $ty = $def,]
            @params [$($params,)* $s.$fname.param(stringify!($fname), $label),]
            @rest $($($rest)*)?
        }
    };
    (
        @hdr $name:ident $meta:tt $s:ident
        @fields [$($fields:tt)*]
        @params [$($params:expr,)*]
        @rest bool $fname:ident = $def:expr => $label:literal $(, $($rest:tt)*)?
    ) => {
        audio_modifier_parse! {
            @hdr $name $meta $s
            @fields [$($fields)* plain $fname: bool = $def,]
            @params [$($params,)* Param::boolean(stringify!($fname), $label, $s.$fname, ""),]
            @rest $($($rest)*)?
        }
    };
}

macro_rules! audio_modifiers {
    ($(
        pub struct $name:ident ($display:expr, [$($kw:expr),* $(,)?]) {
            $($body:tt)*
        }
    )+) => {
        $(
            audio_modifier_parse! {
                @hdr $name ($display, [$($kw),*]) self
                @fields []
                @params []
                @rest $($body)*
            }
        )+
    };
}

audio_modifiers! {
    pub struct GainModifier("Gain", ["volume", "level", "amplify"]) {
        number decibels = 0.0 => ("Level", -60.0, 36.0, "dB"),
    }

    pub struct PanModifier("Pan", ["balance", "left right", "stereo position"]) {
        number position = 0.0 => ("Position", -1.0, 1.0, ""),
    }

    pub struct StereoWidthModifier("Stereo width", ["stereo imaging", "widen", "mono"]) {
        number width = 1.0 => ("Width", 0.0, 2.0, "%"),
    }

    pub struct TremoloModifier("Tremolo", ["amplitude modulation", "pulse"]) {
        number rate_hz = 5.0 => ("Rate", 0.1, 20.0, "Hz"),
        number depth = 0.5 => ("Depth", 0.0, 1.0, "%"),
    }

    pub struct EqualizerModifier("3-band EQ", ["equalizer", "equalization", "tone"]) {
        number low_db = 0.0 => ("Low", -24.0, 24.0, "dB"),
        number mid_db = 0.0 => ("Mid", -24.0, 24.0, "dB"),
        number high_db = 0.0 => ("High", -24.0, 24.0, "dB"),
    }

    pub struct ParametricEqModifier("Parametric EQ", ["parametric", "eq", "equalizer", "curve", "frequency", "shelf", "bell", "high pass"]) {
        number hp_freq_hz = 20.0 => ("High-Pass Freq", 20.0, 2_000.0, "Hz"),
        number hp_q = 0.707 => ("High-Pass Q", 0.5, 4.0, "Q"),
        number low_freq_hz = 100.0 => ("Low Freq", 30.0, 500.0, "Hz"),
        number low_gain_db = 0.0 => ("Low Gain", -24.0, 24.0, "dB"),
        number low_q = 0.707 => ("Low Q", 0.3, 4.0, "Q"),
        number low_mid_freq_hz = 500.0 => ("Low-Mid Freq", 100.0, 3_000.0, "Hz"),
        number low_mid_gain_db = 0.0 => ("Low-Mid Gain", -24.0, 24.0, "dB"),
        number low_mid_q = 1.0 => ("Low-Mid Q", 0.3, 10.0, "Q"),
        number high_mid_freq_hz = 2_500.0 => ("High-Mid Freq", 500.0, 10_000.0, "Hz"),
        number high_mid_gain_db = 0.0 => ("High-Mid Gain", -24.0, 24.0, "dB"),
        number high_mid_q = 1.0 => ("High-Mid Q", 0.3, 10.0, "Q"),
        number high_freq_hz = 10_000.0 => ("High Freq", 2_000.0, 20_000.0, "Hz"),
        number high_gain_db = 0.0 => ("High Gain", -24.0, 24.0, "dB"),
        number high_q = 0.707 => ("High Q", 0.3, 4.0, "Q"),
    }

    pub struct LoudnessNormalizeModifier("Loudness Normalize", ["lufs", "loudness", "normalize", "youtube", "r128", "-14"]) {
        number target_lufs = -14.0 => ("Target", -36.0, 0.0, "LUFS"),
        number measured_lufs = -14.0 => ("Measured", -70.0, 0.0, "LUFS"),
        number ceiling_db = -1.0 => ("Ceiling", -12.0, 0.0, "dB"),
    }

    pub struct FilterModifier("Filter", ["low pass", "high pass", "band pass", "cutoff", "EQ"]) {
        select mode: FilterMode = FilterMode::default() => "Mode",
        number cutoff_hz = 5_000.0 => ("Cutoff", 20.0, 20_000.0, "Hz"),
        number resonance = std::f32::consts::FRAC_1_SQRT_2 => ("Resonance", 0.5, 10.0, "Q"),
    }

    pub struct NoiseGateModifier("Noise gate", ["gate", "silence", "threshold"]) {
        number threshold_db = -40.0 => ("Threshold", -80.0, 0.0, "dB"),
        number attack_ms = 5.0 => ("Attack", 0.1, 500.0, "ms"),
        number release_ms = 100.0 => ("Release", 1.0, 2_000.0, "ms"),
    }

    pub struct BitcrusherModifier("Bitcrusher", ["lofi", "lo-fi", "8-bit", "degrade"]) {
        number resolution_bits = 8.0 => ("Resolution", 2.0, 24.0, "bit"),
        number sample_rate_hz = 12_000.0 => ("Sample rate", 1_000.0, 48_000.0, "Hz"),
        number mix = 1.0 => ("Mix", 0.0, 1.0, "%"),
    }

    pub struct ChorusModifier("Chorus", ["ensemble", "doubling", "widen"]) {
        number rate_hz = 0.8 => ("Rate", 0.05, 5.0, "Hz"),
        number depth_ms = 3.0 => ("Depth", 0.0, 10.0, "ms"),
        number delay_ms = 15.0 => ("Delay", 5.0, 30.0, "ms"),
        number mix = 0.5 => ("Mix", 0.0, 1.0, "%"),
    }

    pub struct CompressorModifier("Compressor", ["compression", "dynamics", "leveling"]) {
        number threshold_db = -18.0 => ("Threshold", -60.0, 0.0, "dB"),
        number ratio = 2.0 => ("Ratio", 1.0, 20.0, ":1"),
        number attack_ms = 20.0 => ("Attack", 0.01, 2_000.0, "ms"),
        number release_ms = 250.0 => ("Release", 0.01, 9_000.0, "ms"),
        number makeup_db = 0.0 => ("Makeup", 0.0, 36.0, "dB"),
        number mix = 1.0 => ("Mix", 0.0, 1.0, ""),
    }

    pub struct LimiterModifier("Limiter", ["peak", "clipping", "ceiling"]) {
        number ceiling_db = 0.0 => ("Ceiling", -24.0, 0.0, "dB"),
        number release_ms = 50.0 => ("Release", 1.0, 8_000.0, "ms"),
    }

    pub struct CloseUpModifier("Close up", ["close mic", "intimate", "proximity", "warm", "podcast"]) {
        number distance_cm = 15.0 => ("Distance", 3.0, 100.0, "cm"),
    }

    pub struct VoiceColorModifier("Phone mic", ["microphone", "phone", "recording", "preamp", "AGC"]) {
        number amount = 0.35 => ("Effect strength", 0.0, 1.0, "%"),
        bool auto_level = true => "Auto level",
    }

    pub struct EchoModifier("Echo", ["delay", "repeat", "feedback"]) {
        number delay_ms = 250.0 => ("Delay", 1.0, 2_000.0, "ms"),
        number feedback = 0.35 => ("Feedback", 0.0, 0.95, "%"),
        bool ping_pong = false => "Ping-pong",
        number mix = 0.25 => ("Mix", 0.0, 1.0, "%"),
    }

    pub struct DistortionModifier("Distortion", ["overdrive", "saturation", "clipping"]) {
        number drive_db = 12.0 => ("Drive", 0.0, 48.0, "dB"),
        number tone = 0.5 => ("Tone", 0.0, 1.0, "%"),
        number mix = 1.0 => ("Mix", 0.0, 1.0, "%"),
    }
}

define_modifier! {
    #[serde(default)]
    pub struct ReverbModifier("Reverb", ["room", "ambience", "space", "recording", "distance"]) {
        #[serde(default)]
        plain mode: ReverbMode = ReverbMode::RoomCapture,
        number room_size = 0.5,
        number decay_seconds = 1.5,
        number damping = 0.5,
        number pre_delay_ms = 20.0,
        number mix = 0.25,
        number distance_m = 1.5,
    }
    params(self) => {
        let mut controls = vec![self.mode.param("mode", "Mode")];
        if self.mode == ReverbMode::RoomCapture {
            controls.push(sp("distance_m", "Distance", &self.distance_m, 0.2, 5.0, "m"));
        }
        controls.push(sp("room_size", "Room scale", &self.room_size, 0.0, 1.0, "%"));
        if self.mode == ReverbMode::RoomCapture {
            controls.push(sp("damping", "Absorption", &self.damping, 0.0, 1.0, "%"));
        } else {
            controls.extend([
                sp("decay_seconds", "Decay", &self.decay_seconds, 0.1, 20.0, "s"),
                sp("damping", "Damping", &self.damping, 0.0, 1.0, "%"),
                sp("pre_delay_ms", "Pre-delay", &self.pre_delay_ms, 0.0, 500.0, "ms"),
                sp("mix", "Mix", &self.mix, 0.0, 1.0, "%"),
            ]);
        }
        controls
    };

    #[serde(default)]
    pub struct PitchModifier("Pitch", ["transpose", "semitones", "formant", "tune"]) {
        number semitones = 0.0,
        number formant_semitones = 0.0,
        plain preserve_formants: bool = true,
        plain quality: PitchQuality = PitchQuality::default(),
        plain link_channels: bool = true,
    }
    params(self) => {
        let mut controls = vec![
            self.quality.param("quality", "Quality"),
            sp("semitones", "Semitones", &self.semitones, -24.0, 24.0, "st"),
            Param::boolean("preserve_formants", "Preserve formants", self.preserve_formants, ""),
        ];
        if !self.preserve_formants {
            controls.push(sp("formant_semitones", "Formant shift", &self.formant_semitones, -12.0, 12.0, "st"));
        }
        controls.push(Param::boolean("link_channels", "Link stereo channels", self.link_channels, ""));
        controls
    };

    #[serde(default)]
    pub struct DenoiseModifier("Denoise", ["noise removal", "noise reduction", "cleanup", "RNNoise"]) {
        plain engine: DenoiseEngine = DenoiseEngine::default(),
        number amount = 1.0,
        number reduction_db = 12.0,
    }
    params(self) => {
        let mut controls = vec![
            self.engine.param("engine", "Engine"),
            sp("amount", "Amount", &self.amount, 0.0, 1.0, "%"),
        ];
        if self.engine == DenoiseEngine::DeepFilterNet {
            controls.push(sp("reduction_db", "Reduction", &self.reduction_db, 0.01, 97.0, "dB"));
        }
        controls
    };
}
