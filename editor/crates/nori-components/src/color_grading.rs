//! Interactive color grading controls combining DaVinci Resolve's regular 4-wheel layout
//! and white-balance eyedropper with Final Cut Pro's velvety radial color wheels and curved
//! circular saturation/brightness sliders, adapted natively to every Nori theme
//! (`LiquidGlass`, `Adwaita`, and `MaterialExpressive`).

use crate::{
    Button, ButtonStyle, EditableLabel, Frame, GlassHandle, Icon, Label, Readout, Role, Style,
    Theme, ToggleGroup,
    canvas::{Affine2, FontId, Rect, Stroke, TextAnchor, Vec2, ika_rect, vec2},
    layout::form_row,
    math::{
        centered_to_fraction, clamp_unit_disc, fraction_to_centered, hbar, is_empty,
        kelvin_tint_gains, lerp, rgb_to_wheel, wheel_puck_color, wheel_to_rgb,
        white_balance_from_srgb,
    },
    scale::{Scale, ScaleHandle, glass_thumb_size, paint_thumb, slider_style_motion},
};
use nori_theme::ThumbDetail;
use panko::Color;
use std::{
    hash::Hash,
    time::{Duration, Instant},
};

const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(360);
const FINE_DRAG_SCALE: f32 = 0.2;
const WHEEL_TRAVEL_RATIO: f32 = 0.88;
const ARC_HALF_SPAN: f32 = 0.80;
const EPSILON: f32 = 1e-4;

const HUE_STOPS: [(f32, Color); 7] = [
    (0.0, Color::new(1.0, 0.16, 0.16, 1.0)),
    (1.0 / 6.0, Color::new(1.0, 0.92, 0.16, 1.0)),
    (2.0 / 6.0, Color::new(0.16, 0.92, 0.24, 1.0)),
    (3.0 / 6.0, Color::new(0.16, 0.90, 0.96, 1.0)),
    (4.0 / 6.0, Color::new(0.24, 0.36, 1.0, 1.0)),
    (5.0 / 6.0, Color::new(0.94, 0.20, 0.94, 1.0)),
    (1.0, Color::new(1.0, 0.16, 0.16, 1.0)),
];

const KELVIN_STOPS: [(f32, Color); 3] = [
    (0.0, Color::new(0.24, 0.56, 1.0, 1.0)),
    (0.5, Color::new(0.90, 0.92, 0.94, 1.0)),
    (1.0, Color::new(1.0, 0.64, 0.20, 1.0)),
];

const TINT_STOPS: [(f32, Color); 3] = [
    (0.0, Color::new(0.20, 0.80, 0.38, 1.0)),
    (0.5, Color::new(0.88, 0.88, 0.90, 1.0)),
    (1.0, Color::new(0.90, 0.24, 0.78, 1.0)),
];

const LUMA_STOPS: [(f32, Color); 2] = [
    (0.0, Color::new(0.08, 0.08, 0.09, 1.0)),
    (1.0, Color::new(0.93, 0.93, 0.94, 1.0)),
];

fn composite_over(fg: Color, bg: Color) -> Color {
    bg.lerp(fg.with_alpha(1.0), fg.a.clamp(0.0, 1.0))
        .with_alpha(1.0)
}

fn card_surface_color(theme: &impl Theme) -> Color {
    let colors = theme.palette();
    let base = colors.background.with_alpha(1.0);
    let fill = theme.row_group_style().fill;
    if fill.a > 0.0 {
        composite_over(fill, base)
    } else {
        composite_over(colors.list_surface, base)
    }
}

/// Which grading workspace tab is active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GradingTab {
    #[default]
    Wheels,
    Light,
    Color,
    Qualifier,
}

impl GradingTab {
    pub const ALL: [Self; 4] = [Self::Wheels, Self::Light, Self::Color, Self::Qualifier];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Wheels => "Wheels",
            Self::Light => "Light",
            Self::Color => "Color",
            Self::Qualifier => "Qualifier",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Wheels => "draw-circle-symbolic",
            Self::Light => "display-brightness-symbolic",
            Self::Color => "preferences-color-symbolic",
            Self::Qualifier => "filter-symbolic",
        }
    }
}

/// Primary 4-way color grading wheels in DaVinci Resolve order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GradingWheel {
    #[default]
    Lift,
    Gamma,
    Gain,
    Offset,
}

impl GradingWheel {
    pub const ALL: [Self; 4] = [Self::Lift, Self::Gamma, Self::Gain, Self::Offset];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Lift => "Lift",
            Self::Gamma => "Gamma",
            Self::Gain => "Gain",
            Self::Offset => "Offset",
        }
    }

    /// `(min, neutral, max, chroma_scale)` for this wheel's RGB channels.
    pub const fn spec(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Lift => (-1.0, 0.0, 1.0, 0.45),
            Self::Gamma => (0.1, 1.0, 4.0, 0.55),
            Self::Gain => (0.0, 1.0, 4.0, 0.75),
            Self::Offset => (-1.0, 0.0, 1.0, 0.45),
        }
    }
}

/// Scalar color grading parameters matching Shrimply's `ColorGradingModifier`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GradingParam {
    Kelvin,
    Tint,
    Exposure,
    Contrast,
    Midpoint,
    Highlights,
    Shadows,
    HighlightRecovery,
    Saturation,
    Vibrance,
    HueShift,
    Mix,
    HueCenter,
    HueRange,
    LumaMin,
    LumaMax,
}

impl GradingParam {
    const LIGHT_WB: [Self; 2] = [Self::Kelvin, Self::Tint];
    const LIGHT_TONE: [Self; 6] = [
        Self::Exposure,
        Self::Contrast,
        Self::Midpoint,
        Self::Highlights,
        Self::Shadows,
        Self::HighlightRecovery,
    ];
    const COLOR_ALL: [Self; 4] = [Self::Saturation, Self::Vibrance, Self::HueShift, Self::Mix];
    const QUALIFIER_HUE: [Self; 2] = [Self::HueCenter, Self::HueRange];
    const QUALIFIER_MIX: [Self; 1] = [Self::Mix];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Kelvin => "Temperature",
            Self::Tint => "Tint",
            Self::Exposure => "Exposure",
            Self::Contrast => "Contrast",
            Self::Midpoint => "Midpoint",
            Self::Highlights => "Highlights",
            Self::Shadows => "Shadows",
            Self::HighlightRecovery => "Highlight recovery",
            Self::Saturation => "Saturation",
            Self::Vibrance => "Vibrance",
            Self::HueShift => "Hue shift",
            Self::Mix => "Grade mix",
            Self::HueCenter => "Hue center",
            Self::HueRange => "Hue width",
            Self::LumaMin => "Minimum luma",
            Self::LumaMax => "Maximum luma",
        }
    }

    /// `(min, default, max, center_neutral_at_half)`.
    pub const fn range(self) -> (f32, f32, f32, bool) {
        match self {
            Self::Kelvin => (2000.0, 5600.0, 15000.0, true),
            Self::Tint => (-100.0, 0.0, 100.0, true),
            Self::Exposure => (-10.0, 0.0, 10.0, true),
            Self::Contrast => (0.0, 1.0, 2.0, true),
            Self::Midpoint => (0.05, 0.5, 0.95, true),
            Self::Highlights => (-1.0, 0.0, 1.0, true),
            Self::Shadows => (-1.0, 0.0, 1.0, true),
            Self::HighlightRecovery => (0.0, 0.0, 1.0, false),
            Self::Saturation => (0.0, 1.0, 2.0, true),
            Self::Vibrance => (-1.0, 0.0, 1.0, true),
            Self::HueShift => (-180.0, 0.0, 180.0, true),
            Self::Mix => (0.0, 1.0, 1.0, false),
            Self::HueCenter => (0.0, 0.0, 360.0, false),
            Self::HueRange => (0.0, 360.0, 360.0, false),
            Self::LumaMin => (0.0, 0.0, 1.0, false),
            Self::LumaMax => (0.0, 1.0, 1.0, false),
        }
    }

    /// Visual color/luminance parameters use native [`Scale`] sliders with gradient tracks;
    /// numeric scalars use Shrimply's scrubbable [`EditableLabel`] number input.
    pub const fn is_slider(self) -> bool {
        matches!(
            self,
            Self::Kelvin
                | Self::Tint
                | Self::HueShift
                | Self::HueCenter
                | Self::LumaMin
                | Self::LumaMax
        )
    }

    pub const fn gradient_stops(self) -> Option<&'static [(f32, Color)]> {
        match self {
            Self::Kelvin => Some(&KELVIN_STOPS),
            Self::Tint => Some(&TINT_STOPS),
            Self::HueShift | Self::HueCenter => Some(&HUE_STOPS),
            Self::LumaMin | Self::LumaMax => Some(&LUMA_STOPS),
            _ => None,
        }
    }

    pub const fn unit(self) -> &'static str {
        match self {
            Self::Kelvin => "K",
            Self::Exposure => "EV",
            Self::HighlightRecovery | Self::Mix | Self::LumaMin | Self::LumaMax => "%",
            Self::HueShift | Self::HueCenter | Self::HueRange => "°",
            _ => "",
        }
    }

    pub fn format_number(self, value: f32) -> String {
        match self {
            Self::Kelvin => format!("{value:.0}"),
            Self::Tint => format!("{value:+.1}"),
            Self::Exposure | Self::Highlights | Self::Shadows | Self::Vibrance => {
                format!("{value:+.2}")
            }
            Self::Contrast | Self::Midpoint | Self::Saturation => format!("{value:.2}"),
            Self::HighlightRecovery | Self::Mix | Self::LumaMin | Self::LumaMax => {
                format!("{:.0}", value * 100.0)
            }
            Self::HueShift => format!("{value:+.0}"),
            Self::HueCenter | Self::HueRange => format!("{value:.0}"),
        }
    }

    pub fn format(self, value: f32) -> String {
        let num = self.format_number(value);
        match self.unit() {
            "" => num,
            "°" | "%" => format!("{num}{}", self.unit()),
            unit => format!("{num} {unit}"),
        }
    }
}

