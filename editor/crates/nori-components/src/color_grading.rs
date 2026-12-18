//! Interactive color grading controls: primary color wheels (Lift / Gamma / Gain / Offset),
//! white balance and tonal sliders, color controls, and HSL/luma qualifier ranges.

use crate::{
    Button, ButtonStyle, Frame, Icon, Label, Role, RowGroup, Theme, ToggleGroup,
    button::Radius,
    canvas::{FontId, Rect, Stroke, TextAnchor, Vec2, ika_rect, vec2},
    math::{
        centered_to_fraction, clamp_unit_disc, fraction_to_centered, hbar, inset_x, inset_xy,
        is_empty, lerp, rgb_to_wheel, wheel_puck_color, wheel_to_rgb,
    },
    scale::Scale,
};
use ika::draw::Corners;
use panko::Color;
use std::{
    hash::Hash,
    time::{Duration, Instant},
};

const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(360);
const FINE_DRAG_SCALE: f32 = 0.2;
const WHEEL_TRAVEL_RATIO: f32 = 0.85;
const SLIDER_THUMB_RADIUS: f32 = 6.5;
const EPSILON: f32 = 1e-4;

const HUE_STOPS: [Color; 6] = [
    Color::new(1.0, 0.16, 0.16, 1.0),
    Color::new(1.0, 0.92, 0.16, 1.0),
    Color::new(0.16, 0.92, 0.24, 1.0),
    Color::new(0.16, 0.90, 0.96, 1.0),
    Color::new(0.24, 0.36, 1.0, 1.0),
    Color::new(0.94, 0.20, 0.94, 1.0),
];

fn hue_gradient_stops(start: usize) -> [(f32, Color); 7] {
    std::array::from_fn(|i| (i as f32 / 6.0, HUE_STOPS[(start + i) % 6]))
}

fn bar_fraction(rect: Rect, x: f32) -> f32 {
    ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0)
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
            Self::Color => "color-select-symbolic",
            Self::Qualifier => "pipette-symbolic",
        }
    }
}

/// Primary 3-way + global offset grading wheels.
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

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Lift => "Shadows",
            Self::Gamma => "Midtones",
            Self::Gain => "Highlights",
            Self::Offset => "Global",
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

#[derive(Clone, Copy)]
enum TrackStyle {
    Neutral,
    Bipolar,
    Kelvin,
    Tint,
    Saturation,
    HueShift,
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

    const fn track_style(self) -> TrackStyle {
        match self {
            Self::Kelvin => TrackStyle::Kelvin,
            Self::Tint => TrackStyle::Tint,
            Self::Saturation | Self::Vibrance => TrackStyle::Saturation,
            Self::HueShift => TrackStyle::HueShift,
            Self::Exposure | Self::Contrast | Self::Midpoint | Self::Highlights | Self::Shadows => {
                TrackStyle::Bipolar
            }
            Self::HighlightRecovery
            | Self::Mix
            | Self::HueCenter
            | Self::HueRange
            | Self::LumaMin
            | Self::LumaMax => TrackStyle::Neutral,
        }
    }

