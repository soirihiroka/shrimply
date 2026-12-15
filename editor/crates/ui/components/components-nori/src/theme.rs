//! Shrimply preference overrides and legacy custom canvas colors.
use nori_theme::ambient as shared;
pub use nori_theme::{ResolvedTheme as Theme, Style};
use panko::{Color, parse_css_color};
use std::sync::LazyLock;

pub fn activate(style: Style, dark: bool) -> Theme {
    activate_with(style, dark, ThemeColors::environment())
}

pub fn activate_with(style: Style, dark: bool, options: ThemeColors) -> Theme {
    let mut tokens = style.tokens_with_material(dark, options.accent, options.material);
    let override_color = (style != Style::MaterialExpressive)
        .then_some(options.accent)
        .flatten()
        .map(|color| {
            let primary = Color::from(color);
            // Perceptual OKLab lightness keeps standard Adwaita/Apple accents
            // (blue, teal, green, red, orange, pink, purple, slate) on white
            // text/marks, switching to black only for genuinely bright accents.
            let lightness = Color::from_srgba(primary.to_array()).to_oklab().l;
            let foreground = if lightness < 0.75 {
                Color::WHITE
            } else {
                Color::BLACK
            };
            (primary, foreground)
        });
    if let Some(palette) = &mut tokens.palette
        && let Some((primary, foreground)) = override_color
    {
        palette.accent_bg = primary;
        palette.accent_fg = foreground;
    }
    shared::set_dark(dark);
    shared::set_platform_palette(tokens.palette);
    shared::set_accent(override_color);
    nori::button::set_appearance(tokens.button);
    Theme::from_tokens(style, tokens, shared::current()).with_glass_settings(options.glass)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct ThemeColors {
    pub accent: Option<Color<u8>>,
    pub material: Option<[panko::perceptual::material::Expressive; 2]>,
    pub glass: nori_theme::GlassSettings,
}

impl ThemeColors {
    pub fn environment() -> Self {
        static ENV: LazyLock<ThemeColors> = LazyLock::new(|| ThemeColors {
            accent: environment_color("SHRIMPLY_NORI_PRIMARY"),
            material: None,
            glass: nori_theme::GlassSettings::default(),
        });
        *ENV
    }
}

fn environment_color(name: &str) -> Option<Color<u8>> {
    let value = std::env::var(name).ok()?;
    let color = parse_css_color(&value).filter(|color| color.a == 255);
    if color.is_none() {
        eprintln!("Ignoring {name}: expected an opaque CSS color");
    }
    color
}
