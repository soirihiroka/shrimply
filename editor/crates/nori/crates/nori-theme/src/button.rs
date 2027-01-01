use super::{ButtonAppearance, Palette};
use panko::Color;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Text,
    Contained,
    /// A standalone toolbar action such as play or export.
    Action,
    /// A segment of a connected toggle button group.
    Connected,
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

/// A theme resolves the complete chrome before the control is animated.
#[derive(Clone, Copy)]
pub struct ButtonVisual {
    pub appearance: ButtonAppearance,
    pub radius: Radius,
    pub foreground: Color,
    pub raised: bool,
    pub surface: ButtonSurface,
    pub surface_opacity: f32,
    pub focus: Option<Color>,
}

#[derive(Clone, Copy)]
pub enum ButtonSurface {
    Fill(Color),
    Bordered {
        fill: Color,
        border: Color,
        width: f32,
    },
    Glass(crate::GlassStyle),
}

pub(crate) fn themed_button(
    input: ButtonInput,
    colors: Palette,
    appearance: ButtonAppearance,
) -> ButtonVisual {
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
    let fill = if contained || tonal || (raised && colors.bordered_surfaces) {
        background
    } else {
        Color::TRANSPARENT
    };
    ButtonVisual {
        appearance,
        radius: input.radius,
        foreground: foreground.alpha_multiply(opacity),
        raised,
        surface: ButtonSurface::Fill(fill),
        surface_opacity: opacity,
        focus: input.state.focused.then_some(colors.primary),
    }
}
