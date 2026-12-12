use crate::{
    Button, ButtonStyle, Frame, Icon, Theme,
    button::Radius,
    canvas::{Rect, Stroke, StrokeKind},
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
        let mut buttons = |list: &str| {
            list.split(',')
                .filter_map(|token| match token.trim() {
                    "close" => Some(Caption::Close),
                    "minimize" => Some(Caption::Minimize),
                    "maximize" => Some(Caption::Maximize),
                    _ => None,
                })
                .filter(|action| {
                    if seen.contains(action) {
                        return false;
                    }
                    seen.push(*action);
                    true
                })
                .collect()
        };
        Self {
            leading: buttons(leading),
            trailing: buttons(trailing),
        }
    }
}

impl WindowButtons {
    pub fn for_header(&self, style: HeaderStyle) -> &WindowButtons {
        use std::sync::LazyLock;
        static FLUENT: LazyLock<WindowButtons> =
            LazyLock::new(|| WindowButtons::from_layout(":minimize,maximize,close"));
        static MAC: LazyLock<WindowButtons> =
            LazyLock::new(|| WindowButtons::from_layout("close,minimize,maximize:"));
        match style.caption {
            CaptionStyle::Windows => &FLUENT,
            CaptionStyle::TrafficLights => &MAC,
            _ => self,
        }
    }
}
pub struct WindowHeader<'a> {
    size: Vec2,
    buttons: Option<&'a WindowButtons>,
    style: HeaderStyle,
    regions: [Rect; 3],
}

impl<'a> WindowHeader<'a> {
    pub fn new(
        size: Vec2,
        buttons: &'a WindowButtons,
        style: HeaderStyle,
        native_inset: Option<f32>,
    ) -> Self {
        let (width, gap, inset) = (style.button_size.x, style.gap, style.inset);
        let bounds = Rect::from_min_size(Vec2::ZERO, Vec2::new(size.x, style.height))
            .outset(Vec2::new(-inset, 0.0));
        let group = |count: usize| {
            Item::fixed(Vec2::new(
                count as f32 * width + count.saturating_sub(1) as f32 * gap,
                style.height,
            ))
        };
        let regions = row(
            bounds,
            gap,
            [
                native_inset.map_or_else(
                    || group(buttons.leading.len()),
                    |width| Item::fixed(Vec2::new((width - inset).max(0.0), style.height)),
                ),
                Item::stretch(Vec2::new(0.0, style.height)),
                group(if native_inset.is_some() {
                    0
                } else {
                    buttons.trailing.len()
                }),
            ],
        );
        Self {
            size,
            buttons: native_inset.is_none().then_some(buttons),
            style,
            regions,
        }
    }

    pub fn insets(&self) -> (f32, f32) {
        let [left, _, right] = self.regions;
        (left.right(), self.size.x - right.left())
    }

    pub fn title_bounds(
        &self,
        content_start: f32,
        leading_reserved: f32,
        trailing_reserved: f32,
    ) -> Rect {
        let [_, title, _] = self.regions;
        let title = Rect::from_min_max(
            Vec2::new(
                title.left().max(content_start).min(title.right()),
                title.top(),
            ),
            title.max,
        );
        row(
            title,
            0.0,
            [
                Item::fixed(Vec2::new(leading_reserved, title.height())),
                Item::stretch(Vec2::new(0.0, title.height())),
                Item::fixed(Vec2::new(trailing_reserved, title.height())),
            ],
        )[1]
    }