    pub fn format(self, value: f32) -> String {
        match self {
            Self::Kelvin => format!("{value:.0} K"),
            Self::Tint => format!("{value:+.1}"),
            Self::Exposure => format!("{value:+.2} EV"),
            Self::Contrast | Self::Midpoint | Self::Saturation => format!("{value:.2}"),
            Self::Highlights | Self::Shadows | Self::Vibrance => format!("{value:+.2}"),
            Self::HighlightRecovery | Self::Mix | Self::LumaMin | Self::LumaMax => {
                format!("{:.0}%", value * 100.0)
            }
            Self::HueShift => format!("{value:+.0}°"),
            Self::HueCenter | Self::HueRange => format!("{value:.0}°"),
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

    pub fn reset_wheel(&mut self, wheel: GradingWheel) {
        let (_, neutral, _, _) = wheel.spec();
        self.set_wheel_rgb(wheel, [neutral; 3]);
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
        if param == GradingParam::HueCenter {
            self.hue_center = value.clamp(0.0, 360.0);
            return;
        }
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
            GradingParam::HueCenter => unreachable!(),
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
}

/// Interactive actions emitted by [`ColorGradingState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GradingAction {
    Tab(GradingTab),
    FocusWheel(GradingWheel),
    Wheel(GradingWheel),
    WheelMaster(GradingWheel),
    ResetWheel(GradingWheel),
    Param(GradingParam),
    ResetParam(GradingParam),
    QualifierHueBar,
    QualifierLumaBar,
    ToggleBypass,
    ResetAll,
}

#[derive(Clone, Copy)]
struct WheelDrag {
    wheel: GradingWheel,
    anchor_pointer: Vec2,
    anchor_point: Vec2,
    fine: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LumaHandle {
    Min,
    Max,
}

/// Stateful controller & view for the Color Grading component.
///
/// Designed to fit both compact inspector modifier cards (~320px wide) and wide desktop panels.
#[derive(Default)]
pub struct ColorGradingState {
    pub tab: GradingTab,
    pub active_wheel: GradingWheel,
    pub bypassed: bool,
    wheel_bounds: [Option<Rect>; 4],
    hue_bar_bounds: Option<Rect>,
    luma_bar_bounds: Option<Rect>,
    wheel_drag: Option<WheelDrag>,
    luma_drag: Option<LumaHandle>,
    suppress_drag: bool,
    last_press: Option<(GradingAction, Instant)>,
}

const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
const HEADER_H: f32 = 32.0;
const SECTION_HEADER_H: f32 = 18.0;
const SECTION_HEADER_GAP: f32 = 6.0;
const SECTION_STRIDE: f32 = SECTION_HEADER_H + SECTION_HEADER_GAP;
const SLIDER_ROW_H: f32 = 44.0;
const SPECTRUM_BAR_H: f32 = 28.0;
const WHEEL_HEADER_H: f32 = 22.0;
const WHEEL_MASTER_H: f32 = 22.0;
const WHEEL_RGB_H: f32 = 16.0;
const WHEEL_TILE_PAD: f32 = 10.0;

#[derive(Clone, Copy)]
enum WheelLayout {
    Grid(usize),
    Single,
}

impl ColorGradingState {
    pub fn new() -> Self {
        Self::default()
    }

    fn wheel_layout(inner_width: f32) -> WheelLayout {
        if inner_width >= 540.0 {
            WheelLayout::Grid(4)
        } else if inner_width >= 270.0 {
            WheelLayout::Grid(2)
        } else {
            WheelLayout::Single
        }
    }

    fn wheel_tile_height(tile_width: f32) -> f32 {
        let disc = (tile_width - 2.0 * WHEEL_TILE_PAD).clamp(84.0, 156.0);
        WHEEL_TILE_PAD * 2.0
            + WHEEL_HEADER_H
            + 6.0
            + disc
            + 8.0
            + WHEEL_MASTER_H
            + 4.0
            + WHEEL_RGB_H
    }

    /// Measure the exact logical height required to render at `width`.
    pub fn height(&self, theme: &impl Theme, width: f32) -> f32 {
        let inner_w = (width - 2.0 * PAD).max(160.0);
        let group = RowGroup::new(theme);
        let body_h = match self.tab {
            GradingTab::Wheels => match Self::wheel_layout(inner_w) {
                WheelLayout::Grid(cols) => {
                    let rows = 4 / cols;
                    let tile_w = (inner_w - GAP * (cols - 1) as f32) / cols as f32;
                    Self::wheel_tile_height(tile_w) * rows as f32 + GAP * (rows - 1) as f32
                }
                WheelLayout::Single => HEADER_H + GAP + Self::wheel_tile_height(inner_w),
            },
            GradingTab::Light => {
                SECTION_STRIDE
                    + group.extent(GradingParam::LIGHT_WB.len(), SLIDER_ROW_H)
                    + 14.0
                    + SECTION_STRIDE
                    + group.extent(GradingParam::LIGHT_TONE.len(), SLIDER_ROW_H)
            }
            GradingTab::Color => group.extent(GradingParam::COLOR_ALL.len(), SLIDER_ROW_H),
            GradingTab::Qualifier => {
                let hue_h = SECTION_STRIDE
                    + SPECTRUM_BAR_H
                    + 8.0
                    + group.extent(GradingParam::QUALIFIER_HUE.len(), SLIDER_ROW_H);
                let luma_h = SECTION_STRIDE + SPECTRUM_BAR_H + 6.0 + 18.0 + 10.0 + SLIDER_ROW_H;
                hue_h + 14.0 + luma_h
            }
        };
        PAD + HEADER_H + 12.0 + body_h + PAD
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
            GradingAction::ToggleBypass => {
                self.bypassed = !self.bypassed;
                false
            }
            GradingAction::ResetAll => {
                let changed = !values.is_neutral();
                values.reset_all();
                changed
            }
            _ => false,
        }
    }

    /// Handle pointer press on a captured grading action (2D wheels, spectrum/luma bars,
    /// and double-click-to-reset on wheels & sliders).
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
        let now = Instant::now();
        let double_click = self.last_press.is_some_and(|(prev, at)| {
            prev == action && now.saturating_duration_since(at) <= DOUBLE_CLICK_WINDOW
        });
        self.last_press = if double_click {
            None
        } else {
            Some((action, now))
        };
        self.suppress_drag = false;

        if double_click && self.is_resettable(action) {
            self.wheel_drag = None;
            self.luma_drag = None;
            self.suppress_drag = true;
            self.reset_focused(values, action);
            return true;
        }

        match action {
            GradingAction::Wheel(wheel) => {
                let (current, _) = values.wheel_point_and_master(wheel);
                if shift {
                    self.wheel_drag = Some(WheelDrag {
                        wheel,
                        anchor_pointer: point,
                        anchor_point: current,
                        fine: true,
                    });
                } else {
                    let next = self.wheel_point_at(wheel, point);
                    self.wheel_drag = Some(WheelDrag {
                        wheel,
                        anchor_pointer: point,
                        anchor_point: next,
                        fine: false,
                    });
                    values.set_wheel_point(wheel, next);
                }
                true
            }
            GradingAction::QualifierHueBar => {
                self.drag_hue_bar(values, point);
                true
            }
            GradingAction::QualifierLumaBar => {
                if let Some(rect) = self.luma_bar_bounds {
                    let t = bar_fraction(rect, point.x);
                    let d_min = (t - values.luma_min).abs();
                    let d_max = (t - values.luma_max).abs();
                    let handle = if (d_min - d_max).abs() < EPSILON {
                        if t > values.luma_max {
                            LumaHandle::Max
                        } else {
                            LumaHandle::Min
                        }
                    } else if d_min < d_max {
                        LumaHandle::Min
                    } else {
                        LumaHandle::Max
                    };
                    self.luma_drag = Some(handle);
                    self.drag_luma_bar(values, point);
                }
                true
            }
            _ => false,
        }
    }

    /// Handle pointer motion while a grading control is captured.
    ///
    /// Returns `true` when motion was consumed (including post-double-click drag suppression).
    pub fn drag(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        point: Vec2,
        shift: bool,
    ) -> bool {
        if self.suppress_drag {
            return true;
        }
        match action {
            GradingAction::Wheel(wheel) => {
                let Some(mut drag) = self.wheel_drag.filter(|d| d.wheel == wheel) else {
                    return true;
                };
                let Some((center, travel_r)) = self.wheel_geometry(wheel) else {
                    return true;
                };
                if drag.fine != shift {
                    let (current, _) = values.wheel_point_and_master(wheel);
                    drag.anchor_pointer = point;
                    drag.anchor_point = current;
                    drag.fine = shift;
                    self.wheel_drag = Some(drag);
                }
                let next = if drag.fine {
                    let delta = (point - drag.anchor_pointer) / travel_r * FINE_DRAG_SCALE;
                    clamp_unit_disc(drag.anchor_point + delta)
                } else {
                    clamp_unit_disc((point - center) / travel_r)
                };
                values.set_wheel_point(wheel, next);
                true
            }
            GradingAction::QualifierHueBar => {
                self.drag_hue_bar(values, point);
                true
            }
            GradingAction::QualifierLumaBar => {
                self.drag_luma_bar(values, point);
                true
            }
            _ => false,
        }
    }

    pub fn release(&mut self) {
        self.wheel_drag = None;
        self.luma_drag = None;
        self.suppress_drag = false;
    }

    /// Apply a normalized `[0, 1]` slider fraction from `Controls::drag_slider` / `slider_scroll`.
    pub fn apply_slider(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        fraction: f32,
    ) -> bool {
        if self.suppress_drag {
            return false;
        }
        let fraction = fraction.clamp(0.0, 1.0);
        match action {
            GradingAction::WheelMaster(wheel) => {
                values.set_wheel_master_fraction(wheel, fraction);
                true
            }
            GradingAction::Param(param) => {
                values.set_param_fraction(param, fraction);
                true
            }
            _ => false,
        }
    }

    /// Keyboard arrow nudge for focused wheels & sliders (`dx`, `dy` in `-1..=1`).
    pub fn arrow_key(
        &mut self,
        values: &mut ColorGradingValues,
        action: GradingAction,
        dx: f32,
        dy: f32,
        shift: bool,
    ) -> bool {
        let step = if shift { 0.01 } else { 0.04 };
        match action {
            GradingAction::Wheel(wheel) if dx != 0.0 || dy != 0.0 => {
                let (pt, _) = values.wheel_point_and_master(wheel);
                let next = clamp_unit_disc(pt + vec2(dx, dy) * step);
                values.set_wheel_point(wheel, next);
                true
            }
            GradingAction::WheelMaster(wheel) if dx != 0.0 => {
                let f = values.wheel_master_fraction(wheel);
                values.set_wheel_master_fraction(wheel, (f + dx * step).clamp(0.0, 1.0));
                true
            }
            GradingAction::Param(GradingParam::HueCenter) if dx != 0.0 => {
                let delta = dx * if shift { 1.0 } else { 5.0 };
                values.hue_center = (values.hue_center + delta).rem_euclid(360.0);
                true
            }
            GradingAction::Param(param) if dx != 0.0 => {
                let f = values.param_fraction(param);
                values.set_param_fraction(param, (f + dx * step).clamp(0.0, 1.0));
                true
            }
            GradingAction::QualifierHueBar if dx != 0.0 => {
                let delta = dx * if shift { 1.0 } else { 5.0 };
                values.hue_center = (values.hue_center + delta).rem_euclid(360.0);
                true
            }
            GradingAction::QualifierLumaBar if dx != 0.0 || dy != 0.0 => {
                if dx != 0.0 {
                    // Shift the luma window while preserving its width.
                    let width = values.luma_max - values.luma_min;
                    let lo = (values.luma_min + dx * step).clamp(0.0, 1.0 - width);
                    values.luma_min = lo;
                    values.luma_max = (lo + width).clamp(lo, 1.0);
                } else {
                    // Up widens, down narrows symmetrically around center.
                    let expand = -dy * step * 0.5;
                    let mid = 0.5 * (values.luma_min + values.luma_max);
                    let half = (0.5 * (values.luma_max - values.luma_min) + expand).clamp(0.0, 0.5);
                    values.luma_min = (mid - half).clamp(0.0, 1.0);
                    values.luma_max = (mid + half).clamp(values.luma_min, 1.0);
                }
                true
            }
            _ => false,
        }
    }

    fn is_resettable(&self, action: GradingAction) -> bool {
        matches!(
            action,
            GradingAction::Wheel(_)
                | GradingAction::WheelMaster(_)
                | GradingAction::Param(_)
                | GradingAction::QualifierHueBar
                | GradingAction::QualifierLumaBar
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
            GradingAction::QualifierHueBar => {
                let changed = !values.param_is_neutral(GradingParam::HueCenter)
                    || !values.param_is_neutral(GradingParam::HueRange);
                values.reset_param(GradingParam::HueCenter);
                values.reset_param(GradingParam::HueRange);
                changed
            }
            GradingAction::QualifierLumaBar => {
                let changed = !values.param_is_neutral(GradingParam::LumaMin)
                    || !values.param_is_neutral(GradingParam::LumaMax);
                values.reset_param(GradingParam::LumaMin);
                values.reset_param(GradingParam::LumaMax);
                changed
            }
            _ => false,
        }
    }

    fn wheel_geometry(&self, wheel: GradingWheel) -> Option<(Vec2, f32)> {
        let rect = self.wheel_bounds[wheel.index()]?;
        let travel_r = (rect.size().min_element() * 0.5 * WHEEL_TRAVEL_RATIO).max(1.0);
        Some((rect.center(), travel_r))
    }

    fn wheel_point_at(&self, wheel: GradingWheel, pointer: Vec2) -> Vec2 {
        let Some((center, travel_r)) = self.wheel_geometry(wheel) else {
            return Vec2::ZERO;
        };
        clamp_unit_disc((pointer - center) / travel_r)
    }

    fn drag_hue_bar(&self, values: &mut ColorGradingValues, point: Vec2) {
        if let Some(rect) = self.hue_bar_bounds {
            values.set_param(GradingParam::HueCenter, bar_fraction(rect, point.x) * 360.0);
        }
    }

    fn drag_luma_bar(&self, values: &mut ColorGradingValues, point: Vec2) {
        if let (Some(rect), Some(handle)) = (self.luma_bar_bounds, self.luma_drag) {
            let t = bar_fraction(rect, point.x);
            match handle {
                LumaHandle::Min => values.set_param(GradingParam::LumaMin, t),
                LumaHandle::Max => values.set_param(GradingParam::LumaMax, t),
            }
        }
    }

    /// Paint and register all interactive controls for the Color Grading component.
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
        let inner = inset_xy(bounds, PAD, PAD);
        RowGroup::new(&ui.theme).card(ui, bounds, true, |ui, _| {
            self.draw_header(ui, hbar(inner, inner.top(), HEADER_H), values, &action);
            let body =
                Rect::from_min_max(vec2(inner.left(), inner.top() + HEADER_H + 12.0), inner.max);
            match self.tab {
                GradingTab::Wheels => self.draw_wheels(ui, body, values, &action),
                GradingTab::Light => self.draw_light(ui, body, values, &action),
                GradingTab::Color => self.draw_color(ui, body, values, &action),
                GradingTab::Qualifier => self.draw_qualifier(ui, body, values, &action),
            }
        });
    }

