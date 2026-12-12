//! Presentation policies for client decorations, sheets and alerts.
use crate::{ButtonColor, ButtonStyle, ButtonVariant, Palette, Radius, Style};
use ika_fonts::typography::FontWeight;
use panko::{Color, Vec2};

#[derive(Clone, Copy)]
pub enum CaptionStyle {
    Symbolic(Radius),
    Windows,
    TrafficLights,
}

#[derive(Clone, Copy)]
pub struct HeaderStyle {
    pub height: f32,
    pub caption: CaptionStyle,
    pub glass_actions: bool,
    pub button_size: Vec2,
    pub gap: f32,
    pub inset: f32,
}

#[derive(Clone, Copy)]
pub enum DismissPlacement {
    Header {
        size: f32,
        radius: Radius,
        style: ButtonStyle,
    },
    LeadingClose,
    Footer,
}

#[derive(Clone, Copy)]
pub struct SheetFooter {
    pub height: f32,
    pub inset: f32,
    pub size: Vec2,
    pub radius: Radius,
}

#[derive(Clone, Copy)]
pub struct SheetStyle {
    pub navigation: crate::Timing,
    pub header_height: f32,
    pub dismiss: DismissPlacement,
    /// Place paired actions at opposite ends of the header or together in the footer.
    pub actions_in_header: bool,
    /// Optional height cap for a scrollable form with paired actions.
    pub form_max_height: Option<f32>,
    pub footer: SheetFooter,
    pub margin: f32,
    pub sidebar_search: Option<f32>,
    pub grouped_sidebar: bool,
    pub detail_opacity: f32,
    pub row_height: f32,
    pub search_button_size: f32,
    pub search_radius: Radius,
    pub undershoot: bool,
    pub drag_backdrop: bool,
}

impl Style {
    pub fn header_style(self) -> HeaderStyle {
        let (caption, button_size, gap, inset) = match self {
            Self::Adwaita => (
                CaptionStyle::Symbolic(Radius::Full),
                Vec2::splat(24.),
                3.,
                10.,
            ),
            Self::MaterialExpressive => (
                CaptionStyle::Symbolic(Radius::Full),
                Vec2::splat(30.),
                6.,
                10.,
            ),
            Self::Fluent => (CaptionStyle::Windows, Vec2::new(46., 48.), 0., 0.),
            Self::LiquidGlass => (CaptionStyle::TrafficLights, Vec2::splat(24.), 0., 12.),
        };
        HeaderStyle {
            height: 48.,
            caption,
            glass_actions: self == Self::LiquidGlass,
            button_size,
            gap,
            inset,
        }
    }