/// Complete grading state edited by [`ColorGradingState`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorGradingValues {
    pub lift: [f32; 3],
    pub gamma: [f32; 3],
    pub gain: [f32; 3],
    pub offset: [f32; 3],
    /// Per-range saturation arcs (Lift, Gamma, Gain; Offset uses `saturation`).
    pub lift_saturation: f32,
    pub gamma_saturation: f32,
    pub gain_saturation: f32,
    pub kelvin: f32,
    pub tint: f32,
    pub exposure: f32,
    pub highlight_recovery: f32,
    pub contrast: f32,
    pub midpoint: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub saturation: f32,
    pub vibrance: f32,
    pub hue_shift: f32,
    pub mix: f32,
    pub hue_center: f32,
    pub hue_range: f32,
    pub luma_min: f32,
    pub luma_max: f32,
}

impl Default for ColorGradingValues {
    fn default() -> Self {
        Self {
            lift: [0.0; 3],
            gamma: [1.0; 3],
            gain: [1.0; 3],
            offset: [0.0; 3],
            lift_saturation: 1.0,
            gamma_saturation: 1.0,
            gain_saturation: 1.0,
            kelvin: 5600.0,
            tint: 0.0,
            exposure: 0.0,
            highlight_recovery: 0.0,
            contrast: 1.0,
            midpoint: 0.5,
            highlights: 0.0,
            shadows: 0.0,
            saturation: 1.0,
            vibrance: 0.0,
            hue_shift: 0.0,
            mix: 1.0,
            hue_center: 0.0,
            hue_range: 360.0,
            luma_min: 0.0,
            luma_max: 1.0,
        }
    }
}

impl ColorGradingValues {
    pub fn wheel_rgb(&self, wheel: GradingWheel) -> [f32; 3] {
        match wheel {
            GradingWheel::Lift => self.lift,
            GradingWheel::Gamma => self.gamma,
            GradingWheel::Gain => self.gain,
            GradingWheel::Offset => self.offset,
        }
    }

    pub fn set_wheel_rgb(&mut self, wheel: GradingWheel, rgb: [f32; 3]) {
        let (min, _, max, _) = wheel.spec();
        let clamped = rgb.map(|c| c.clamp(min, max));
        match wheel {
            GradingWheel::Lift => self.lift = clamped,
            GradingWheel::Gamma => self.gamma = clamped,
            GradingWheel::Gain => self.gain = clamped,
            GradingWheel::Offset => self.offset = clamped,
        }
    }

    pub fn wheel_saturation(&self, wheel: GradingWheel) -> f32 {
        match wheel {
            GradingWheel::Offset => self.saturation,
            GradingWheel::Lift => self.lift_saturation,
            GradingWheel::Gamma => self.gamma_saturation,
            GradingWheel::Gain => self.gain_saturation,
        }
    }

    pub fn set_wheel_saturation(&mut self, wheel: GradingWheel, sat: f32) {
        let sat = sat.clamp(0.0, 2.0);
        match wheel {
            GradingWheel::Offset => self.saturation = sat,
            GradingWheel::Lift => self.lift_saturation = sat,
            GradingWheel::Gamma => self.gamma_saturation = sat,
            GradingWheel::Gain => self.gain_saturation = sat,
        }
    }

    pub fn wheel_saturation_fraction(&self, wheel: GradingWheel) -> f32 {
        centered_to_fraction(self.wheel_saturation(wheel), 0.0, 1.0, 2.0)
    }

    pub fn set_wheel_saturation_fraction(&mut self, wheel: GradingWheel, fraction: f32) {
        self.set_wheel_saturation(wheel, fraction_to_centered(fraction, 0.0, 1.0, 2.0));
    }

    pub fn wheel_point_and_master(&self, wheel: GradingWheel) -> (Vec2, f32) {
        let (_, _, _, scale) = wheel.spec();
        rgb_to_wheel(self.wheel_rgb(wheel), scale)
    }

    pub fn set_wheel_point(&mut self, wheel: GradingWheel, point: Vec2) {
        let (min, _, max, scale) = wheel.spec();
        let (_, master) = self.wheel_point_and_master(wheel);
        self.set_wheel_rgb(wheel, wheel_to_rgb(point, master, scale, min, max));
    }

    pub fn wheel_master_fraction(&self, wheel: GradingWheel) -> f32 {
        let (min, neutral, max, _) = wheel.spec();
        let (_, master) = self.wheel_point_and_master(wheel);
        centered_to_fraction(master, min, neutral, max)
    }

    pub fn set_wheel_master_fraction(&mut self, wheel: GradingWheel, fraction: f32) {
        let (min, neutral, max, scale) = wheel.spec();
        let (point, _) = self.wheel_point_and_master(wheel);
        let master = fraction_to_centered(fraction, min, neutral, max);
        self.set_wheel_rgb(wheel, wheel_to_rgb(point, master, scale, min, max));
    }

    fn arc_fraction(&self, wheel: GradingWheel, saturation: bool) -> f32 {
        if saturation {
            self.wheel_saturation_fraction(wheel)
        } else {
            self.wheel_master_fraction(wheel)
        }
    }

    fn set_arc_fraction(&mut self, wheel: GradingWheel, saturation: bool, fraction: f32) {
        if saturation {
            self.set_wheel_saturation_fraction(wheel, fraction);
        } else {
            self.set_wheel_master_fraction(wheel, fraction);
        }
    }

    pub fn reset_wheel(&mut self, wheel: GradingWheel) {
        let (_, neutral, _, _) = wheel.spec();
        self.set_wheel_rgb(wheel, [neutral; 3]);
        self.set_wheel_saturation(wheel, 1.0);
    }

    pub fn reset_wheel_chroma(&mut self, wheel: GradingWheel) {
        self.set_wheel_point(wheel, Vec2::ZERO);
    }

    pub fn reset_wheel_master(&mut self, wheel: GradingWheel) {
        self.set_wheel_master_fraction(wheel, 0.5);
    }

    pub fn wheel_is_neutral(&self, wheel: GradingWheel) -> bool {
        let (_, neutral, _, _) = wheel.spec();
        self.wheel_rgb(wheel)
            .iter()
            .all(|&c| (c - neutral).abs() < EPSILON)
            && (self.wheel_saturation(wheel) - 1.0).abs() < EPSILON
    }

    /// Relative RGB gains for this grade's `(kelvin, tint)` white balance.
    pub fn wb_gains(&self) -> [f32; 3] {
        kelvin_tint_gains(self.kelvin, self.tint)
    }

    /// Neutralize a sampled sRGB white-reference pixel by updating `kelvin` and `tint`.
    pub fn apply_white_balance_sample(&mut self, srgb: [f32; 3]) {
        let (kelvin, tint) = white_balance_from_srgb(srgb);
        self.kelvin = kelvin;
        self.tint = tint;
    }

