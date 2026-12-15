//! Presentation policies for client decorations, sheets and alerts.
use crate::{ButtonColor, ButtonStyle, ButtonVariant, Palette, Radius, Style};
use ika_fonts::typography::FontWeight;
use panko::{Color, Vec2};

#[derive(Clone, Copy)]
pub enum CaptionStyle {
    Symbolic(Radius),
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

// Material 3 DialogTokens.ContainerShape = CornerExtraLarge.
pub(super) const MATERIAL_DIALOG_RADIUS: f32 = 28.;

#[derive(Clone, Copy)]
pub struct SheetButton {
    pub size: f32,
    pub radius: Radius,
    pub style: ButtonStyle,
}

#[derive(Clone, Copy)]
pub enum DismissPlacement {
    Header(SheetButton),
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
    pub back: SheetButton,
    /// Place paired actions at opposite ends of the header or together in the footer.
    pub actions_in_header: bool,
    /// Optional height cap for a scrollable form with paired actions.
    pub form_max_height: Option<f32>,
    pub footer: SheetFooter,
    pub margin: f32,
    pub sidebar_search: Option<f32>,
    pub grouped_sidebar: bool,
    /// Use the dialog headline and text dismiss action for sheets.
    pub dialog_chrome: bool,
    pub detail_opacity: f32,
    pub row_height: f32,
    pub two_line_height: f32,
    pub control_height: f32,
    pub search_radius: Radius,
    pub undershoot: bool,
    pub drag_backdrop: bool,
}

impl Style {
    pub fn header_style(self) -> HeaderStyle {
        self.spec().header
    }

    pub fn sheet_style(self) -> SheetStyle {
        self.spec().sheet
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Responses {
    Equal,
    Trailing,
    Stacked,
    /// One or two actions share a row, additional choices stack vertically.
    Paired,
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
    pub destructive: ButtonStyle,
    pub glass: Option<crate::GlassStyle>,
    pub surface: Color,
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
            destructive: ButtonStyle::ERROR,
            glass: None,
            surface: palette.dialog,
            body_color: palette.on_dialog,
        };
        match style {
            Style::Adwaita => {}
            Style::MaterialExpressive => {
                alert.width = [280., 560.];
                alert.radius = palette.dialog_radius;
                alert.centered = false;
                alert.title_weight = FontWeight::Normal;
                let sheet = style.sheet_style();
                alert.title_size = if crate::MATERIAL_DESKTOP { 20. } else { 24. };
                alert.title_gap = 16.;
                alert.body_size = 14.;
                alert.line_height = 20.;
                alert.top = sheet.footer.inset;
                alert.inset = alert.inset.min(alert.top);
                alert.responses = Responses::Trailing;
                alert.response_inset = sheet.footer.inset;
                alert.response_height = sheet.control_height;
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
                alert.width = [260., 260.];
                alert.radius = 26.;
                alert.inset = 16.;
                alert.top = 20.;
                alert.title_size = 13.;
                alert.title_weight = FontWeight::Bold;
                alert.title_gap = 10.;
                alert.body_size = 13.;
                alert.line_height = 16.;
                alert.responses = Responses::Paired;
                alert.response_inset = 16.;
                alert.response_height = 28.;
                alert.response_gap = 8.;
                alert.response_padding = 12.;
                alert.destructive = ButtonStyle {
                    color: ButtonColor::Error,
                    ..ButtonStyle::SURFACE
                };
                alert.surface = crate::rgb(if palette.dark { 0x151515 } else { 0xfefefe });
                alert.body_color = palette.foreground;
                alert.response_radius = Radius::Full;
            }
        }
        alert
    }
}
