use crate::{ButtonState, Palette, ResolvedTheme, Style, Theme};
use panko::Color;

#[derive(Clone, Copy)]
pub struct CheckMotion {
    pub selection: f32,
    pub press: f32,
    pub hover: f32,
}

/// Sizes are logical diameters. The containing row owns focus and hit testing.
#[derive(Clone, Copy)]
pub struct CheckStyle {
    pub size: f32,
    pub radius: f32,
    pub fill: Color,
    pub border: Color,
    pub border_width: f32,
    pub mark: Color,
    pub mark_size: f32,
    pub state_layer_size: Option<f32>,
}

impl CheckStyle {
    pub fn from_palette(
        colors: Palette,
        radio: bool,
        state: ButtonState,
        motion: CheckMotion,
    ) -> Self {
        let CheckMotion {
            selection,
            press,
            hover,
        } = motion;
        // libadwaita _checks.scss transitions the inset shadow and fill.
        // The asset (bullet.svg or check.svg) changes immediately.
        let alpha = if state.disabled { 0.5 } else { 1. };
        let selected = colors
            .primary
            .lerp(colors.on_primary, 0.1 * hover * (1. - press))
            .lerp(colors.shade.with_alpha(1.), 0.2 * press);
        Self {
            size: 20.,
            radius: if radio { 10. } else { 6. },
            fill: colors
                .foreground
                .alpha_multiply(0.25 * press)
                .lerp(selected, selection)
                .alpha_multiply(alpha),
            border: colors
                .foreground
                .alpha_multiply(alpha * (0.15 + 0.05 * hover) * (1. - selection) * (1. - press)),
            border_width: 2.,
            mark: colors.on_primary.alpha_multiply(alpha),
            state_layer_size: None,
            mark_size: if !state.selected {
                0.
            } else if radio {
                6.
            } else {
                14.
            },
        }
    }

    pub(crate) fn resolve(
        theme: &ResolvedTheme,
        radio: bool,
        state: ButtonState,
        motion: CheckMotion,
    ) -> Self {
        let colors = theme.palette();
        if theme.style == Style::Adwaita {
            return Self::from_palette(colors, radio, state, motion);
        }
        let CheckMotion {
            selection,
            press,
            hover,
        } = motion;
        if let Some(roles) = theme.material {
            let disabled = roles.on_surface.alpha_multiply(0.38);
            let off = if state.disabled {
                disabled
            } else if state.focused {
                roles.on_surface
            } else {
                roles
                    .on_surface_variant
                    .lerp(roles.on_surface, press.max(hover))
            };
            let on = if state.disabled {
                disabled
            } else {
                colors.primary
            };
            let ink = off.lerp(on, selection);
            if radio {
                let (size, border_width, mark_size) =
                    crate::math::radio_geometry(state.selected, selection);
                return Self {
                    size,
                    radius: size * 0.5,
                    border_width,
                    mark_size,
                    fill: Color::TRANSPARENT,
                    border: ink,
                    mark: ink,
                    state_layer_size: Some(40.),
                };
            }
            return Self {
                size: 18.,
                radius: 2.,
                fill: on.alpha_multiply(selection),
                // The filled box has no outline. Stacking two translucent
                // disabled layers would leave a dark rim.
                border: ink.alpha_multiply(1. - selection),
                border_width: 2.,
                mark: if state.disabled {
                    roles.surface
                } else {
                    roles.on_primary
                }
                .alpha_multiply(selection),
                mark_size: 18.,
                state_layer_size: Some(40.),
            };
        }

        let size = 16.;
        let alpha = if state.disabled { 0.4 } else { 1. };
        let fg = colors.foreground;
        let off = fg.alpha_multiply(if colors.dark { 0.15 } else { 0.06 });
        let fill = off
            .lerp(colors.primary, selection)
            .lerp(fg, (0.04 * hover + 0.08 * press) * (1. - selection));
        Self {
            size,
            radius: if radio { size * 0.5 } else { 4. },
            fill: fill.alpha_multiply(alpha),
            border: fg.alpha_multiply(alpha * 0.18 * (1. - selection)),
            border_width: 1.,
            mark: Color::<f32>::WHITE.alpha_multiply(alpha * if radio { 1. } else { selection }),
            mark_size: if radio { 6. * selection } else { size - 4. },
            state_layer_size: None,
        }
    }
}