    pub fn param(&self, param: GradingParam) -> f32 {
        match param {
            GradingParam::Kelvin => self.kelvin,
            GradingParam::Tint => self.tint,
            GradingParam::Exposure => self.exposure,
            GradingParam::Contrast => self.contrast,
            GradingParam::Midpoint => self.midpoint,
            GradingParam::Highlights => self.highlights,
            GradingParam::Shadows => self.shadows,
            GradingParam::HighlightRecovery => self.highlight_recovery,
            GradingParam::Saturation => self.saturation,
            GradingParam::Vibrance => self.vibrance,
            GradingParam::HueShift => self.hue_shift,
            GradingParam::Mix => self.mix,
            GradingParam::HueCenter => self.hue_center,
            GradingParam::HueRange => self.hue_range,
            GradingParam::LumaMin => self.luma_min,
            GradingParam::LumaMax => self.luma_max,
        }
    }

    pub fn set_param(&mut self, param: GradingParam, value: f32) {
        let (min, _, max, _) = param.range();
        let v = value.clamp(min, max);
        match param {
            GradingParam::Kelvin => self.kelvin = v,
            GradingParam::Tint => self.tint = v,
            GradingParam::Exposure => self.exposure = v,
            GradingParam::Contrast => self.contrast = v,
            GradingParam::Midpoint => self.midpoint = v,
            GradingParam::Highlights => self.highlights = v,
            GradingParam::Shadows => self.shadows = v,
            GradingParam::HighlightRecovery => self.highlight_recovery = v,
            GradingParam::Saturation => self.saturation = v,
            GradingParam::Vibrance => self.vibrance = v,
            GradingParam::HueShift => self.hue_shift = v,
            GradingParam::Mix => self.mix = v,
            GradingParam::HueCenter => self.hue_center = v,
            GradingParam::HueRange => self.hue_range = v,
            GradingParam::LumaMin => self.luma_min = v.min(self.luma_max),
            GradingParam::LumaMax => self.luma_max = v.max(self.luma_min),
        }
    }

    pub fn param_fraction(&self, param: GradingParam) -> f32 {
        let (min, default, max, centered) = param.range();
        let v = self.param(param);
        if centered {
            centered_to_fraction(v, min, default, max)
        } else {
            ((v - min) / (max - min).max(f32::EPSILON)).clamp(0., 1.)
        }
    }

    pub fn set_param_fraction(&mut self, param: GradingParam, fraction: f32) {
        let (min, default, max, centered) = param.range();
        let value = if centered {
            fraction_to_centered(fraction, min, default, max)
        } else {
            lerp(min, max, fraction.clamp(0., 1.))
        };
        self.set_param(param, value);
    }

    pub fn param_is_neutral(&self, param: GradingParam) -> bool {
        let (_, default, _, _) = param.range();
        (self.param(param) - default).abs() < EPSILON
    }

    pub fn reset_param(&mut self, param: GradingParam) {
        let (_, default, _, _) = param.range();
        self.set_param(param, default);
    }

    pub fn tab_is_neutral(&self, tab: GradingTab) -> bool {
        match tab {
            GradingTab::Wheels => GradingWheel::ALL.iter().all(|&w| self.wheel_is_neutral(w)),
            GradingTab::Light => GradingParam::LIGHT_WB
                .iter()
                .chain(&GradingParam::LIGHT_TONE)
                .all(|&p| self.param_is_neutral(p)),
            GradingTab::Color => GradingParam::COLOR_ALL
                .iter()
                .all(|&p| self.param_is_neutral(p)),
            GradingTab::Qualifier => [
                GradingParam::HueCenter,
                GradingParam::HueRange,
                GradingParam::LumaMin,
                GradingParam::LumaMax,
            ]
            .iter()
            .all(|&p| self.param_is_neutral(p)),
        }
    }

    pub fn is_neutral(&self) -> bool {
        GradingTab::ALL.iter().all(|&t| self.tab_is_neutral(t))
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// Pack all 31 grading floats in canonical inspector-core component order.
    pub fn to_array(&self) -> [f32; 31] {
        [
            self.lift[0],
            self.lift[1],
            self.lift[2],
            self.gamma[0],
            self.gamma[1],
            self.gamma[2],
            self.gain[0],
            self.gain[1],
            self.gain[2],
            self.offset[0],
            self.offset[1],
            self.offset[2],
            self.lift_saturation,
            self.gamma_saturation,
            self.gain_saturation,
            self.kelvin,
            self.tint,
            self.exposure,
            self.highlight_recovery,
            self.contrast,
            self.midpoint,
            self.highlights,
            self.shadows,
            self.saturation,
            self.vibrance,
            self.hue_shift,
            self.mix,
            self.hue_center,
            self.hue_range,
            self.luma_min,
            self.luma_max,
        ]
    }

    /// Unpack 31 grading floats from canonical inspector-core component order.
    pub fn from_array(v: [f32; 31]) -> Self {
        Self {
            lift: [v[0], v[1], v[2]],
            gamma: [v[3], v[4], v[5]],
            gain: [v[6], v[7], v[8]],
            offset: [v[9], v[10], v[11]],
            lift_saturation: v[12],
            gamma_saturation: v[13],
            gain_saturation: v[14],
            kelvin: v[15],
            tint: v[16],
            exposure: v[17],
            highlight_recovery: v[18],
            contrast: v[19],
            midpoint: v[20],
            highlights: v[21],
            shadows: v[22],
            saturation: v[23],
            vibrance: v[24],
            hue_shift: v[25],
            mix: v[26],
            hue_center: v[27],
            hue_range: v[28],
            luma_min: v[29],
            luma_max: v[30],
        }
    }
}

/// Interactive actions emitted by [`ColorGradingState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GradingAction {
    Tab(GradingTab),
    FocusWheel(GradingWheel),
    Wheel(GradingWheel),
    WheelSat(GradingWheel),
    WheelMaster(GradingWheel),
    ResetWheel(GradingWheel),
    Param(GradingParam),
    ResetParam(GradingParam),
    ResetLumaRange,
    ToggleWhiteBalancePicker,
    ToggleBypass,
    ResetAll,
}

#[derive(Clone, Copy)]
enum ActiveDrag {
    Wheel {
        wheel: GradingWheel,
        anchor_pointer: Vec2,
        anchor_point: Vec2,
        fine: bool,
    },
    Arc {
        wheel: GradingWheel,
        saturation: bool,
        anchor_y: f32,
        anchor_val: f32,
        fine: bool,
    },
    Number {
        param: GradingParam,
        anchor_x: f32,
        anchor_val: f32,
        fine: bool,
    },
}

#[derive(Clone, Copy)]
struct WheelHitGeometry {
    center: Vec2,
    disc_radius: f32,
    arc_inner_radius: f32,
    arc_mid_radius: f32,
    outer_radius: f32,
    arc_angle_pad: f32,
}

/// Stateful controller & view for the Color Grading component.
#[derive(Default)]
pub struct ColorGradingState {
    pub tab: GradingTab,
    pub active_wheel: GradingWheel,
    pub bypassed: bool,
    /// When true, the host lets the user click a neutral area on the preview canvas
    /// and passes its sampled sRGB color to `ColorGradingValues::apply_white_balance_sample`.
    pub picking_white_balance: bool,
    wheel_geom: [Option<WheelHitGeometry>; 4],
    active_drag: Option<ActiveDrag>,
    suppress_drag: bool,
    last_press: Option<(GradingAction, Instant)>,
}

const ROW_GAP: f32 = 8.0;
const TOOLBAR_GAP: f32 = 10.0;
const SECTION_HEADER_H: f32 = 18.0;
const SECTION_HEADER_GAP: f32 = 6.0;
const SECTION_STRIDE: f32 = SECTION_HEADER_H + SECTION_HEADER_GAP;
const WHEEL_HEADER_H: f32 = 22.0;
const WHEEL_HEADER_GAP: f32 = 6.0;
const WHEEL_READOUT_H: f32 = 22.0;

#[derive(Clone, Copy)]
enum WheelLayout {
    Grid { cols: usize, disc_r: f32 },
    Single { disc_r: f32 },
}