    fn draw_header<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        rect: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let btn_w = HEADER_H;
        let btn_gap = 6.0;
        let tools_w = btn_w * 2.0 + btn_gap;
        let tabs_w = (rect.width() - tools_w - 8.0).max(0.0);
        if tabs_w > 0.0 {
            let tabs_rect = Rect::from_xywh(rect.left(), rect.top(), tabs_w, rect.height());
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
                tabs_rect,
            );
        }

        let bypass_rect = Rect::from_xywh(rect.right() - tools_w, rect.top(), btn_w, btn_w);
        let reset_rect = Rect::from_xywh(rect.right() - btn_w, rect.top(), btn_w, btn_w);

        ui.draw(
            Button::new(
                if self.bypassed {
                    "Enable grade"
                } else {
                    "Bypass grade (Before / After)"
                },
                action(GradingAction::ToggleBypass),
            )
            .style(if self.bypassed {
                ButtonStyle::PRIMARY
            } else {
                ButtonStyle::SURFACE
            })
            .radius(Radius::Full)
            .child(Icon::new(if self.bypassed {
                "eye-crossed-symbolic"
            } else {
                "eye-symbolic"
            })),
            bypass_rect,
        );

        ui.draw(
            Button::new("Reset color grade", action(GradingAction::ResetAll))
                .style(ButtonStyle::SURFACE)
                .radius(Radius::Full)
                .disabled(values.is_neutral())
                .child(Icon::new("edit-undo-symbolic")),
            reset_rect,
        );
    }

    fn draw_wheels<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        match Self::wheel_layout(area.width()) {
            WheelLayout::Grid(cols) => {
                let tile_w = (area.width() - GAP * (cols - 1) as f32) / cols as f32;
                let tile_h = Self::wheel_tile_height(tile_w);
                for (i, wheel) in GradingWheel::ALL.into_iter().enumerate() {
                    let col = (i % cols) as f32;
                    let row = (i / cols) as f32;
                    let tile = Rect::from_xywh(
                        area.left() + col * (tile_w + GAP),
                        area.top() + row * (tile_h + GAP),
                        tile_w,
                        tile_h,
                    );
                    self.draw_wheel_tile(ui, tile, wheel, values, action);
                }
            }
            WheelLayout::Single => {
                let selector = hbar(area, area.top(), HEADER_H);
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
                let tile = Rect::from_xywh(
                    area.left(),
                    selector.bottom() + GAP,
                    area.width(),
                    Self::wheel_tile_height(area.width()),
                );
                self.draw_wheel_tile(ui, tile, self.active_wheel, values, action);
            }
        }
    }

    fn draw_wheel_tile<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        tile: Rect,
        wheel: GradingWheel,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let colors = ui.colors();
        let radius = (colors.corner_radius - 2.0).max(8.0);
        let tile_bg = if colors.dark {
            colors.background.lerp(colors.panel, 0.45)
        } else {
            colors.surface.alpha_multiply(0.55)
        };
        ui.painter.rect_bordered(
            tile,
            radius,
            tile_bg,
            colors
                .border
                .alpha_multiply(if colors.dark { 0.7 } else { 0.5 }),
        );

        let inner = inset_xy(tile, WHEEL_TILE_PAD, WHEEL_TILE_PAD);
        let header = hbar(inner, inner.top(), WHEEL_HEADER_H);
        let modified = !values.wheel_is_neutral(wheel);

        let title_w = (header.width() - 24.0).max(16.0);
        let title_font = FontId::supporting().semibold();
        ui.draw(
            Label::new(wheel.label()).font(title_font),
            Rect::from_xywh(header.left(), header.top(), title_w, header.height()),
        );
        if title_w >= 108.0 {
            let label_w = title_font.width(wheel.label()) + 6.0;
            ui.draw(
                Label::new(wheel.subtitle())
                    .font(FontId::supporting())
                    .color(colors.foreground.alpha_multiply(colors.dim_opacity)),
                Rect::from_xywh(
                    header.left() + label_w,
                    header.top(),
                    (title_w - label_w).max(0.0),
                    header.height(),
                ),
            );
        }

        let reset_slot = Rect::from_xywh(header.right() - 22.0, header.top(), 22.0, 22.0);
        if modified {
            ui.draw(
                Button::new(
                    match wheel {
                        GradingWheel::Lift => "Reset lift",
                        GradingWheel::Gamma => "Reset gamma",
                        GradingWheel::Gain => "Reset gain",
                        GradingWheel::Offset => "Reset offset",
                    },
                    action(GradingAction::ResetWheel(wheel)),
                )
                .style(ButtonStyle::TEXT)
                .radius(Radius::Full)
                .child(Icon::new("edit-undo-symbolic").size(13.0)),
                reset_slot,
            );
        }

        // 2D Color Wheel Disc
        let disc_size = inner.width().clamp(84.0, 156.0);
        let disc_top = header.bottom() + 6.0;
        let disc_rect = Rect::from_xywh(
            inner.center().x - disc_size * 0.5,
            disc_top,
            disc_size,
            disc_size,
        );
        self.wheel_bounds[wheel.index()] = Some(ui.surface_bounds(disc_rect));

        let (point, _) = values.wheel_point_and_master(wheel);
        let bypassed = self.bypassed;
        ui.interactive_control(
            (
                action(GradingAction::Wheel(wheel)),
                wheel.label(),
                Role::Slider,
            ),
            disc_rect,
            false,
            false,
            6.0,
            |ui, state| {
                let painter = &ui.painter;
                let center = disc_rect.center();
                let disc_r = disc_rect.width() * 0.5;
                let neutral_bg = if colors.dark {
                    colors.background.lerp(Color::WHITE, 0.08)
                } else {
                    colors.panel.lerp(Color::BLACK, 0.03)
                };
                let border_c = if state.focused {
                    colors.primary
                } else if state.hovered || state.pressed {
                    colors.foreground.alpha_multiply(0.35)
                } else {
                    colors.border.alpha_multiply(0.85)
                };
                // Pass None for clip corners since material_color_wheel computes analytic AA.
                painter.canvas().material(
                    ika_rect(disc_rect),
                    None,
                    ika::gpu::scene::materials::ColorWheel {
                        surface: neutral_bg,
                        dark: colors.dark,
                        border: border_c,
                        hovered: f32::from(state.hovered),
                        pressed: f32::from(state.pressed),
                        disabled: bypassed,
                    }
                    .material(),
                );

                // Puck position lives inside the inner field so it never clips the outer ring.
                let travel_r = (disc_r * WHEEL_TRAVEL_RATIO).max(1.0);
                let puck_pos = center + point * travel_r;

                // Subtle origin dot + tether line when offset from neutral.
                painter.circle_filled(center, 2.0, colors.foreground.alpha_multiply(0.28));
                if point.length() > 0.015 {
                    painter.line_segment(
                        [center, puck_pos],
                        Stroke::new(
                            1.5,
                            if colors.dark {
                                Color::<f32>::WHITE.alpha_multiply(0.55)
                            } else {
                                Color::<f32>::BLACK.alpha_multiply(0.38)
                            },
                        ),
                    );
                }

                // Interactive puck handle
                let puck_r = if state.pressed {
                    7.5
                } else if state.hovered {
                    7.0
                } else {
                    6.0
                };
                let puck_fill = wheel_puck_color(
                    point,
                    if colors.dark {
                        Color::new(0.82, 0.84, 0.88, 1.0)
                    } else {
                        Color::WHITE
                    },
                );
                let shadow = Color::<f32>::BLACK.alpha_multiply(0.32);
                painter.circle_filled(puck_pos + vec2(0.0, 1.5), puck_r + 1.0, shadow);
                painter.circle_filled(puck_pos, puck_r, puck_fill);
                painter.circle_stroke(puck_pos, puck_r, Stroke::new(2.0, Color::WHITE));
                painter.circle_stroke(
                    puck_pos,
                    puck_r + 1.0,
                    Stroke::new(1.0, Color::<f32>::BLACK.alpha_multiply(0.35)),
                );

                if state.focused {
                    painter.circle_stroke(center, disc_r + 2.0, Stroke::new(2.0, colors.primary));
                }
            },
        );

        // Master Luminance bipolar slider directly below disc (inset horizontally by thumb radius
        // so Scale::draw_with hit span matches visual track span 1:1).
        let master_rect = inset_x(
            Rect::from_xywh(
                inner.left(),
                disc_rect.bottom() + 8.0,
                inner.width(),
                WHEEL_MASTER_H,
            ),
            SLIDER_THUMB_RADIUS,
        );
        let master_frac = values.wheel_master_fraction(wheel);
        let master_label = match wheel {
            GradingWheel::Lift => "Lift master",
            GradingWheel::Gamma => "Gamma master",
            GradingWheel::Gain => "Gain master",
            GradingWheel::Offset => "Offset master",
        };
        Scale::new(
            master_label,
            action(GradingAction::WheelMaster(wheel)),
            master_frac,
        )
        .draw_with(ui, master_rect, |ui, rect, frac| {
            paint_gradient_slider(ui, rect, frac, TrackStyle::Bipolar, Some(0.5), bypassed);
        });

        // Compact RGB channel numeric readout
        let rgb = values.wheel_rgb(wheel);
        let (_, neutral, _, _) = wheel.spec();
        let rgb_rect = Rect::from_xywh(
            inner.left(),
            master_rect.bottom() + 4.0,
            inner.width(),
            WHEEL_RGB_H,
        );
        let col_w = rgb_rect.width() / 3.0;
        let channel_inks = [
            Color::new(0.92, 0.36, 0.36, 1.0),
            Color::new(0.34, 0.78, 0.44, 1.0),
            Color::new(0.38, 0.62, 0.98, 1.0),
        ];
        let readout_font = FontId::monospace();
        let muted = colors.foreground.alpha_multiply(colors.dim_opacity);
        for (idx, (&val, tint)) in rgb.iter().zip(channel_inks).enumerate() {
            let slot = Rect::from_xywh(
                rgb_rect.left() + idx as f32 * col_w,
                rgb_rect.top(),
                col_w,
                rgb_rect.height(),
            );
            let text = if neutral == 0.0 {
                format!("{val:+.2}")
            } else {
                format!("{val:.2}")
            };
            let active = (val - neutral).abs() >= EPSILON;
            let ink = if active {
                colors.foreground.lerp(tint, 0.45)
            } else {
                muted
            };
            ui.painter
                .text(slot.center(), TextAnchor::Center, &text, readout_font, ink);
        }
    }

    fn draw_light<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let group = RowGroup::new(&ui.theme);
        let mut y = area.top();

        draw_section_header(ui, area, &mut y, "White Balance");
        let wb_h = group.extent(GradingParam::LIGHT_WB.len(), SLIDER_ROW_H);
        group.show(
            ui,
            hbar(area, y, wb_h),
            &GradingParam::LIGHT_WB,
            |_| SLIDER_ROW_H,
            |ui, &param, slot| self.draw_param_row(ui, slot, param, values, action),
        );
        y += wb_h + 14.0;

        draw_section_header(ui, area, &mut y, "Tone");
        let tone_h = group.extent(GradingParam::LIGHT_TONE.len(), SLIDER_ROW_H);
        group.show(
            ui,
            hbar(area, y, tone_h),
            &GradingParam::LIGHT_TONE,
            |_| SLIDER_ROW_H,
            |ui, &param, slot| self.draw_param_row(ui, slot, param, values, action),
        );
    }

    fn draw_color<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let group = RowGroup::new(&ui.theme);
        let total_h = group.extent(GradingParam::COLOR_ALL.len(), SLIDER_ROW_H);
        group.show(
            ui,
            hbar(area, area.top(), total_h),
            &GradingParam::COLOR_ALL,
            |_| SLIDER_ROW_H,
            |ui, &param, slot| self.draw_param_row(ui, slot, param, values, action),
        );
    }

    fn draw_qualifier<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        area: Rect,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let colors = ui.colors();
        let muted = colors.foreground.alpha_multiply(colors.dim_opacity);
        let group = RowGroup::new(&ui.theme);
        let mut y = area.top();

        draw_section_header(ui, area, &mut y, "Hue Window");
        let hue_bar = hbar(area, y, SPECTRUM_BAR_H);
        self.hue_bar_bounds = Some(ui.surface_bounds(hue_bar));
        self.draw_qualifier_hue_bar(ui, hue_bar, values, action(GradingAction::QualifierHueBar));
        y += SPECTRUM_BAR_H + 8.0;

        let hue_rows_h = group.extent(GradingParam::QUALIFIER_HUE.len(), SLIDER_ROW_H);
        group.show(
            ui,
            hbar(area, y, hue_rows_h),
            &GradingParam::QUALIFIER_HUE,
            |_| SLIDER_ROW_H,
            |ui, &param, slot| self.draw_param_row(ui, slot, param, values, action),
        );
        y += hue_rows_h + 14.0;

        draw_section_header(ui, area, &mut y, "Luminance Range");
        let luma_bar = hbar(area, y, SPECTRUM_BAR_H);
        self.luma_bar_bounds = Some(ui.surface_bounds(luma_bar));
        self.draw_qualifier_luma_bar(
            ui,
            luma_bar,
            values,
            action(GradingAction::QualifierLumaBar),
        );
        y += SPECTRUM_BAR_H + 6.0;

        let luma_readout = hbar(area, y, 18.0);
        ui.painter.text(
            vec2(luma_readout.left() + 2.0, luma_readout.center().y),
            TextAnchor::LeftCenter,
            &format!("Min {:.0}%", values.luma_min * 100.0),
            FontId::monospace(),
            muted,
        );
        let max_text = format!("Max {:.0}%", values.luma_max * 100.0);
        let max_w = FontId::monospace().width(&max_text);
        ui.painter.text(
            vec2(luma_readout.right() - max_w - 2.0, luma_readout.center().y),
            TextAnchor::LeftCenter,
            &max_text,
            FontId::monospace(),
            muted,
        );
        y += 28.0;

        group.show(
            ui,
            hbar(area, y, SLIDER_ROW_H),
            &[GradingParam::Mix],
            |_| SLIDER_ROW_H,
            |ui, &param, slot| self.draw_param_row(ui, slot, param, values, action),
        );
    }

    fn draw_qualifier_hue_bar<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        values: &ColorGradingValues,
        id: A,
    ) {
        let colors = ui.colors();
        let hue_center = values.hue_center;
        let hue_range = values.hue_range;
        let bypassed = self.bypassed;
        ui.interactive_control(
            (id, "Hue qualifier window", Role::Slider),
            bounds,
            false,
            false,
            4.0,
            |ui, state| {
                let radius = 8.0;
                ui.painter.linear_gradient(
                    bounds,
                    false,
                    Corners::Round(radius),
                    hue_gradient_stops(0),
                );
                // Dim hues outside `[center - range/2, center + range/2]`.
                if hue_range < 359.5 {
                    let scrim =
                        Color::<f32>::BLACK.alpha_multiply(if bypassed { 0.80 } else { 0.68 });
                    let half = (hue_range * 0.5).clamp(0.0, 180.0) / 360.0;
                    let c = (hue_center / 360.0).rem_euclid(1.0);
                    let lo = c - half;
                    let hi = c + half;
                    ui.with_rounded_clip(bounds, radius, |ui| {
                        let fill_span = |a: f32, b: f32| {
                            if b > a {
                                let x0 = bounds.left() + a * bounds.width();
                                let x1 = bounds.left() + b * bounds.width();
                                ui.painter.rect_filled(
                                    Rect::from_xywh(x0, bounds.top(), x1 - x0, bounds.height()),
                                    0.0,
                                    scrim,
                                );
                            }
                        };
                        if lo >= 0.0 && hi <= 1.0 {
                            fill_span(0.0, lo);
                            fill_span(hi, 1.0);
                        } else if lo < 0.0 {
                            fill_span(hi, 1.0 + lo);
                        } else {
                            fill_span(hi - 1.0, lo);
                        }
                    });
                } else if bypassed {
                    ui.painter.rect_filled(
                        bounds,
                        radius,
                        Color::<f32>::BLACK.alpha_multiply(0.55),
                    );
                }

                let cx = bounds.left() + (hue_center / 360.0).clamp(0.0, 1.0) * bounds.width();
                ui.painter.line_segment(
                    [
                        vec2(cx, bounds.top() + 2.0),
                        vec2(cx, bounds.bottom() - 2.0),
                    ],
                    Stroke::new(3.0, Color::<f32>::BLACK.alpha_multiply(0.45)),
                );
                ui.painter.line_segment(
                    [
                        vec2(cx, bounds.top() + 2.0),
                        vec2(cx, bounds.bottom() - 2.0),
                    ],
                    Stroke::new(1.5, Color::WHITE),
                );
                ui.painter.rect_stroke(
                    bounds,
                    radius,
                    Stroke::new(
                        if state.focused { 2.0 } else { 1.0 },
                        if state.focused {
                            colors.primary
                        } else {
                            colors.border
                        },
                    ),
                );
            },
        );
    }

    fn draw_qualifier_luma_bar<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        values: &ColorGradingValues,
        id: A,
    ) {
        let colors = ui.colors();
        let lo = values.luma_min.clamp(0.0, 1.0);
        let hi = values.luma_max.clamp(lo, 1.0);
        let bypassed = self.bypassed;
        ui.interactive_control(
            (id, "Luminance qualifier range", Role::Slider),
            bounds,
            false,
            false,
            6.0,
            |ui, state| {
                let radius = 8.0;
                ui.painter.linear_gradient(
                    bounds,
                    false,
                    Corners::Round(radius),
                    [
                        (0.0, Color::new(0.04, 0.04, 0.05, 1.0)),
                        (1.0, Color::new(0.96, 0.96, 0.97, 1.0)),
                    ],
                );
                let x_lo = bounds.left() + lo * bounds.width();
                let x_hi = bounds.left() + hi * bounds.width();
                let scrim = Color::<f32>::BLACK.alpha_multiply(if bypassed { 0.72 } else { 0.60 });
                ui.with_rounded_clip(bounds, radius, |ui| {
                    if lo > 0.001 {
                        ui.painter.rect_filled(
                            Rect::from_xywh(
                                bounds.left(),
                                bounds.top(),
                                x_lo - bounds.left(),
                                bounds.height(),
                            ),
                            0.0,
                            scrim,
                        );
                    }
                    if hi < 0.999 {
                        ui.painter.rect_filled(
                            Rect::from_xywh(
                                x_hi,
                                bounds.top(),
                                bounds.right() - x_hi,
                                bounds.height(),
                            ),
                            0.0,
                            scrim,
                        );
                    }
                    if bypassed {
                        ui.painter
                            .rect_filled(bounds, 0.0, colors.background.alpha_multiply(0.35));
                    }
                });
                let accent = if bypassed {
                    colors.foreground.alpha_multiply(0.4)
                } else {
                    colors.primary
                };
                if x_hi - x_lo > 2.0 {
                    ui.painter.rect_stroke(
                        Rect::from_xywh(x_lo, bounds.top(), x_hi - x_lo, bounds.height()),
                        4.0,
                        Stroke::new(2.0, accent),
                    );
                }
                for x in [x_lo, x_hi] {
                    let center = vec2(
                        x.clamp(bounds.left() + 6.0, bounds.right() - 6.0),
                        bounds.center().y,
                    );
                    ui.painter.circle_filled(
                        center + vec2(0.0, 1.0),
                        6.5,
                        Color::<f32>::BLACK.alpha_multiply(0.32),
                    );
                    ui.painter.circle_filled(center, 6.0, Color::WHITE);
                    ui.painter
                        .circle_stroke(center, 6.0, Stroke::new(1.5, accent));
                }
                if state.focused {
                    ui.painter.focus_ring(bounds, radius, colors.primary);
                }
            },
        );
    }

    fn draw_param_row<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        slot: Rect,
        param: GradingParam,
        values: &ColorGradingValues,
        action: &impl Fn(GradingAction) -> A,
    ) {
        let colors = ui.colors();
        let inner = inset_xy(slot, 12.0, 4.0);
        let label_row = hbar(inner, inner.top(), 18.0);
        let modified = !values.param_is_neutral(param);
        let formatted = param.format(values.param(param));
        let value_font = FontId::monospace();
        let val_w = value_font.width(&formatted).ceil() + 4.0;
        let reset_w = if modified { 18.0 } else { 0.0 };

        ui.draw(
            Label::new(param.label()).font(FontId::supporting()),
            Rect::from_xywh(
                label_row.left(),
                label_row.top(),
                (label_row.width() - val_w - reset_w - 6.0).max(20.0),
                label_row.height(),
            ),
        );

        let val_rect = Rect::from_xywh(
            label_row.right() - val_w - reset_w,
            label_row.top(),
            val_w,
            label_row.height(),
        );
        ui.painter.text(
            vec2(val_rect.left() + 2.0, val_rect.center().y),
            TextAnchor::LeftCenter,
            &formatted,
            value_font,
            if modified {
                colors.primary
            } else {
                colors.foreground.alpha_multiply(colors.dim_opacity)
            },
        );

        if modified {
            let reset_rect = Rect::from_xywh(label_row.right() - 18.0, label_row.top(), 18.0, 18.0);
            let reset_label = format!("Reset {}", param.label());
            ui.draw(
                Button::new(&reset_label, action(GradingAction::ResetParam(param)))
                    .style(ButtonStyle::TEXT)
                    .radius(Radius::Full)
                    .child(Icon::new("edit-undo-symbolic").size(12.0)),
                reset_rect,
            );
        }

        let slider_rect = inset_x(
            hbar(
                inner,
                label_row.bottom() + 2.0,
                (inner.bottom() - label_row.bottom() - 2.0).max(16.0),
            ),
            SLIDER_THUMB_RADIUS,
        );
        let (_, _, _, centered) = param.range();
        let neutral_tick = centered.then_some(0.5);
        let style = param.track_style();
        let bypassed = self.bypassed;
        Scale::new(
            param.label(),
            action(GradingAction::Param(param)),
            values.param_fraction(param),
        )
        .draw_with(ui, slider_rect, |ui, rect, frac| {
            paint_gradient_slider(ui, rect, frac, style, neutral_tick, bypassed);
        });
    }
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

