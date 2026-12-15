use crate::{
    Button, ButtonStyle, Frame, Icon, Role, Theme,
    button::Radius,
    canvas::{Rect, Stroke},
};
use ika::layout::flow::Justify;
use nori::adaptive::{Item, aligned_row, row};
use nori_theme::{CaptionStyle, HeaderStyle};
use panko::{Color, Vec2, vec2};
use std::hash::Hash;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Caption {
    Close,
    Minimize,
    Maximize,
}

#[derive(Default)]
pub struct WindowButtons {
    pub leading: Vec<Caption>,
    pub trailing: Vec<Caption>,
}

impl WindowButtons {
    pub fn from_layout(layout: &str) -> Self {
        let (leading, trailing) = layout.split_once(':').unwrap_or((layout, ""));
        let mut seen = Vec::new();
        let mut parse = |list: &str| {
            list.split(',')
                .filter_map(|token| match token.trim() {
                    "close" => Some(Caption::Close),
                    "minimize" => Some(Caption::Minimize),
                    "maximize" => Some(Caption::Maximize),
                    _ => None,
                })
                .filter(|action| {
                    (!seen.contains(action))
                        .then(|| seen.push(*action))
                        .is_some()
                })
                .collect()
        };
        Self {
            leading: parse(leading),
            trailing: parse(trailing),
        }
    }

    pub fn for_header(&self, style: HeaderStyle) -> &WindowButtons {
        static MAC: std::sync::LazyLock<WindowButtons> =
            std::sync::LazyLock::new(|| WindowButtons::from_layout("close,minimize,maximize:"));
        match style.caption {
            CaptionStyle::TrafficLights => &MAC,
            CaptionStyle::Symbolic(_) => self,
        }
    }
}

pub struct WindowHeader<'a> {
    size: Vec2,
    buttons: Option<&'a WindowButtons>,
    style: HeaderStyle,
    regions: [Rect; 3],
    native: Option<(f32, f32)>,
}

impl<'a> WindowHeader<'a> {
    pub fn new(
        size: Vec2,
        buttons: &'a WindowButtons,
        style: HeaderStyle,
        native_insets: Option<(f32, f32)>,
    ) -> Self {
        let (width, gap, inset, h) = (style.button_size.x, style.gap, style.inset, style.height);
        let bounds = Rect::from_min_size(Vec2::ZERO, vec2(size.x, h)).outset(vec2(-inset, 0.));
        let group =
            |n: usize| Item::fixed(vec2(n as f32 * width + n.saturating_sub(1) as f32 * gap, h));
        let (leading, trailing) = native_insets.map_or_else(
            || (group(buttons.leading.len()), group(buttons.trailing.len())),
            |(l, r)| {
                (
                    Item::fixed(vec2((l - inset).max(0.), h)),
                    Item::fixed(vec2((r - inset).max(0.), h)),
                )
            },
        );
        Self {
            size,
            buttons: native_insets.is_none().then_some(buttons),
            style,
            regions: row(bounds, gap, [leading, Item::stretch(vec2(0., h)), trailing]),
            native: native_insets,
        }
    }

    pub fn insets(&self) -> (f32, f32) {
        if let Some((l, r)) = self.native {
            return (l.clamp(0.0, self.size.x), r.clamp(0.0, self.size.x));
        }
        let [left, _, right] = self.regions;
        (
            if left.width() > 0.0 {
                left.right()
            } else {
                0.0
            },
            if right.width() > 0.0 {
                self.size.x - right.left()
            } else {
                0.0
            },
        )
    }

    pub fn title_bounds(
        &self,
        content_start: f32,
        leading_reserved: f32,
        trailing_reserved: f32,
    ) -> Rect {
        let [_, mut title, _] = self.regions;
        title.min.x = title.left().max(content_start).min(title.right());
        let h = title.height();
        row(
            title,
            0.0,
            [
                Item::fixed(vec2(leading_reserved, h)),
                Item::stretch(vec2(0.0, h)),
                Item::fixed(vec2(trailing_reserved, h)),
            ],
        )[1]
    }