    pub fn draw<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        maximized: bool,
        map: impl Fn(Caption) -> A,
    ) {
        let Some(buttons) = self.buttons else {
            return;
        };
        let [left, _, right] = self.regions;
        for (actions, region) in [(&buttons.leading, left), (&buttons.trailing, right)] {
            let item = Item::fixed(self.style.button_size);
            let mut items = ui.scratch.vec();
            items.resize(actions.len(), item);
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
                    CaptionStyle::Windows => {
                        let button = Button::new(label, id)
                            .style(ButtonStyle::TEXT)
                            .radius(Radius::Fixed(0.));
                        let button = if action == Caption::Close {
                            button.hover_style(ButtonStyle::ERROR)
                        } else {
                            button
                        };
                        button.draw_with(ui, bounds, |painter, _, color| {
                            let center = bounds.center();
                            let pen = Stroke::new(1., color);
                            let square = |offset, size| {
                                painter.rect_stroke(
                                    Rect::from_center_size(center + offset, Vec2::splat(size)),
                                    0.,
                                    pen,
                                    StrokeKind::Inside,
                                )
                            };
                            match action {
                                Caption::Minimize => painter.line_segment(
                                    [center + vec2(-5., 0.5), center + vec2(5., 0.5)],
                                    pen,
                                ),
                                Caption::Maximize if maximized => {
                                    square(vec2(-1., 1.), 8.);
                                    let p = |x, y| center + vec2(x, y);
                                    painter.line_segments(
                                        &[
                                            p(-2.5, -3.),
                                            p(-2.5, -5.),
                                            p(-3., -4.5),
                                            p(5., -4.5),
                                            p(4.5, -5.),
                                            p(4.5, 3.),
                                            p(3., 2.5),
                                            p(5., 2.5),
                                        ],
                                        pen,
                                    );
                                }
                                Caption::Maximize => square(Vec2::ZERO, 10.),
                                Caption::Close => painter.line_segments(
                                    &[
                                        bounds.center() - Vec2::splat(5.),
                                        center + Vec2::splat(5.),
                                        center + vec2(-5., 5.),
                                        center + vec2(5., -5.),
                                    ],
                                    pen,
                                ),
                            }
                        });
                    }
                    CaptionStyle::TrafficLights => {
                        let show = ui.pointer.position.is_some_and(|p| region.contains(p));
                        traffic_button(ui, label, id, action, bounds, show, maximized);
                    }
                    CaptionStyle::Symbolic(radius) => {
                        let button = Button::new(label, id)
                            .style(ButtonStyle::SURFACE)
                            .radius(radius);
                        ui.draw(button.child(Icon::new(name)), bounds);
                    }
                }
            }
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Give a related set of toolbar actions one shared surface, keeping
    /// each button's pointer, keyboard and accessibility target independent.
    pub fn action_group(&self, bounds: Rect) -> Radius {
        if !self.theme.header_style().glass_actions {
            return Radius::Style;
        }
        let panel = bounds.outset(Vec2::splat(2.));
        crate::glass_handle::paint_lens(
            self.painter.canvas(),
            crate::canvas::ika_rect(panel),
            self.colors().panel.alpha_multiply(0.18),
            nori_theme::GlassHandleStyle::LIQUID.refraction,
        );
        Radius::Full
    }
}

pub(super) fn traffic_button<A: Copy + Eq + Hash, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    label: &str,
    id: A,
    action: Caption,
    bounds: Rect,
    show: bool,
    restore: bool,
) {
    let active = ui.controls.window_active || show;
    let state = ui.control_state(id, bounds, false, false);
    ui.register_control(id, label, bounds, state, crate::Role::Button);
    let (_, press, hover) = ui.control_motion(
        id,
        label,
        state,
        ui.theme.button_appearance().spatial_timing,
    );
    let scale = 1. + 0.20 * hover - 0.10 * press;
    let painter = &ui.painter;
    let rgb = match action {
        Caption::Close => 0xff5f57,
        Caption::Minimize => 0xfebc2e,
        Caption::Maximize => 0x28c840,
    };
    let color = if active {
        Color::from(Color::from_rgb_u32(rgb))
    } else {
        Color::<f32>::from(Color::from_rgb_u32(0x888888))
    };
    let center = bounds.center();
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
                    painter.convex_polygon(
                        &[p(edge, edge), p(tip, edge), p(edge, tip)],
                        pen.color,
                        Stroke::new(0., Color::TRANSPARENT),
                    );
                }
            }
        }
    }

    if state.focused {
        painter.rect_stroke(
            bounds,
            bounds.height() * 0.5,
            Stroke::new(2., ui.colors().primary),
            StrokeKind::Inside,
        );
    }
}
