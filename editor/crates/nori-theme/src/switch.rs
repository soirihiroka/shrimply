use crate::{ButtonState, Palette, Timing};
use panko::{Color, Vec2};
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct SwitchStyle {
    pub track: Color,
    pub state_layer: Color,
    pub thumb: Color,
    pub focus: Color,
    pub shadow: Option<SwitchShadow>,
    pub thumb_size: f32,
    pub padding: f32,
    pub travel: f32,
    pub outline: Option<Color>,
    pub glass: bool,
    pub icon: Option<Color>,
    pub press_motion: Option<Timing>,
    pub motion: Timing,
}

#[derive(Clone, Copy)]
pub struct SwitchShadow {
    pub color: Color,
    pub offset: f32,
    pub sigma: f32,
}

impl SwitchStyle {
    pub fn size(self) -> Vec2 {
        Vec2::new(self.thumb_size + self.travel, self.thumb_size) + Vec2::splat(self.padding * 2.0)
    }

    pub fn from_palette(colors: Palette, state: ButtonState) -> Self {
        let (track, thumb) = if state.selected {
            (colors.primary, colors.on_primary)
        } else {
            (colors.border, colors.on_surface)
        };
        Self {
            track,
            state_layer: Color::TRANSPARENT,
            thumb,
            focus: colors.primary,
            shadow: None,
            thumb_size: 20.0,
            padding: 3.0,
            travel: 20.,
            outline: None,
            glass: false,
            icon: None,
            press_motion: None,
            motion: Timing {
                duration: Duration::from_millis(100),
                easing: panko_interpolation::ease_out_cubic,
            },
        }
    }
}