impl ColorGradingState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn control_height(theme: &impl Theme) -> f32 {
        theme.sheet_style().control_height.clamp(32.0, 40.0)
    }

    fn slider_row_height(theme: &impl Theme) -> f32 {
        let style = theme.scale_style(0.0, 0.0);
        let scale_h = style.size.y.max(style.thickness).max(24.0) + 6.0;
        (20.0 + scale_h).max(48.0)
    }

    fn param_row_height(theme: &impl Theme, param: GradingParam) -> f32 {
        if param.is_slider() {
            Self::slider_row_height(theme)
        } else {
            Self::control_height(theme)
        }
    }

    fn params_extent(theme: &impl Theme, params: &[GradingParam]) -> f32 {
        let total: f32 = params
            .iter()
            .map(|&p| Self::param_row_height(theme, p))
            .sum();
        total + ROW_GAP * params.len().saturating_sub(1) as f32
    }

    /// `(arc_mid_offset, outer_offset)` beyond `disc_r` derived from the active theme's real `ScaleStyle`.
    fn arc_offsets(theme: &impl Theme) -> (f32, f32) {
        let style = theme.scale_style(0.0, 0.0);
        let cross = match style.detail {
            ThumbDetail::Glass(g) => g.expanded.y,
            ThumbDetail::Gap { .. } | ThumbDetail::Plain => style.size.y.max(style.thickness),
        };
        let half = (cross * 0.5).max(10.0);
        let gap = 5.0;
        let mid = gap + half;
        let outer = mid + half;
        (mid, outer)
    }

    fn wheel_layout(theme: &impl Theme, inner_width: f32) -> WheelLayout {
        let (_, outer_off) = Self::arc_offsets(theme);
        let pad_both = outer_off * 2.0;
        if inner_width >= 600.0 {
            let slot_w = (inner_width - 3.0 * 10.0) / 4.0;
            let disc_r = ((slot_w - pad_both) * 0.5).clamp(38.0, 62.0);
            WheelLayout::Grid { cols: 4, disc_r }
        } else if inner_width >= 260.0 {
            let slot_w = (inner_width - 12.0) * 0.5;
            let disc_r = ((slot_w - pad_both) * 0.5).clamp(40.0, 70.0);
            WheelLayout::Grid { cols: 2, disc_r }
        } else {
            let disc_r = ((inner_width - pad_both) * 0.5).clamp(40.0, 70.0);
            WheelLayout::Single { disc_r }
        }
    }

    fn wheel_half_height(theme: &impl Theme, disc_r: f32) -> f32 {
        let (mid_off, outer_off) = Self::arc_offsets(theme);
        let arc_y = (disc_r + mid_off) * ARC_HALF_SPAN.sin() + (outer_off - mid_off);
        disc_r.max(arc_y)
    }

    fn wheel_unit_height(theme: &impl Theme, disc_r: f32) -> f32 {
        WHEEL_HEADER_H
            + WHEEL_HEADER_GAP
            + Self::wheel_half_height(theme, disc_r) * 2.0
            + WHEEL_READOUT_H
    }

    /// Measure the exact logical height of the modifier-card body at `width`.
    pub fn height(&self, theme: &impl Theme, width: f32) -> f32 {
        let header_h = Self::control_height(theme);
        let inner_w = width.max(160.0);
        let body_h = match self.tab {
            GradingTab::Wheels => match Self::wheel_layout(theme, inner_w) {
                WheelLayout::Grid { cols, disc_r } => {
                    let rows = 4 / cols;
                    let unit_h = Self::wheel_unit_height(theme, disc_r);
                    unit_h * rows as f32 + 12.0 * (rows - 1) as f32
                }
                WheelLayout::Single { disc_r } => {
                    header_h + 12.0 + Self::wheel_unit_height(theme, disc_r)
                }
            },
            GradingTab::Light => {
                SECTION_STRIDE
                    + Self::params_extent(theme, &GradingParam::LIGHT_WB)
                    + 12.0
                    + SECTION_STRIDE
                    + Self::params_extent(theme, &GradingParam::LIGHT_TONE)
            }
            GradingTab::Color => Self::params_extent(theme, &GradingParam::COLOR_ALL),
            GradingTab::Qualifier => {
                SECTION_STRIDE
                    + Self::params_extent(theme, &GradingParam::QUALIFIER_HUE)
                    + 12.0
                    + SECTION_STRIDE
                    + Self::slider_row_height(theme)
                    + ROW_GAP
                    + Self::params_extent(theme, &GradingParam::QUALIFIER_MIX)
            }
        };
        header_h + TOOLBAR_GAP + body_h + ROW_GAP
    }

    /// Handle discrete button/tab activations. Returns `true` if `values` changed.
    pub fn activate(&mut self, values: &mut ColorGradingValues, action: GradingAction) -> bool {
        match action {
            GradingAction::Tab(tab) => {
                self.tab = tab;
                false
            }
            GradingAction::FocusWheel(wheel) => {
                self.active_wheel = wheel;
                false
            }
            GradingAction::ResetWheel(wheel) => {
                let changed = !values.wheel_is_neutral(wheel);
                values.reset_wheel(wheel);
                changed
            }
            GradingAction::ResetParam(param) => {
                let changed = !values.param_is_neutral(param);
                values.reset_param(param);
                changed
            }
            GradingAction::ResetLumaRange => {
                let changed = !values.param_is_neutral(GradingParam::LumaMin)
                    || !values.param_is_neutral(GradingParam::LumaMax);
                values.reset_param(GradingParam::LumaMin);
                values.reset_param(GradingParam::LumaMax);
                changed
            }
            GradingAction::ToggleWhiteBalancePicker => {
                self.picking_white_balance = !self.picking_white_balance;
                false
            }
            GradingAction::ToggleBypass => {
                self.bypassed = !self.bypassed;
                false
            }
            GradingAction::ResetAll => {
                let changed = !values.is_neutral();
                values.reset_all();
                self.picking_white_balance = false;
                changed
            }
            _ => false,
        }
    }

    fn pointer_in_wheel_disc(&self, wheel: GradingWheel, point: Vec2) -> bool {
        self.wheel_geom[wheel.index()]
            .is_some_and(|geom| (point - geom.center).length() <= geom.disc_radius)
    }

    fn pointer_in_wheel_arc(&self, wheel: GradingWheel, saturation: bool, point: Vec2) -> bool {
        let Some(geom) = self.wheel_geom[wheel.index()] else {
            return false;
        };
        let delta = point - geom.center;
        let side = if saturation { -1.0 } else { 1.0 };
        if delta.x * side <= 0.0 {
            return false;
        }
        let r = delta.length();
        let angle = (-delta.y).atan2(side * delta.x);
        r >= geom.arc_inner_radius
            && r <= geom.outer_radius + 8.0
            && angle.abs() <= ARC_HALF_SPAN + geom.arc_angle_pad
    }

    /// Resolve exact radial/angular target so clicks in the gap or empty corners between the
    /// circular disc and flanking arcs never select or move the wrong control.
    fn resolve_wheel_action(&self, action: GradingAction, point: Vec2) -> Option<GradingAction> {
        let wheel = match action {
            GradingAction::Wheel(w)
            | GradingAction::WheelSat(w)
            | GradingAction::WheelMaster(w) => w,
            _ => return Some(action),
        };
        if self.pointer_in_wheel_disc(wheel, point) {
            return Some(GradingAction::Wheel(wheel));
        }
        if self.pointer_in_wheel_arc(wheel, true, point) {
            return Some(GradingAction::WheelSat(wheel));
        }
        if self.pointer_in_wheel_arc(wheel, false, point) {
            return Some(GradingAction::WheelMaster(wheel));
        }
        None
    }

    /// Handle pointer press on a captured grading action.
    ///
    /// Returns `true` when the press was consumed and the host should NOT fall through
    /// to `Controls::drag_slider`.
    pub fn press(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        point: Vec2,
        shift: bool,
    ) -> bool {
        if self.bypassed && self.is_resettable(action) {
            return true;
        }
        let Some(resolved) = self.resolve_wheel_action(action, point) else {
            self.active_drag = None;
            return true;
        };

        let now = Instant::now();
        let double_click = self.last_press.is_some_and(|(prev, at)| {
            prev == resolved && now.saturating_duration_since(at) <= DOUBLE_CLICK_WINDOW
        });
        self.last_press = if double_click {
            None
        } else {
            Some((resolved, now))
        };
        self.suppress_drag = false;

        if double_click && self.is_resettable(resolved) {
            self.active_drag = None;
            self.suppress_drag = true;
            self.reset_focused(values, resolved);
            return true;
        }

        match resolved {
            GradingAction::Wheel(wheel) => {
                if let Some(geom) = self.wheel_geom[wheel.index()] {
                    self.begin_wheel_drag(values, wheel, geom, point, shift);
                }
                true
            }
            GradingAction::WheelSat(wheel) => {
                self.begin_arc_drag(values, wheel, true, point, shift);
                true
            }
            GradingAction::WheelMaster(wheel) => {
                self.begin_arc_drag(values, wheel, false, point, shift);
                true
            }
            GradingAction::Param(param) if !param.is_slider() => {
                self.active_drag = Some(ActiveDrag::Number {
                    param,
                    anchor_x: point.x,
                    anchor_val: values.param(param),
                    fine: shift,
                });
                true
            }
            _ => false,
        }
    }

    fn begin_wheel_drag(
        &mut self,
        values: &mut ColorGradingValues,
        wheel: GradingWheel,
        geom: WheelHitGeometry,
        point: Vec2,
        shift: bool,
    ) {
        let (current, _) = values.wheel_point_and_master(wheel);
        let travel_r = (geom.disc_radius * WHEEL_TRAVEL_RATIO).max(1.0);
        if shift {
            self.active_drag = Some(ActiveDrag::Wheel {
                wheel,
                anchor_pointer: point,
                anchor_point: current,
                fine: true,
            });
        } else {
            let next = clamp_unit_disc((point - geom.center) / travel_r);
            self.active_drag = Some(ActiveDrag::Wheel {
                wheel,
                anchor_pointer: point,
                anchor_point: next,
                fine: false,
            });
            values.set_wheel_point(wheel, next);
        }
    }

    fn begin_arc_drag(
        &mut self,
        values: &mut ColorGradingValues,
        wheel: GradingWheel,
        saturation: bool,
        point: Vec2,
        shift: bool,
    ) {
        let current = values.arc_fraction(wheel, saturation);
        if shift {
            self.active_drag = Some(ActiveDrag::Arc {
                wheel,
                saturation,
                anchor_y: point.y,
                anchor_val: current,
                fine: true,
            });
        } else {
            let next = self.arc_fraction_at(wheel, point.y).unwrap_or(current);
            self.active_drag = Some(ActiveDrag::Arc {
                wheel,
                saturation,
                anchor_y: point.y,
                anchor_val: next,
                fine: false,
            });
            values.set_arc_fraction(wheel, saturation, next);
        }
    }

    fn arc_fraction_at(&self, wheel: GradingWheel, y: f32) -> Option<f32> {
        let geom = self.wheel_geom[wheel.index()]?;
        let sin_a = ((geom.center.y - y) / geom.arc_mid_radius.max(1.0))
            .clamp(-ARC_HALF_SPAN.sin(), ARC_HALF_SPAN.sin());
        // Exact inverse of the rendered angular mapping along `arc_mid_radius`.
        let angle = sin_a.asin();
        Some(((angle + ARC_HALF_SPAN) / (2.0 * ARC_HALF_SPAN)).clamp(0.0, 1.0))
    }

    /// Handle pointer motion while a grading control is captured.
    pub fn drag(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        point: Vec2,
        shift: bool,
    ) -> bool {
        if self.suppress_drag || self.bypassed {
            return true;
        }
        match &mut self.active_drag {
            Some(ActiveDrag::Wheel {
                wheel,
                anchor_pointer,
                anchor_point,
                fine,
            }) => {
                let w = *wheel;
                let Some(geom) = self.wheel_geom[w.index()] else {
                    return true;
                };
                if (point - *anchor_pointer).length() > 3.0 {
                    self.last_press = None;
                }
                let travel_r = (geom.disc_radius * WHEEL_TRAVEL_RATIO).max(1.0);
                if *fine != shift {
                    let (current, _) = values.wheel_point_and_master(w);
                    *anchor_pointer = point;
                    *anchor_point = current;
                    *fine = shift;
                }
                let scale = if *fine { FINE_DRAG_SCALE } else { 1.0 };
                let next =
                    clamp_unit_disc(*anchor_point + (point - *anchor_pointer) / travel_r * scale);
                values.set_wheel_point(w, next);
                true
            }
            Some(ActiveDrag::Arc {
                wheel,
                saturation,
                anchor_y,
                anchor_val,
                fine,
            }) => {
                let (w, sat) = (*wheel, *saturation);
                let Some(geom) = self.wheel_geom[w.index()] else {
                    return true;
                };
                if (point.y - *anchor_y).abs() > 3.0 {
                    self.last_press = None;
                }
                let span_h = (2.0 * geom.arc_mid_radius * ARC_HALF_SPAN.sin()).max(1.0);
                if *fine != shift {
                    *anchor_val = values.arc_fraction(w, sat);
                    *anchor_y = point.y;
                    *fine = shift;
                }
                let scale = if *fine { FINE_DRAG_SCALE } else { 1.0 };
                let next = (*anchor_val + (*anchor_y - point.y) / span_h * scale).clamp(0.0, 1.0);
                values.set_arc_fraction(w, sat, next);
                true
            }
            Some(ActiveDrag::Number {
                param,
                anchor_x,
                anchor_val,
                fine,
            }) => {
                let p = *param;
                if (point.x - *anchor_x).abs() > 3.0 {
                    self.last_press = None;
                }
                let (min, _, max, _) = p.range();
                if *fine != shift {
                    *anchor_val = values.param(p);
                    *anchor_x = point.x;
                    *fine = shift;
                }
                let scale = if *fine { FINE_DRAG_SCALE } else { 1.0 };
                let delta = ((point.x - *anchor_x) / 180.0) * (max - min) * scale;
                values.set_param(p, *anchor_val + delta);
                true
            }
            None => matches!(
                action,
                GradingAction::Wheel(_)
                    | GradingAction::WheelSat(_)
                    | GradingAction::WheelMaster(_)
            ),
        }
    }

    pub fn release(&mut self) {
        self.active_drag = None;
        self.suppress_drag = false;
    }

    /// Apply a normalized `[0, 1]` slider fraction from Nori's native `Scale` sliders.
    pub fn apply_slider(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        fraction: f32,
    ) -> bool {
        if self.suppress_drag || self.bypassed {
            return false;
        }
        if let GradingAction::Param(param) = action {
            values.set_param_fraction(param, fraction.clamp(0.0, 1.0));
            true
        } else {
            false
        }
    }

    /// Keyboard arrow nudge for focused wheels, curved arcs, and sliders (`dx`, `dy` in `-1..=1`).
    pub fn arrow_key(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        dx: f32,
        dy: f32,
        shift: bool,
    ) -> bool {
        if self.bypassed {
            return false;
        }
        let step = if shift { 0.01 } else { 0.04 };
        match action {
            GradingAction::Wheel(wheel) if dx != 0.0 || dy != 0.0 => {
                let (pt, _) = values.wheel_point_and_master(wheel);
                let next = clamp_unit_disc(pt + vec2(dx, dy) * step);
                values.set_wheel_point(wheel, next);
                true
            }
            GradingAction::WheelSat(wheel) if dy != 0.0 => {
                let f = values.wheel_saturation_fraction(wheel);
                values.set_wheel_saturation_fraction(wheel, (f - dy * step).clamp(0.0, 1.0));
                true
            }
            GradingAction::WheelMaster(wheel) if dy != 0.0 => {
                let f = values.wheel_master_fraction(wheel);
                values.set_wheel_master_fraction(wheel, (f - dy * step).clamp(0.0, 1.0));
                true
            }
            GradingAction::Param(GradingParam::HueCenter) if dx != 0.0 => {
                let delta = dx * if shift { 1.0 } else { 5.0 };
                values.hue_center = (values.hue_center + delta).rem_euclid(360.0);
                true
            }
            GradingAction::Param(param) if dx != 0.0 || (!param.is_slider() && dy != 0.0) => {
                let dir = if dx != 0.0 { dx } else { -dy };
                let f = values.param_fraction(param);
                values.set_param_fraction(param, (f + dir * step).clamp(0.0, 1.0));
                true
            }
            _ => false,
        }
    }

    fn is_resettable(&self, action: GradingAction) -> bool {
        matches!(
            action,
            GradingAction::Wheel(_)
                | GradingAction::WheelSat(_)
                | GradingAction::WheelMaster(_)
                | GradingAction::Param(_)
        )
    }

    /// Reset a focused or double-clicked grading control to its neutral value.
    pub fn reset_focused(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
    ) -> bool {
        match action {
            GradingAction::Wheel(wheel) => {
                let prev = values.wheel_rgb(wheel);
                values.reset_wheel_chroma(wheel);
                values.wheel_rgb(wheel) != prev
            }
            GradingAction::WheelSat(wheel) => {
                let prev = values.wheel_saturation(wheel);
                values.set_wheel_saturation(wheel, 1.0);
                (values.wheel_saturation(wheel) - prev).abs() > EPSILON
            }
            GradingAction::WheelMaster(wheel) => {
                let prev = values.wheel_rgb(wheel);
                values.reset_wheel_master(wheel);
                values.wheel_rgb(wheel) != prev
            }
            GradingAction::Param(param) => {
                let changed = !values.param_is_neutral(param);
                values.reset_param(param);
                changed
            }
            _ => false,
        }
    }

    /// Paint the Color Grading body inside an `Expander` modifier card (or any panel).
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        values: &ColorGradingValues,
        action: impl Fn(GradingAction) -> A,
    ) {
        if is_empty(bounds) {
            return;
        }
        let header_h = Self::control_height(&ui.theme);
        self.draw_toolbar(ui, hbar(bounds, bounds.top(), header_h), &action);
        let body = Rect::from_min_max(
            vec2(bounds.left(), bounds.top() + header_h + TOOLBAR_GAP),
            vec2(
                bounds.right(),
                (bounds.bottom() - ROW_GAP).max(bounds.top()),
            ),
        );
        match self.tab {
            GradingTab::Wheels => self.draw_wheels(ui, body, values, &action),
            GradingTab::Light => self.draw_light(ui, body, values, &action),
            GradingTab::Color => self.draw_color(ui, body, values, &action),
            GradingTab::Qualifier => self.draw_qualifier(ui, body, values, &action),
        }
    }

    fn draw_toolbar<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        rect: Rect,
        action: &impl Fn(GradingAction) -> A,
    ) {
        ui.draw(
            ToggleGroup::new(
                GradingTab::ALL.into_iter().map(|tab| {
                    (
                        Button::new(tab.title(), action(GradingAction::Tab(tab))),
                        Icon::new(tab.icon()),
                    )
                }),
                self.tab.index(),
            )
            .tabs(),
            rect,
        );
    }

    fn draw_wheels<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        match Self::wheel_layout(&ui.theme, area.width()) {
            WheelLayout::Grid { cols, disc_r } => {
                let gap = if cols == 4 { 10.0 } else { 12.0 };
                let slot_w = (area.width() - gap * (cols - 1) as f32) / cols as f32;
                let unit_h = Self::wheel_unit_height(&ui.theme, disc_r);
                for (i, wheel) in GradingWheel::ALL.into_iter().enumerate() {
                    let col = (i % cols) as f32;
                    let row = (i / cols) as f32;
                    let cx = area.left() + col * (slot_w + gap) + slot_w * 0.5;
                    let top = area.top() + row * (unit_h + 12.0);
                    self.draw_wheel_unit(ui, cx, top, slot_w, disc_r, wheel, values, action);
                }
            }
            WheelLayout::Single { disc_r } => {
                let header_h = Self::control_height(&ui.theme);
                let selector = hbar(area, area.top(), header_h);
                ui.draw(
                    ToggleGroup::new(
                        GradingWheel::ALL.into_iter().map(|wheel| {
                            (
                                Button::new(
                                    wheel.label(),
                                    action(GradingAction::FocusWheel(wheel)),
                                ),
                                Icon::new("draw-circle-symbolic"),
                            )
                        }),
                        self.active_wheel.index(),
                    )
                    .tabs(),
                    selector,
                );
                self.draw_wheel_unit(
                    ui,
                    area.center().x,
                    selector.bottom() + 12.0,
                    area.width(),
                    disc_r,
                    self.active_wheel,
                    values,
                    action,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_wheel_unit<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        cx: f32,
        top: f32,
        slot_w: f32,
        disc_r: f32,
        wheel: GradingWheel,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let colors = ui.colors();
        let style = ui.theme.toast_style();
        let (mid_off, outer_off) = Self::arc_offsets(&ui.theme);
        let arc_mid_r = disc_r + mid_off;
        let outer_r = disc_r + outer_off;
        let half_h = Self::wheel_half_height(&ui.theme, disc_r);
        let center = vec2(cx, top + WHEEL_HEADER_H + WHEEL_HEADER_GAP + half_h);
        let full_square = Rect::from_center_size(center, Vec2::splat(outer_r * 2.0));
        let disc_rect = Rect::from_center_size(center, Vec2::splat(disc_r * 2.0));

        // Store exact surface-space geometry for radial disc + circular arc hit testing.
        let surface_disc = ui.surface_bounds(disc_rect);
        let surface_full = ui.surface_bounds(full_square);
        let surface_disc_r = surface_disc.width() * 0.5;
        let surface_outer_r = surface_full.width() * 0.5;
        let scale_ratio = if disc_r > 0.0 {
            surface_disc_r / disc_r
        } else {
            1.0
        };
        let thumb_half = outer_off - mid_off;
        let arc_inner_r = (arc_mid_r - thumb_half).max(disc_r + 2.0);
        let arc_angle_pad = (thumb_half / arc_mid_r.max(1.0) + 0.06).max(0.16);
        self.wheel_geom[wheel.index()] = Some(WheelHitGeometry {
            center: surface_disc.center(),
            disc_radius: surface_disc_r,
            arc_inner_radius: arc_inner_r * scale_ratio,
            arc_mid_radius: arc_mid_r * scale_ratio,
            outer_radius: surface_outer_r,
            arc_angle_pad,
        });

        // Header row cleanly above the wheel: centered label + non-overlapping per-wheel Reset button!
        let header_w = (outer_r * 2.0).min(slot_w);
        let header_rect = Rect::from_xywh(cx - header_w * 0.5, top, header_w, WHEEL_HEADER_H);
        let modified = !values.wheel_is_neutral(wheel);
        let muted = colors.foreground.alpha_multiply(colors.dim_opacity);
        ui.painter.text(
            header_rect.center(),
            TextAnchor::Center,
            wheel.label(),
            FontId::supporting().semibold(),
            if modified { colors.foreground } else { muted },
        );
        let reset_rect = Rect::from_xywh(
            header_rect.right() - WHEEL_HEADER_H,
            header_rect.top(),
            WHEEL_HEADER_H,
            WHEEL_HEADER_H,
        );
        let reset_label = format!("Reset {}", wheel.label());
        ui.draw(
            Button::new(&reset_label, action(GradingAction::ResetWheel(wheel)))
                .style(ButtonStyle::TEXT)
                .disabled(self.bypassed || !modified)
                .child(Icon::new("edit-undo-symbolic").size(13.0)),
            reset_rect,
        );

        let bypassed = self.bypassed;
        let sat_frac = values.wheel_saturation_fraction(wheel);
        let master_frac = values.wheel_master_fraction(wheel);

        // 1. Center 2D Color Wheel Disc (registered first so flanking circular arcs sit cleanly on top)
        let (point, _) = values.wheel_point_and_master(wheel);
        let wheel_action = action(GradingAction::Wheel(wheel));
        let wheel_name = wheel.label();
        let wheel_dragging =
            matches!(self.active_drag, Some(ActiveDrag::Wheel { wheel: w, .. }) if w == wheel);
        let wheel_in_disc = ui
            .pointer
            .position
            .is_some_and(|p| self.pointer_in_wheel_disc(wheel, p));
        ui.interactive_control(
            (wheel_action, wheel_name, Role::Slider),
            disc_rect,
            false,
            bypassed,
            8.0,
            |ui, raw_state| {
                let state = nori_theme::ButtonState {
                    hovered: !bypassed && (wheel_dragging || (raw_state.hovered && wheel_in_disc)),
                    pressed: !bypassed && wheel_dragging,
                    ..raw_state
                };
                let scale_style = ui
                    .theme
                    .scale_style(f32::from(state.hovered), f32::from(state.pressed));
                let card_bg = card_surface_color(&ui.theme);
                let neutral_bg = if colors.dark {
                    card_bg.lerp(Color::BLACK, 0.16)
                } else {
                    card_bg
                };
                let rim = if state.focused {
                    scale_style.focus
                } else {
                    Color::TRANSPARENT
                };

                ui.painter.canvas().material(
                    ika_rect(disc_rect),
                    None,
                    ika::gpu::scene::materials::ColorWheel {
                        surface: neutral_bg,
                        dark: colors.dark,
                        border: rim,
                        hovered: f32::from(state.hovered),
                        pressed: f32::from(state.pressed),
                        disabled: bypassed,
                    }
                    .material(),
                );

                let travel_r = (disc_r * WHEEL_TRAVEL_RATIO).max(1.0);
                let puck_pos = center + point * travel_r;

                if point.length() > 0.02 {
                    ui.painter.line_segment(
                        [center, puck_pos],
                        Stroke::new(
                            1.25,
                            colors
                                .foreground
                                .alpha_multiply(if colors.dark { 0.45 } else { 0.35 }),
                        ),
                    );
                }

                draw_wheel_puck(
                    ui,
                    wheel,
                    wheel_action,
                    wheel_name,
                    puck_pos,
                    point,
                    state,
                    scale_style,
                    style,
                    bypassed,
                );
            },
        );

        // 2. Left circular Saturation slider arc
        let arc_h = half_h * 2.0 + 8.0;
        let arc_inner_x =
            (arc_mid_r * ARC_HALF_SPAN.cos() - (outer_off - mid_off)).min(disc_r * 0.88);
        let left_hit = Rect::from_xywh(
            center.x - outer_r - 4.0,
            center.y - arc_h * 0.5,
            (outer_r - arc_inner_x + 4.0).max(16.0),
            arc_h,
        );
        let sat_label = format!("{} saturation", wheel.label());
        self.draw_wheel_arc(
            ui,
            wheel,
            full_square,
            left_hit,
            center,
            arc_mid_r,
            outer_r,
            -1.0,
            sat_frac,
            action(GradingAction::WheelSat(wheel)),
            &sat_label,
            bypassed,
            true,
        );

        // 3. Right circular Brightness / Master slider arc
        let right_hit = Rect::from_xywh(
            center.x + arc_inner_x,
            center.y - arc_h * 0.5,
            (outer_r - arc_inner_x + 4.0).max(16.0),
            arc_h,
        );
        let luma_label = format!("{} brightness", wheel.label());
        self.draw_wheel_arc(
            ui,
            wheel,
            full_square,
            right_hit,
            center,
            arc_mid_r,
            outer_r,
            1.0,
            master_frac,
            action(GradingAction::WheelMaster(wheel)),
            &luma_label,
            bypassed,
            false,
        );

        // 4. Compact DaVinci-style R / G / B numeric readout cleanly spaced beneath the wheel
        let rgb = values.wheel_rgb(wheel);
        let (_, neutral, _, _) = wheel.spec();
        let readout_w = (outer_r * 1.9).min(slot_w - 6.0).max(96.0);
        let readout_y = center.y + half_h + 13.0;
        let col_w = readout_w / 3.0;
        let font = FontId::supporting();
        for (idx, &val) in rgb.iter().enumerate() {
            let text = if neutral == 0.0 && val.abs() >= 0.005 {
                format!("{val:+.2}")
            } else if neutral == 0.0 {
                "0.00".into()
            } else {
                format!("{val:.2}")
            };
            let active = (val - neutral).abs() >= EPSILON;
            let ink = if active && !bypassed {
                colors.foreground
            } else {
                muted
            };
            let x = cx - readout_w * 0.5 + (idx as f32 + 0.5) * col_w;
            ui.painter
                .text(vec2(x, readout_y), TextAnchor::Center, &text, font, ink);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_wheel_arc<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        wheel: GradingWheel,
        full_square: Rect,
        hit_rect: Rect,
        center: Vec2,
        arc_mid_r: f32,
        outer_r: f32,
        side: f32,
        value: f32,
        id: A,
        label: &str,
        bypassed: bool,
        is_saturation: bool,
    ) {
        let colors = ui.colors();
        let arc_length = (2.0 * ARC_HALF_SPAN * arc_mid_r).max(1.0);
        let arc_dragging = matches!(
            self.active_drag,
            Some(ActiveDrag::Arc {
                wheel: w,
                saturation,
                ..
            }) if w == wheel && saturation == is_saturation
        );
        let arc_in_zone = ui
            .pointer
            .position
            .is_some_and(|p| self.pointer_in_wheel_arc(wheel, is_saturation, p));
        ui.interactive_control(
            (id, label, Role::Slider),
            hit_rect,
            false,
            bypassed,
            16.0,
            |ui, raw_state| {
                let state = nori_theme::ButtonState {
                    hovered: !bypassed && (arc_dragging || (raw_state.hovered && arc_in_zone)),
                    pressed: !bypassed && arc_dragging,
                    ..raw_state
                };
                let (scale_style, press, growth, _) = slider_style_motion(ui, id, label, state);
                let (live_val, thumb_size) = if matches!(scale_style.detail, ThumbDetail::Glass(_))
                {
                    let motion = ui.handle_motion(id, value, arc_length, state.pressed, false);
                    (
                        (value - motion.lag).clamp(0.0, 1.0),
                        glass_thumb_size(scale_style.size, press, growth, motion.stretch),
                    )
                } else {
                    (value.clamp(0.0, 1.0), scale_style.size)
                };

                // Exact theme track thickness (`4px` Adwaita, `6px` LiquidGlass, `16px` Material Expressive).
                let track_thick = scale_style.thickness;
                let mid_ratio = (arc_mid_r / outer_r).clamp(0.35, 0.95);
                let half_thickness_ratio = ((track_thick * 0.5) / outer_r).clamp(0.015, 0.22);

                let (use_gap, gap_half_angle, stop_radius_ratio) = match scale_style.detail {
                    ThumbDetail::Gap { spacing, stop } => (
                        true,
                        (thumb_size.x * 0.5 + spacing) / arc_mid_r.max(1.0),
                        (stop * 0.5) / outer_r.max(1.0),
                    ),
                    _ => (false, 0.0, 0.0),
                };

                let card_bg = card_surface_color(&ui.theme);
                let (low, high) = if is_saturation {
                    let neutral = composite_over(scale_style.track, card_bg);
                    let vivid = scale_style.highlight.with_alpha(1.0);
                    (neutral, vivid)
                } else {
                    let dark_end = colors
                        .background
                        .with_alpha(1.0)
                        .lerp(Color::BLACK, if colors.dark { 0.55 } else { 0.82 });
                    let light_end = if colors.dark {
                        Color::new(0.95, 0.95, 0.96, 1.0)
                    } else {
                        Color::new(0.91, 0.91, 0.93, 1.0)
                    };
                    (dark_end, light_end)
                };

                ui.painter.canvas().material(
                    ika_rect(full_square),
                    None,
                    ika::gpu::scene::materials::WheelArc {
                        side,
                        mid_ratio,
                        half_thickness_ratio,
                        value: live_val,
                        low,
                        high,
                        gap_half_angle,
                        stop_radius_ratio,
                        disabled: bypassed,
                        use_gap,
                    }
                    .material(),
                );

                // Orient the real platform Scale thumb tangentially along the circular arc:
                // - LiquidGlass: full 20x16 -> 27x22 refractive GlassHandle with jelly inertia & stretch
                // - Adwaita: exact 20x20 shadowed/outlined libadwaita circle thumb
                // - MaterialExpressive: exact 4->2 x 26 narrowing vertical bar across the 16px gap track
                let angle = lerp(-ARC_HALF_SPAN, ARC_HALF_SPAN, live_val);
                let radial = vec2(side * angle.cos(), -angle.sin());
                let thumb_center = center + radial * arc_mid_r;
                // Tilt from upright vertical (`0` at arc midpoint, `±ARC_HALF_SPAN` at ends) so
                // vertical capsules (LiquidGlass) and radial bars (Material) follow the curve
                // tangentially while keeping lighting & shadows upright at center.
                let tilt_angle = -side * angle;
                let vertical_thumb_size = vec2(thumb_size.y, thumb_size.x);

                ui.with_disabled_layer(bypassed, |ui| {
                    if matches!(scale_style.detail, ThumbDetail::Plain) {
                        // Adwaita 20x20 thumb is circular: skip rotation so shadow points straight down.
                        let thumb = Rect::from_center_size(thumb_center, thumb_size);
                        paint_thumb(ui, thumb, scale_style, press, growth, state.focused);
                    } else {
                        // LiquidGlass capsule & Material Expressive narrowing bar follow the arc curve!
                        let canvas = ui.painter.canvas();
                        canvas.save();
                        canvas.transform(Affine2::from_scale_angle_translation(
                            Vec2::ONE,
                            tilt_angle,
                            thumb_center,
                        ));
                        let local_thumb = Rect::from_center_size(Vec2::ZERO, vertical_thumb_size);
                        paint_thumb(ui, local_thumb, scale_style, press, growth, state.focused);
                        canvas.restore();
                    }
                });
            },
        );
    }

    fn draw_param_list<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        y: &mut f32,
        params: &[GradingParam],
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        for (i, &param) in params.iter().enumerate() {
            if i > 0 {
                *y += ROW_GAP;
            }
            let row_h = Self::param_row_height(&ui.theme, param);
            self.draw_param_row(ui, hbar(area, *y, row_h), param, values, action);
            *y += row_h;
        }
    }

    fn draw_light<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let mut y = area.top();
        draw_section_header(ui, area, &mut y, "White Balance");
        self.draw_param_list(ui, area, &mut y, &GradingParam::LIGHT_WB, values, action);
        y += 12.0;
        draw_section_header(ui, area, &mut y, "Tone");
        self.draw_param_list(ui, area, &mut y, &GradingParam::LIGHT_TONE, values, action);
    }

    fn draw_color<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let mut y = area.top();
        self.draw_param_list(ui, area, &mut y, &GradingParam::COLOR_ALL, values, action);
    }

    fn draw_qualifier<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let mut y = area.top();
        draw_section_header(ui, area, &mut y, "Hue Window");
        self.draw_param_list(
            ui,
            area,
            &mut y,
            &GradingParam::QUALIFIER_HUE,
            values,
            action,
        );
        y += 12.0;
        draw_section_header(ui, area, &mut y, "Luminance Range");
        let luma_h = Self::slider_row_height(&ui.theme);
        self.draw_luma_range_row(ui, hbar(area, y, luma_h), values, action);
        y += luma_h + ROW_GAP;
        self.draw_param_list(
            ui,
            area,
            &mut y,
            &GradingParam::QUALIFIER_MIX,
            values,
            action,
        );
    }

    fn draw_slider_header<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        header: Rect,
        label: &str,
        formatted: &str,
        modified: bool,
        disabled: bool,
        reset_action: A,
    ) {
        let dim = ui
            .colors()
            .foreground
            .alpha_multiply(ui.colors().dim_opacity);
        let reset_w = if modified { 22.0 } else { 0.0 };
        let readout_w = (FontId::monospace().width(formatted).ceil() + 8.0).min(104.0);
        ui.draw(
            Label::new(label).color(dim),
            Rect::from_xywh(
                header.left(),
                header.top(),
                (header.width() - readout_w - reset_w - 6.0).max(20.0),
                header.height(),
            ),
        );
        ui.draw(
            Readout {
                text: formatted,
                trailing: true,
            },
            Rect::from_xywh(
                header.right() - readout_w - reset_w,
                header.top(),
                readout_w,
                header.height(),
            ),
        );
        if modified {
            let reset_rect = Rect::from_xywh(header.right() - 20.0, header.top(), 20.0, 20.0);
            let reset_label = format!("Reset {label}");
            ui.draw(
                Button::new(&reset_label, reset_action)
                    .style(ButtonStyle::TEXT)
                    .disabled(disabled)
                    .child(Icon::new("edit-undo-symbolic").size(12.0)),
                reset_rect,
            );
        }
    }

    fn slider_track_rect(slot: Rect, header: Rect) -> Rect {
        // Horizontal 4px inset prevents lifted LiquidGlass lenses at 0% / 100% from
        // clipping against the parent Expander body clip rect.
        let pad = 4.0_f32.min((slot.width() - 32.0).max(0.0) * 0.5);
        Rect::from_xywh(
            slot.left() + pad,
            header.bottom() + 2.0,
            (slot.width() - 2.0 * pad).max(1.0),
            (slot.bottom() - header.bottom() - 2.0).max(24.0),
        )
    }

    fn draw_luma_range_row<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        slot: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let header = hbar(slot, slot.top(), 20.0);
        let modified = !values.param_is_neutral(GradingParam::LumaMin)
            || !values.param_is_neutral(GradingParam::LumaMax);
        let formatted = format!(
            "{:.0}% – {:.0}%",
            values.luma_min * 100.0,
            values.luma_max * 100.0
        );
        Self::draw_slider_header(
            ui,
            header,
            "Range",
            &formatted,
            modified,
            self.bypassed,
            action(GradingAction::ResetLumaRange),
        );
        let slider_rect = Self::slider_track_rect(slot, header);
        let upper = [ScaleHandle::new(
            GradingParam::LumaMax.label(),
            action(GradingAction::Param(GradingParam::LumaMax)),
            values.luma_max,
        )];
        let scale = Scale::new(
            GradingParam::LumaMin.label(),
            action(GradingAction::Param(GradingParam::LumaMin)),
            values.luma_min,
        )
        .extra_handles(&upper)
        .track_gradient(&LUMA_STOPS)
        .disabled(self.bypassed);
        ui.draw(scale, slider_rect);
    }

    fn draw_param_row<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        slot: Rect,
        param: GradingParam,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let dim = ui
            .colors()
            .foreground
            .alpha_multiply(ui.colors().dim_opacity);
        if !param.is_slider() {
            let [title, field] = form_row(slot, param.label());
            ui.draw(Label::new(param.label()).color(dim), title);
            let text = param.format_number(values.param(param));
            ui.draw(
                EditableLabel::new(&text, action(GradingAction::Param(param)))
                    .input_label(param.label())
                    .disabled(self.bypassed)
                    .numeric("", param.unit()),
                field,
            );
            return;
        }

        let header = hbar(slot, slot.top(), 20.0);
        let modified = !values.param_is_neutral(param);
        let formatted = param.format(values.param(param));
        Self::draw_slider_header(
            ui,
            header,
            param.label(),
            &formatted,
            modified,
            self.bypassed,
            action(GradingAction::ResetParam(param)),
        );

        let slider_rect = Self::slider_track_rect(slot, header);
        let (_, _, _, centered) = param.range();
        let mut scale = Scale::new(
            param.label(),
            action(GradingAction::Param(param)),
            values.param_fraction(param),
        )
        .disabled(self.bypassed);
        if centered {
            scale = scale.markers(&[0.5]);
        }
        if let Some(stops) = param.gradient_stops() {
            scale = scale.track_gradient(stops);
        }
        if param == GradingParam::HueCenter && values.hue_range < 359.5 {
            let c = (values.hue_center / 360.0).rem_euclid(1.0);
            let half = (values.hue_range * 0.5).clamp(0.0, 180.0) / 360.0;
            if c - half >= 0.0 && c + half <= 1.0 {
                scale = scale.active_range(Some([c - half, c + half]));
            }
        }
        ui.draw(scale, slider_rect);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_wheel_puck<A: Copy + Eq + Hash, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    wheel: GradingWheel,
    action: A,
    label: &str,
    pos: Vec2,
    point: Vec2,
    state: nori_theme::ButtonState,
    scale_style: nori_theme::ScaleStyle,
    style: Style,
    bypassed: bool,
) {
    let colors = ui.colors();
    let base_r = if state.pressed {
        8.5
    } else if state.hovered {
        8.0
    } else {
        7.0
    };

    let dark_fill = colors.background.with_alpha(1.0).lerp(Color::BLACK, 0.55);
    let mid_fill = colors
        .background
        .with_alpha(1.0)
        .lerp(colors.foreground.with_alpha(1.0), 0.48);
    let light_fill = colors.panel.with_alpha(1.0).lerp(Color::WHITE, 0.78);
    let center_fill = match wheel {
        GradingWheel::Lift => dark_fill,
        GradingWheel::Gamma => mid_fill,
        GradingWheel::Gain => light_fill,
        GradingWheel::Offset => dark_fill.lerp(mid_fill, 0.2),
    };
    let tinted_center = if point.length() > 0.02 {
        center_fill.lerp(wheel_puck_color(point, center_fill), 0.35)
    } else {
        center_fill
    };

    if !bypassed && let ThumbDetail::Glass(mut glass) = scale_style.detail {
        let (press, growth, _) = ui.slider_lift(action, label, state.pressed);
        if press > 0.01 {
            glass.resting = Vec2::splat(16.0);
            glass.expanded = Vec2::splat(26.0);
            let outer = glass_thumb_size(glass.size(growth.max(0.0)), press, growth, 0.0);
            let lens = Rect::from_center_size(pos, outer);
            let tint = tinted_center.lerp(wheel_puck_color(point, scale_style.thumb), press);
            GlassHandle::new(glass, tint, press)
                .growth(growth)
                .theme(&ui.theme)
                .paint(ui.painter.canvas(), lens, 1.0);
            return;
        }
    }

    let ring_ink = if style == Style::MaterialExpressive {
        scale_style.thumb
    } else if wheel == GradingWheel::Gain && colors.dark {
        colors
            .background
            .with_alpha(1.0)
            .lerp(colors.foreground.with_alpha(1.0), 0.35)
    } else if colors.dark {
        scale_style.thumb.alpha_multiply(0.92)
    } else {
        colors.foreground.alpha_multiply(0.82)
    };

    ui.with_disabled_layer(bypassed, |ui| {
        if !scale_style.shadow.is_transparent() {
            ui.painter
                .circle_filled(pos + vec2(0.0, 1.0), base_r + 1.0, scale_style.shadow);
        }
        ui.painter.circle_filled(pos, base_r, tinted_center);
        let ring_w = if style == Style::Adwaita { 1.25 } else { 1.5 };
        ui.painter
            .circle_stroke(pos, base_r, Stroke::new(ring_w, ring_ink));
        if wheel == GradingWheel::Offset {
            ui.painter.circle_filled(pos, base_r * 0.42, ring_ink);
        }
    });
}

fn draw_section_header<A: Copy + Eq + Hash, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    area: Rect,
    y: &mut f32,
    title: &str,
) {
    let muted = ui
        .colors()
        .foreground
        .alpha_multiply(ui.colors().dim_opacity);
    ui.draw(
        Label::new(title)
            .font(FontId::supporting().semibold())
            .color(muted),
        hbar(area, *y, SECTION_HEADER_H),
    );
    *y += SECTION_STRIDE;
}