fn paint_gradient_slider<A, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    bounds: Rect,
    fraction: f32,
    style: TrackStyle,
    neutral_tick: Option<f32>,
    bypassed: bool,
) {
    let colors = ui.colors();
    let p = &ui.painter;
    let track_h = 6.0_f32;
    let track = Rect::from_xywh(
        bounds.left(),
        bounds.center().y - track_h * 0.5,
        bounds.width().max(1.0),
        track_h,
    );
    let radius = track_h * 0.5;
    let frac = fraction.clamp(0.0, 1.0);
    let accent = if bypassed {
        colors.foreground.alpha_multiply(0.35)
    } else {
        colors.primary
    };
    let track_bg = colors
        .foreground
        .alpha_multiply(if colors.dark { 0.14 } else { 0.12 });

    match style {
        TrackStyle::Kelvin => {
            p.linear_gradient(
                track,
                false,
                Corners::Round(radius),
                [
                    (0.0, Color::new(1.0, 0.62, 0.24, 1.0)),
                    (0.45, Color::new(0.98, 0.91, 0.80, 1.0)),
                    (0.55, Color::new(0.86, 0.92, 1.0, 1.0)),
                    (1.0, Color::new(0.32, 0.58, 1.0, 1.0)),
                ],
            );
        }
        TrackStyle::Tint => {
            p.linear_gradient(
                track,
                false,
                Corners::Round(radius),
                [
                    (0.0, Color::new(0.24, 0.82, 0.44, 1.0)),
                    (
                        0.5,
                        if colors.dark {
                            Color::new(0.32, 0.34, 0.38, 1.0)
                        } else {
                            Color::new(0.84, 0.85, 0.88, 1.0)
                        },
                    ),
                    (1.0, Color::new(0.92, 0.30, 0.78, 1.0)),
                ],
            );
        }
        TrackStyle::Saturation => {
            p.linear_gradient(
                track,
                false,
                Corners::Round(radius),
                [
                    (0.0, Color::new(0.46, 0.46, 0.48, 1.0)),
                    (0.5, Color::new(0.68, 0.58, 0.54, 1.0)),
                    (1.0, Color::new(0.98, 0.34, 0.42, 1.0)),
                ],
            );
        }
        TrackStyle::HueShift => {
            p.linear_gradient(track, false, Corners::Round(radius), hue_gradient_stops(3));
        }
        TrackStyle::Bipolar => {
            p.rect_filled(track, radius, track_bg);
            let mid_x = track.left() + track.width() * 0.5;
            let val_x = track.left() + track.width() * frac;
            let fill_x0 = mid_x.min(val_x);
            let fill_w = (val_x - mid_x).abs();
            if fill_w > 0.5 {
                p.rect_filled(
                    Rect::from_xywh(fill_x0, track.top(), fill_w, track_h),
                    radius,
                    accent,
                );
            }
        }
        TrackStyle::Neutral => {
            p.rect_filled(track, radius, track_bg);
            let fill_w = track.width() * frac;
            if fill_w > 0.5 {
                p.rect_filled(
                    Rect::from_xywh(track.left(), track.top(), fill_w, track_h),
                    radius,
                    accent,
                );
            }
        }
    }

    if bypassed && !matches!(style, TrackStyle::Bipolar | TrackStyle::Neutral) {
        p.rect_filled(track, radius, colors.background.alpha_multiply(0.55));
    }

    if let Some(tick) = neutral_tick {
        let tx = track.left() + track.width() * tick;
        p.line_segment(
            [vec2(tx, track.top() - 2.5), vec2(tx, track.bottom() + 2.5)],
            Stroke::new(1.5, colors.foreground.alpha_multiply(0.35)),
        );
    }

    let thumb_center = vec2(track.left() + track.width() * frac, track.center().y);
    p.circle_filled(
        thumb_center + vec2(0.0, 1.0),
        SLIDER_THUMB_RADIUS + 0.5,
        Color::<f32>::BLACK.alpha_multiply(0.28),
    );
    p.circle_filled(thumb_center, SLIDER_THUMB_RADIUS, Color::WHITE);
    p.circle_stroke(
        thumb_center,
        SLIDER_THUMB_RADIUS,
        Stroke::new(
            1.5,
            if colors.dark {
                Color::<f32>::BLACK.alpha_multiply(0.35)
            } else {
                colors.border.lerp(Color::<f32>::BLACK, 0.2)
            },
        ),
    );
}
