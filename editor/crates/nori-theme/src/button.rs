use super::{ButtonAppearance, Palette};
use panko::Color;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Text,
    Contained,
    /// A standalone toolbar action such as play or export.
    Action,
    /// A selectable tool in a palette.
    Tool,
    /// Navigation controls in a sheet header.
    Navigation,
    /// Let the active theme choose its neutral button surface.
    Surface,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonColor {
    #[default]
    Neutral,
    Primary,
    Error,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonStyle {
    pub variant: ButtonVariant,
    pub color: ButtonColor,
}

impl ButtonStyle {
    pub const TEXT: Self = Self {
        variant: ButtonVariant::Text,
        color: ButtonColor::Neutral,
    };
    pub const ACTION: Self = Self {
        variant: ButtonVariant::Action,
        ..Self::TEXT
    };
    pub const ACTION_PRIMARY: Self = Self {
        variant: ButtonVariant::Action,
        color: ButtonColor::Primary,
    };
    pub const ACTION_ERROR: Self = Self {
        variant: ButtonVariant::Action,
        color: ButtonColor::Error,
    };
    pub const TOOL: Self = Self {
        variant: ButtonVariant::Tool,
        ..Self::TEXT
    };
    pub const NAVIGATION: Self = Self {
        variant: ButtonVariant::Navigation,
        ..Self::TEXT
    };
    pub const SURFACE: Self = Self {
        variant: ButtonVariant::Surface,
        color: ButtonColor::Neutral,
    };
    pub const PRIMARY: Self = Self {
        variant: ButtonVariant::Contained,
        color: ButtonColor::Primary,
    };
    pub const ERROR: Self = Self {
        variant: ButtonVariant::Contained,
        color: ButtonColor::Error,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Radius {
    #[default]
    Style,
    Fixed(f32),
    Full,
}

#[derive(Clone, Copy, Default)]
pub struct ButtonState {
    pub hovered: bool,
    pub pressed: bool,
    pub selected: bool,
    pub focused: bool,
    pub disabled: bool,
}

#[derive(Clone, Copy)]
pub struct ButtonInput {
    pub style: ButtonStyle,
    pub state: ButtonState,
    pub radius: Radius,
}

/// Renderer operations available to a theme while drawing the button chrome.
pub trait ButtonPainter {
    /// Establish the geometry, content color, and motion before adding layers.
    fn geometry(
        &mut self,
        appearance: ButtonAppearance,
        radius: Radius,
        foreground: Color,
        raised: bool,
    );
    fn fill(&mut self, color: Color);
    fn glass(&mut self, style: crate::GlassStyle, shadow: f32);
    fn state_layer(&mut self);
    fn outline(&mut self, color: Color, width: f32);
}

pub(crate) fn themed_button(
    painter: &mut dyn ButtonPainter,
    input: ButtonInput,
    colors: Palette,
    appearance: ButtonAppearance,
) {
    let ButtonStyle { variant, color } = input.style;
    let raised = variant == ButtonVariant::Surface;
    let tonal = colors.tonal_surface && (raised || input.state.selected);
    let contained = variant == ButtonVariant::Contained
        || (variant == ButtonVariant::Action && color != ButtonColor::Neutral);
    let (background, foreground) = match color {
        ButtonColor::Primary if contained => (colors.primary, colors.on_primary),
        ButtonColor::Primary => (colors.surface, colors.primary),
        ButtonColor::Error if contained => (colors.error, colors.on_error),
        ButtonColor::Error => (colors.surface, colors.error),
        _ if tonal || contained => (colors.surface, colors.on_surface),
        _ => (colors.surface, colors.foreground),
    };
    let opacity = if input.state.disabled { 0.5 } else { 1.0 };
    painter.geometry(
        appearance,
        input.radius,
        foreground.alpha_multiply(opacity),
        raised,
    );
    if contained || tonal || (raised && colors.bordered_surfaces) {
        painter.fill(background.alpha_multiply(opacity));
    }
    painter.state_layer();
    if input.state.focused {
        painter.outline(colors.primary, 2.0);
    }
}
