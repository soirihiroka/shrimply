//! Resolve Shrimply preferences into a Nori theme.
use crate::canvas::{Painter, Rect};
pub use nori_theme::{ResolvedTheme as Theme, Style};
use panko::{Color, parse_css_color};
use std::sync::LazyLock;

pub fn draw_selection_rect(painter: &Painter, bounds: Rect, accent: Color) {
    painter.rect_bordered(
        bounds,
        0.,
        accent.alpha_multiply(0.18),
        accent.alpha_multiply(0.78),
    );
}

pub fn activate(style: Style, dark: bool) -> Theme {
    activate_with(style, dark, ThemeColors::environment())
}

pub fn activate_with(style: Style, dark: bool, options: ThemeColors) -> Theme {
    let tokens = style.tokens_with_material(dark, options.accent, options.material);
    Theme::from_tokens(style, dark, tokens).with_glass_settings(options.glass)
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
