use crate::Color;

macro_rules! layer_blend_modes {
    ($( $(#[$attr:meta])* $mode:ident ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
        #[serde(rename_all = "snake_case")]
        #[repr(u8)]
        pub enum LayerBlendMode {
            $($(#[$attr])* $mode,)+
        }

        impl LayerBlendMode {
            pub const ALL: &'static [Self] = &[$(Self::$mode),+];
        }
    };
}

layer_blend_modes! {
    PassThrough,
    #[default]
    Normal,
    Dissolve,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    Add,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Reflect,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl LayerBlendMode {
    /// Match Ika's layer_opacity. Unseeded canvas layers use seed zero and
    /// pack the destination x and y coordinates into the low and high halves.
    #[inline]
    pub fn coverage(self, alpha: f32, seed: u32, index: u32) -> f32 {
        if self != Self::Dissolve || alpha <= 0. {
            return alpha;
        }
        use crate::math::noise::{GOLDEN_RATIO_32, mix_bits};
        let noise = mix_bits(seed ^ index.wrapping_mul(GOLDEN_RATIO_32));
        (noise as f32 <= alpha * u32::MAX as f32) as u8 as f32
    }
}

impl Color<f32> {
    pub fn blend_rgb<const CLAMP: bool>(self, destination: Self, mode: LayerBlendMode) -> Self {
        let color = match mode {
            LayerBlendMode::Hue => self
                .with_saturation(destination.saturation())
                .with_luminosity(destination.luminosity()),
            LayerBlendMode::Saturation => destination
                .with_saturation(self.saturation())
                .with_luminosity(destination.luminosity()),
            LayerBlendMode::Color => self.with_luminosity(destination.luminosity()),
            LayerBlendMode::Luminosity => destination.with_luminosity(self.luminosity()),
            LayerBlendMode::DarkerColor => {
                if self.luminosity() < destination.luminosity() {
                    self
                } else {
                    destination
                }
            }
            LayerBlendMode::LighterColor => {
                if self.luminosity() > destination.luminosity() {
                    self
                } else {
                    destination
                }
            }
            _ => Self::new(
                blend_channel(self.r, destination.r, mode),
                blend_channel(self.g, destination.g, mode),
                blend_channel(self.b, destination.b, mode),
                self.a,
            ),
        };
        if CLAMP {
            color.map_rgb(|channel| channel.clamp(0.0, 1.0))
        } else {
            color
        }
    }

    pub fn blend_over<const CLAMP: bool>(
        self,
        destination: Self,
        mode: LayerBlendMode,
        source_alpha: f32,
    ) -> Self {
        let source_alpha = source_alpha.clamp(0.0, 1.0);
        let output_alpha = source_alpha + destination.a * (1.0 - source_alpha);
        if output_alpha <= f32::EPSILON {
            return Self::TRANSPARENT;
        }
        let blended = self.blend_rgb::<CLAMP>(destination, mode);
        let channel = |source: f32, destination_channel: f32, blended_channel: f32| {
            ((1.0 - destination.a) * source_alpha * source
                + (1.0 - source_alpha) * destination.a * destination_channel
                + source_alpha * destination.a * blended_channel)
                / output_alpha
        };
        Self::new(
            channel(self.r, destination.r, blended.r),
            channel(self.g, destination.g, blended.g),
            channel(self.b, destination.b, blended.b),
            output_alpha,
        )
    }

    #[inline(always)]
    fn luminosity(self) -> f32 {
        0.3 * self.r + 0.59 * self.g + 0.11 * self.b
    }

    #[inline(always)]
    fn saturation(self) -> f32 {
        self.r.max(self.g).max(self.b) - self.r.min(self.g).min(self.b)
    }

    #[inline(always)]
    fn with_luminosity(self, luminosity: f32) -> Self {
        let delta = luminosity - self.luminosity();
        self.map_rgb(|channel| channel + delta).clip_rgb()
    }

    #[inline(always)]
    fn clip_rgb(mut self) -> Self {
        let luminosity = self.luminosity();
        let minimum = self.r.min(self.g).min(self.b);
        let maximum = self.r.max(self.g).max(self.b);
        if minimum < 0.0 {
            let scale = luminosity / (luminosity - minimum);
            self = self.map_rgb(|c| luminosity + (c - luminosity) * scale);
        }
        if maximum > 1.0 {
            let scale = (1.0 - luminosity) / (maximum - luminosity);
            self = self.map_rgb(|c| luminosity + (c - luminosity) * scale);
        }
        self.map_rgb(|c| c.clamp(0.0, 1.0))
    }

    #[inline(always)]
    fn with_saturation(self, saturation: f32) -> Self {
        let channels = self.to_rgb_array();
        let mut order = [0, 1, 2];
        if channels[order[0]] > channels[order[1]] {
            order.swap(0, 1);
        }
        if channels[order[1]] > channels[order[2]] {
            order.swap(1, 2);
        }
        if channels[order[0]] > channels[order[1]] {
            order.swap(0, 1);
        }
        let [minimum, middle, maximum] = order;
        let span = channels[maximum] - channels[minimum];
        let mut output = [0.0; 3];
        if span > 0.0 {
            output[middle] = (channels[middle] - channels[minimum]) * saturation / span;
            output[maximum] = saturation;
        }
        Self::new(output[0], output[1], output[2], self.a)
    }
}

#[inline(always)]
fn blend_channel(source: f32, destination: f32, mode: LayerBlendMode) -> f32 {
    use LayerBlendMode::*;
    match mode {
        PassThrough | Normal | Dissolve => source,
        Darken => source.min(destination),
        Multiply => source * destination,
        ColorBurn => color_burn(source, destination),
        LinearBurn => (source + destination - 1.0).max(0.0),
        Lighten => source.max(destination),
        Screen => source + destination - source * destination,
        ColorDodge => color_dodge(source, destination),
        Add => (source + destination).min(1.0),
        Overlay => hard_light(destination, source),
        SoftLight if source <= 0.5 => {
            destination - (1.0 - 2.0 * source) * destination * (1.0 - destination)
        }
        SoftLight => {
            let curve = if destination <= 0.25 {
                ((16.0 * destination - 12.0) * destination + 4.0) * destination
            } else {
                destination.sqrt()
            };
            destination + (2.0 * source - 1.0) * (curve - destination)
        }
        HardLight => hard_light(source, destination),
        VividLight => vivid_light(source, destination),
        LinearLight => (destination + 2.0 * source - 1.0).clamp(0.0, 1.0),
        PinLight if source <= 0.5 => destination.min(source * 2.0),
        PinLight => destination.max(2.0 * source - 1.0),
        HardMix => (vivid_light(source, destination) >= 0.5) as u8 as f32,
        Difference => (destination - source).abs(),
        Exclusion => destination + source - 2.0 * destination * source,
        Subtract => (destination - source).max(0.0),
        Divide => {
            if source <= 0.0 {
                1.0
            } else {
                (destination / source).min(1.0)
            }
        }
        Reflect => {
            if source >= 1.0 {
                1.0
            } else {
                (destination * destination / (1.0 - source)).min(1.0)
            }
        }
        DarkerColor | LighterColor | Hue | Saturation | Color | Luminosity => unreachable!(),
    }
}

#[inline(always)]
fn color_burn(source: f32, destination: f32) -> f32 {
    if source <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - destination) / source).min(1.0)
    }
}

#[inline(always)]
fn color_dodge(source: f32, destination: f32) -> f32 {
    if source >= 1.0 {
        1.0
    } else {
        (destination / (1.0 - source)).min(1.0)
    }
}

#[inline(always)]
fn vivid_light(source: f32, destination: f32) -> f32 {
    if source <= 0.5 {
        color_burn(source * 2.0, destination)
    } else {
        color_dodge((source - 0.5) * 2.0, destination)
    }
}

#[inline(always)]
fn hard_light(source: f32, destination: f32) -> f32 {
    if source <= 0.5 {
        2.0 * source * destination
    } else {
        1.0 - 2.0 * (1.0 - source) * (1.0 - destination)
    }
}