    pub fn sheet_style(self) -> SheetStyle {
        let dismiss = match self {
            Self::LiquidGlass => DismissPlacement::Footer,
            Self::Fluent => DismissPlacement::Header {
                size: 32.,
                radius: Radius::Fixed(4.),
                style: ButtonStyle::TEXT,
            },
            Self::MaterialExpressive | Self::Adwaita => DismissPlacement::Header {
                size: self.header_style().button_size.x,
                radius: Radius::Full,
                style: ButtonStyle::SURFACE,
            },
        };
        SheetStyle {
            navigation: match self {
                Style::Adwaita => crate::math::NAVIGATION,
                Style::LiquidGlass => crate::math::SHEET,
                Style::MaterialExpressive => crate::math::FAST_SPATIAL,
                Style::Fluent => crate::ModalStyle::default().motion,
            },
            header_height: if self == Self::MaterialExpressive {
                48.
            } else {
                46.
            },
            dismiss,
            actions_in_header: self == Self::Adwaita,
            form_max_height: (self != Self::Adwaita).then_some(620.),
            footer: if self == Self::LiquidGlass {
                SheetFooter {
                    height: 64.,
                    inset: 20.,
                    size: Vec2::new(64., 24.),
                    radius: Radius::Full,
                }
            } else {
                SheetFooter {
                    height: 64.,
                    inset: 16.,
                    size: Vec2::new(80., 34.),
                    radius: Radius::Style,
                }
            },
            margin: if self == Self::LiquidGlass { 32. } else { 18. },
            sidebar_search: match self {
                Self::LiquidGlass => Some(28.),
                Self::MaterialExpressive => Some(52.),
                _ => None,
            },
            grouped_sidebar: self == Self::MaterialExpressive,
            detail_opacity: if self == Self::LiquidGlass { 0.90 } else { 0. },
            row_height: if self == Self::LiquidGlass { 38. } else { 52. },
            search_button_size: 34.,
            search_radius: if self == Self::Adwaita {
                Radius::Fixed(9.)
            } else {
                Radius::Style
            },
            undershoot: self == Self::Adwaita,
            drag_backdrop: self == Self::Adwaita,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Responses {
    Equal,
    Trailing,
    Stacked,
}

#[derive(Clone, Copy)]
pub struct AlertStyle {
    pub width: [f32; 2],
    pub radius: f32,
    pub inset: f32,
    pub top: f32,
    pub centered: bool,
    pub icon: f32,
    pub title_size: f32,
    pub title_weight: FontWeight,
    pub title_gap: f32,
    pub body_size: f32,
    pub line_height: f32,
    pub response_inset: f32,
    pub response_height: f32,
    pub response_gap: f32,
    pub response_padding: f32,
    pub response_radius: Radius,
    pub responses: Responses,
    pub normal: ButtonStyle,
    pub suggested: ButtonStyle,
    pub surface: Color,
    pub footer: Option<Color>,
    pub body_color: Color,
}

impl AlertStyle {
    pub fn new(style: Style, palette: Palette, short: bool) -> Self {
        // AdwAlertDialog measure_child and widgets/_message-dialog.scss.
        let mut alert = Self {
            width: [300., if short { 600. } else { 372. }],
            radius: 18.,
            inset: if short { 18. } else { 24. },
            top: if short { 24. } else { 32. },
            centered: true,
            icon: 0.,
            title_size: if short { 17.3 } else { 20. },
            title_weight: if short {
                FontWeight::Bold
            } else {
                FontWeight::ExtraBold
            },
            title_gap: if short { 6. } else { 10. },
            body_size: 11. * 4. / 3.,
            line_height: 19.,
            response_inset: if short { 18. } else { 21. },
            response_height: if short { 40. } else { 44. },
            response_gap: 12.,
            response_padding: if short { 16. } else { 20. },
            response_radius: Radius::Fixed(12.),
            responses: Responses::Equal,
            normal: ButtonStyle::SURFACE,
            suggested: ButtonStyle::PRIMARY,
            surface: palette.dialog,
            footer: None,
            body_color: palette.on_dialog,
        };
        match style {
            Style::Adwaita => {}
            Style::Fluent => {
                // WinUI ContentDialog_themeresources.xaml
                alert.width = [320., 548.];
                alert.radius = 8.;
                alert.centered = false;
                alert.title_weight = FontWeight::Semibold;
                alert.title_size = 20.;
                alert.title_gap = 12.;
                alert.body_size = 14.;
                alert.line_height = 20.;
                alert.top = 24.;
                alert.response_inset = 48.;
                alert.response_height = 32.;
                alert.response_gap = 8.;
                alert.response_radius = Radius::Fixed(4.);
                alert.surface = palette.panel;
                alert.footer = Some(palette.background);
            }
            Style::MaterialExpressive => {
                alert.width = [280., 560.];
                alert.radius = 28.;
                alert.centered = false;
                alert.title_weight = FontWeight::Normal;
                alert.title_size = 24.;
                alert.title_gap = 16.;
                alert.body_size = 14.;
                alert.line_height = 20.;
                alert.top = 24.;
                alert.responses = Responses::Trailing;
                alert.response_inset = 24.;
                alert.response_height = 40.;
                alert.response_padding = 12.;
                alert.response_gap = 8.;
                alert.response_radius = Radius::Full;
                alert.normal = ButtonStyle {
                    variant: ButtonVariant::Text,
                    color: ButtonColor::Primary,
                };
                alert.suggested = alert.normal;
            }
            Style::LiquidGlass => {
                alert.width = [260., 320.];
                alert.icon = if short { 0. } else { 64. };
                alert.radius = 24.;
                alert.top = 20.;
                alert.title_size = 15.;
                alert.title_weight = FontWeight::Semibold;
                alert.title_gap = 6.;
                alert.body_size = 13.;
                alert.line_height = 17.;
                alert.responses = Responses::Stacked;
                alert.response_inset = 18.;
                alert.response_height = 30.;
                alert.response_gap = 8.;
                alert.response_radius = Radius::Full;
            }
        }
        alert
    }
}
