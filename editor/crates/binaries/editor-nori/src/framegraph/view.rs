use super::{FrameGraphCommand as Command, FrameGraphCore, FrameGraphPointerPosition};
use nori_ui::{
    Button, Component, Frame, Icon, ResolvedTheme, Role,
    canvas::{Rect, Vec2},
};
use std::hash::Hash;

const BUTTON: f32 = 34.;
const GAP: f32 = 6.;

/// Reuse the same graph and selection across paint, input and model refreshes.
pub struct FrameGraph<'a, A, F> {
    pub core: &'a FrameGraphCore,
    pub label: &'a str,
    pub canvas: A,
    pub command: F,
}

impl FrameGraphCore {
    pub fn widget_height(&self) -> f32 {
        BUTTON + self.preferred_height() as f32
    }
}

pub fn plot_bounds(mut bounds: Rect) -> Rect {
    bounds.min.y += BUTTON;
    bounds
}

pub fn position(bounds: Rect, point: Vec2) -> FrameGraphPointerPosition {
    let local = point - bounds.min;
    FrameGraphPointerPosition {
        x: local.x.into(),
        y: local.y.into(),
        width: bounds.width().into(),
        height: bounds.height().into(),
    }
}

impl<A: Copy + Eq + Hash, F: Fn(Command) -> A> Component<A, ResolvedTheme>
    for FrameGraph<'_, A, F>
{
    fn draw(self, ui: &mut Frame<'_, A, ResolvedTheme>, bounds: Rect) {
        let status = self.core.status();
        let size = BUTTON.min((bounds.width() - 2. * GAP).max(0.) / 3.);
        let mut x = bounds.right() - size * 3. - GAP * 2.;
        for (command, enabled) in [
            (Command::PreviousKey, status.can_previous),
            (Command::ToggleKey, true),
            (Command::NextKey, status.can_next),
        ] {
            ui.draw(
                Button::new(&status.command_label(command), (self.command)(command))
                    .disabled(!enabled)
                    .child(Icon::new(status.command_icon(command))),
                Rect::from_xywh(x, bounds.top(), size, BUTTON),
            );
            x += size + GAP;
        }
        let plot = plot_bounds(bounds);
        let state = ui.control_state(self.canvas, plot, false, false);
        ui.register_control(self.canvas, self.label, plot, state, Role::GraphicsObject);
        ui.with_clip(plot, |ui| {
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.translate(plot.min);
            if let Some(at) = self.core.draw(&ui.painter, plot.size(), &ui.theme) {
                ui.controls.redraw_at(at);
            }
            canvas.restore();
        });
        ui.controls.animating |= self.core.is_animating() || self.core.waiting_long_press();
    }
}
