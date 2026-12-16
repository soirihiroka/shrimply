use crate::app::Action;
use nori_ui::{Button, Component, Frame, Icon, ResolvedTheme, Role, canvas::Rect};
pub use shrimply_keyframe_graph_nori::FrameGraphCommand;
use shrimply_keyframe_graph_nori::FrameGraphState;

const BUTTON: f32 = 34.;
const GAP: f32 = 6.;

pub struct FrameGraph<'a> {
    pub state: &'a mut FrameGraphState,
    pub label: &'a str,
    pub index: usize,
}

pub fn widget_height(state: &FrameGraphState) -> f32 {
    BUTTON + state.preferred_height() as f32
}

impl Component<Action, ResolvedTheme> for FrameGraph<'_> {
    fn draw(self, ui: &mut Frame<'_, Action, ResolvedTheme>, bounds: Rect) {
        let status = self.state.status();
        let size = BUTTON.min((bounds.width() - 2. * GAP).max(0.) / 3.);
        let mut x = bounds.right() - size * 3. - GAP * 2.;
        for (command, enabled) in [
            (FrameGraphCommand::PreviousKey, status.can_previous),
            (FrameGraphCommand::ToggleKey, true),
            (FrameGraphCommand::NextKey, status.can_next),
        ] {
            ui.draw(
                Button::new(
                    &status.command_label(command),
                    Action::GraphCommand(self.index, command),
                )
                .disabled(!enabled)
                .child(Icon::new(status.command_icon(command))),
                Rect::from_xywh(x, bounds.top(), size, BUTTON),
            );
            x += size + GAP;
        }
        let mut plot = bounds;
        plot.min.y += BUTTON;
        let canvas = Action::Graph(self.index);
        let state = ui.control_state(canvas, plot, false, false);
        ui.register_control(canvas, self.label, plot, state, Role::GraphicsObject);
        ui.with_clip(plot, |ui| {
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.translate(plot.min);
            if let Some(at) = self.state.draw(&ui.painter, plot, &ui.theme) {
                ui.controls.redraw_at(at);
            }
            canvas.restore();
        });
        ui.controls.animating |= self.state.is_animating();
    }
}