    pub fn draw<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        maximized: bool,
        map: impl Fn(Caption) -> A,
    ) {
        let Some(buttons) = self.buttons else { return };
        let [left, _, right] = self.regions;
        for (actions, region) in [(&buttons.leading, left), (&buttons.trailing, right)] {
            let mut items = ui.scratch.vec();
            items.resize(actions.len(), Item::fixed(self.style.button_size));
            let slots = aligned_row(region, self.style.gap, Justify::Start, &items);
            for (&action, bounds) in actions.iter().zip(slots) {
                let (label, name) = match action {
                    Caption::Minimize => ("Minimize", "window-minimize-symbolic"),
                    Caption::Maximize if maximized => ("Restore", "window-restore-symbolic"),
                    Caption::Maximize => ("Maximize", "window-maximize-symbolic"),
                    Caption::Close => ("Close", "window-close-symbolic"),
                };
                let id = map(action);
                match self.style.caption {
                    CaptionStyle::TrafficLights => {
                        let show = ui.pointer.position.is_some_and(|p| region.contains(p));
                        traffic_button(ui, label, id, action, bounds, show, maximized);
                    }
                    CaptionStyle::Symbolic(radius) => ui.draw(
                        Button::new(label, id)
                            .style(ButtonStyle::SURFACE)
                            .radius(radius)
                            .child(Icon::new(name)),
                        bounds,
                    ),
                }
            }
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Give a related set of toolbar actions one shared glass surface that
    /// zooms together with its icons on press, while keeping each button's
    /// pointer, keyboard and accessibility target independent.
    pub fn action_group(
        &mut self,
        bounds: Rect,
        draw: impl FnOnce(&mut Self, Radius),
    ) {
        if !self.theme.header_style().glass_actions {
            draw(self, Radius::Style);
            return;
        }
        let surface_hit = self.surface_bounds(self.hit_bounds(bounds));
        let owns_capture = self
            .controls
            .captured_bounds()
            .is_some_and(|target| !crate::math::is_empty(crate::math::clipped(target, Some(surface_hit))));
        let pressed = self.is_interactive()
            && self.controls.is_top_modal()
            && self.pointer.pressed
            && owns_capture
            && self
                .pointer
                .position
                .is_some_and(|p| self.hit_bounds(bounds).contains(p));
        let scale = self.group_press_scale(
            bounds,
            pressed,
            self.theme.button_appearance().spatial_timing,
            1.06,
        );
        self.with_scale_around(bounds.center(), scale, |ui| {
            let radius = bounds.size().min_element() * 0.5;
            let active = ui.theme.window_active();
            ui.action_pill_surface(bounds, radius, 1.);
            ui.with_scope(
                |s| s.action_group_inset = 3.5,
                |ui| {
                    if active {
                        draw(ui, Radius::Full);
                    } else {
                        ui.with_opacity_layer(None, 0.45, |ui| draw(ui, Radius::Full));
                    }
                },
            );
        });
    }
}

pub fn leading_close_button<A: Copy + Eq + Hash, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    header: Rect,
    label: &str,
    action: A,
) -> Rect {
    let chrome = ui.theme.header_style();
    let close = Rect::from_center_size(
        vec2(
            header.left() + chrome.inset + chrome.button_size.x * 0.5,
            header.center().y,
        ),
        chrome.button_size,
    );
    let hovered = ui.pointer.position.is_some_and(|p| close.contains(p));
    traffic_button(ui, label, action, Caption::Close, close, hovered, false);
    close
}

fn traffic_button<A: Copy + Eq + Hash, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    label: &str,
    id: A,
    action: Caption,
    bounds: Rect,
    show: bool,
    restore: bool,
) {
    ui.interactive_control(
        (id, label, Role::Button),
        bounds,
        false,
        false,
        4.0,
        |ui, state| {
            let (_, press, hover) = ui.control_motion(
                id,
                label,
                state,
                ui.theme.button_appearance().spatial_timing,
            );
            let scale = 1. + 0.20 * hover - 0.10 * press;
            let rgb = match action {
                Caption::Close => 0xff5f57,
                Caption::Minimize => 0xfebc2e,
                Caption::Maximize => 0x28c840,
            };
            let color =
                Color::<f32>::from(Color::from_rgb_u32(if ui.controls.window_active || show {
                    rgb
                } else {
                    0x888888
                }));
            let center = bounds.center();
            let painter = &ui.painter;
            painter.circle_filled(center, bounds.height() * 0.30 * scale, color);
            if show || state.focused {
                let p = |x, y| center + vec2(x, y) * scale;
                let pen = Stroke::new(1.4, Color::<f32>::BLACK.alpha_multiply(0.65));
                match action {
                    Caption::Close => painter.line_segments(
                        &[p(-2.6, -2.6), p(2.6, 2.6), p(-2.6, 2.6), p(2.6, -2.6)],
                        pen,
                    ),
                    Caption::Minimize => painter.line_segment([p(-3.5, 0.), p(3.5, 0.)], pen),
                    Caption::Maximize => {
                        for sign in [-1., 1.] {
                            let (edge, tip) = if restore {
                                (0.5 * sign, 3.5 * sign)
                            } else {
                                (3. * sign, -sign)
                            };
                            painter.polygon_filled(
                                &[p(edge, edge), p(tip, edge), p(edge, tip)],
                                pen.color,
                            );
                        }
                    }
                }
            }
            painter.focus_ring_if(
                state.focused,
                bounds,
                bounds.height() * 0.5,
                0.,
                ui.colors().primary,
            );
        },
    );
}
