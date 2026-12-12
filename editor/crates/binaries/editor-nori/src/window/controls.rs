use super::{Command, WindowButtons};
use crate::{
    app::Action,
    view::{HEADER, Ui},
};
use ika::layout::flow::Justify;
use nori::adaptive::{Item, aligned_row, row};
use nori_ui::canvas::{Stroke, StrokeKind};
use nori_ui::{Button, ButtonStyle, Icon, button::Radius};
use panko::{Color, Vec2, vec2};
use shrimply_components_nori::{Rect, theme::Style};

pub struct Header<'a> {
    size: Vec2,
    buttons: Option<&'a WindowButtons>,
    style: Style,
    regions: [Rect; 3],
}

impl<'a> Header<'a> {
    pub fn new(
        size: Vec2,
        buttons: &'a WindowButtons,
        style: Style,
        native_inset: Option<f32>,
    ) -> Self {
        let (width, gap, inset) = Self::metrics(style);
        let bounds = Rect::from_min_size(Vec2::ZERO, Vec2::new(size.x, HEADER))
            .outset(Vec2::new(-inset, 0.0));
        let group = |count: usize| {
            Item::fixed(Vec2::new(
                count as f32 * width + count.saturating_sub(1) as f32 * gap,
                HEADER,
            ))
        };
        let regions = row(
            bounds,
            gap,
            [
                native_inset.map_or_else(
                    || group(buttons.leading.len()),
                    |width| Item::fixed(Vec2::new((width - inset).max(0.0), HEADER)),
                ),
                Item::stretch(Vec2::new(0.0, HEADER)),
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

    fn metrics(style: Style) -> (f32, f32, f32) {
        match style {
            Style::Adwaita => (24.0, 3.0, 10.0),
            Style::Fluent => (46.0, 0.0, 0.0),
            Style::MaterialExpressive => (30.0, 6.0, 10.0),
            Style::LiquidGlass => (24.0, 0.0, 12.0),
        }
    }

    pub fn draw(&self, ui: &mut Ui<'_>, maximized: bool) {
        let Some(buttons) = self.buttons else {
            return;
        };
        let (button_width, gap, _) = Self::metrics(self.style);
        let height = if self.style == Style::Fluent {
            HEADER
        } else {
            button_width
        };
        let [left, _, right] = self.regions;
        for (actions, region) in [(&buttons.leading, left), (&buttons.trailing, right)] {
            let item = Item::fixed(Vec2::new(button_width, height));
            let mut items = ui.scratch.vec();
            items.resize(actions.len(), item);
            let slots = aligned_row(region, gap, Justify::Start, &items);
            for (&action, bounds) in actions.iter().zip(slots) {
                let (label, name) = match action {
                    Command::Minimize => ("Minimize", "window-minimize-symbolic"),
                    Command::Maximize if maximized => ("Restore", "window-restore-symbolic"),
                    Command::Maximize => ("Maximize", "window-maximize-symbolic"),
                    Command::Close => ("Close", "window-close-symbolic"),
                };
                let button = Button::new(label, Action::Window(action));
                match self.style {
                    Style::Fluent => {
                        let button = button.style(ButtonStyle::TEXT).radius(Radius::Fixed(0.));
                        let button = if action == Command::Close {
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
                                Command::Minimize => painter.line_segment(
                                    [center + vec2(-5., 0.5), center + vec2(5., 0.5)],
                                    pen,
                                ),
                                Command::Maximize if maximized => {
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
                                Command::Maximize => square(Vec2::ZERO, 10.),
                                Command::Close => painter.line_segments(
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
                    Style::LiquidGlass => {
                        let show = ui.pointer.position.is_some_and(|p| region.contains(p));
                        traffic_button(ui, label, Action::Window(action), action, bounds, show);
                    }
                    Style::Adwaita | Style::MaterialExpressive => {
                        let button = button.style(ButtonStyle::SURFACE);
                        let button = if self.style == Style::Adwaita {
                            button.radius(Radius::Full)
                        } else {
                            button
                        };
                        ui.draw(button.child(Icon::new(name)), bounds);
                    }
                }
            }
        }
    }
}

fn traffic_button(
    ui: &mut Ui<'_>,
    label: &str,
    id: Action,
    action: Command,
    bounds: Rect,
    show: bool,
) {
    let active = ui.controls.window_active || show;
    let state = ui.control_state(id, bounds, false, false);
    ui.register_control(id, label, bounds, state, nori_ui::Role::Button);
    let (_, press, hover) = ui.control_motion(
        id,
        label,
        state,
        nori_ui::Theme::button_appearance(&ui.theme).spatial_timing,
    );
    let scale = 1. + 0.20 * hover - 0.10 * press;
    let painter = &ui.painter;
    let rgb = match action {
        Command::Close => 0xff5f57,
        Command::Minimize => 0xfebc2e,
        Command::Maximize => 0x28c840,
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
            Command::Close => painter.line_segments(
                &[p(-2.6, -2.6), p(2.6, 2.6), p(-2.6, 2.6), p(2.6, -2.6)],
                pen,
            ),
            Command::Minimize => painter.line_segment([p(-3.5, 0.), p(3.5, 0.)], pen),
            Command::Maximize => {
                for sign in [-1., 1.] {
                    let edge = 3. * sign;
                    painter.convex_polygon(
                        &[p(edge, edge), p(-sign, edge), p(edge, -sign)],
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
