pub mod view;
use std::{cell::RefCell, rc::Rc};

use panko_core::Time;
use panko_interpolation::Interpolation;
use shrimply_components_nori::canvas::Painter;
pub use shrimply_keyframe_graph_nori::{
    FRAME_GRAPH_CONTEXT_ACTIONS, FrameGraphAction, FrameGraphCommand, FrameGraphComponents,
    FrameGraphInputResult, FrameGraphKey, FrameGraphKeyMove, FrameGraphModifiers,
    FrameGraphPointerButton, FrameGraphPointerPosition, FrameGraphScrollInput, FrameGraphState,
    FrameGraphStatus,
};
use shrimply_keyframe_graph_nori::{GraphDomain, KeyframeGraph};
use uuid::Uuid;

/// Toolkit-independent frame-graph controller.
#[derive(Clone)]
pub struct FrameGraphCore {
    components: Rc<RefCell<FrameGraphComponents>>,
}

macro_rules! forward_core {
    (
        $(ref fn $rname:ident(&self $(, $rarg:ident : $rty:ty)*) -> $rret:ty => $rtarget:ident;)*
        $(mut fn $mname:ident(&self $(, $marg:ident : $mty:ty)*) $(-> $mret:ty)? => $mtarget:ident;)*
    ) => {
        $(
            pub fn $rname(&self $(, $rarg: $rty)*) -> $rret {
                self.components.borrow().$rtarget($($rarg),*)
            }
        )*
        $(
            pub fn $mname(&self $(, $marg: $mty)*) $(-> $mret)? {
                self.components.borrow_mut().$mtarget($($marg),*)
            }
        )*
    };
}

impl FrameGraphCore {
    pub fn single(state: FrameGraphState) -> Self {
        Self {
            components: Rc::new(RefCell::new(FrameGraphComponents::single(state))),
        }
    }

    forward_core! {
        ref fn active_component(&self) -> usize => active_component;
        ref fn preferred_height(&self) -> i32 => preferred_height;
        ref fn status(&self) -> FrameGraphStatus => status;
        ref fn is_animating(&self) -> bool => is_animating;
        ref fn touch_active(&self) -> bool => input_touch_active;
        ref fn waiting_long_press(&self) -> bool => input_waiting_long_press;
        mut fn draw(&self, painter: &Painter, size: nori_ui::canvas::Vec2, theme: &nori_ui::ResolvedTheme) -> Option<nori::animation::Instant> => draw;
        mut fn set_playhead(&self, playhead: Time) => set_playhead;
        mut fn set_interpolation(&self, owner_id: Uuid, interpolation: Interpolation) => set_interpolation;
        mut fn begin_pointer(&self, button: FrameGraphPointerButton, position: FrameGraphPointerPosition, modifiers: FrameGraphModifiers) -> FrameGraphInputResult => input_begin_pointer;
        mut fn update_pointer(&self, position: FrameGraphPointerPosition) -> FrameGraphInputResult => input_update_pointer;
        mut fn end_pointer(&self) -> FrameGraphInputResult => input_end_pointer;
        mut fn cancel_pointer(&self) -> FrameGraphInputResult => input_cancel_pointer;
        mut fn scroll(&self, dx: f64, dy: f64, position: FrameGraphPointerPosition, zoom: bool, input: FrameGraphScrollInput) -> FrameGraphInputResult => input_scroll;
        mut fn transform(&self, gesture: nori::input::TransformGesture, position: FrameGraphPointerPosition) -> FrameGraphInputResult => input_transform;
        mut fn key(&self, key: FrameGraphKey) -> FrameGraphInputResult => input_key;
        mut fn touch(&self, changes: &[shrimply_components_nori::input::TouchChange], position: FrameGraphPointerPosition) -> FrameGraphInputResult => input_touch;
        mut fn poll_long_press(&self, position: FrameGraphPointerPosition) -> FrameGraphInputResult => input_poll_long_press;
        mut fn cancel_touch(&self) -> FrameGraphInputResult => input_cancel_touch;
    }

    pub fn replace_active_graph(&self, graph: KeyframeGraph) {
        self.components.borrow_mut().replace_graph(graph);
    }

    pub fn settle_key_moves(&self, moves: &[FrameGraphKeyMove], times: Option<&[Time]>) {
        let mut state = self.components.borrow_mut();
        if let Some(times) = times {
            assert_eq!(moves.len(), times.len(), "incomplete keyframe move reply");
            let moves: Vec<_> = moves
                .iter()
                .zip(times)
                .map(|(m, &time)| (m.old_time, m.time, time))
                .collect();
            state.reconcile_moves(&moves);
        } else {
            let moves: Vec<_> = moves.iter().map(|m| (m.old_time, m.time)).collect();
            state.rollback_moves(&moves);
        }
    }

    pub fn set_view(
        &self,
        item_range: GraphDomain,
        frame_step: Time,
        playhead: Time,
        snapping: (bool, f64),
        external_clipboard: bool,
        text_interpolation: bool,
    ) {
        let mut state = self.components.borrow_mut();
        state.set_item_range(item_range);
        state.set_frame_step(frame_step);
        state.set_playhead(playhead);
        state.set_snapping(snapping.0, snapping.1);
        state.set_external_clipboard(external_clipboard);
        state.set_text_interpolation(text_interpolation);
    }

    pub fn set_snapping(&self, (enabled, radius): (bool, f64)) {
        self.components.borrow_mut().set_snapping(enabled, radius);
    }

    pub fn command(&self, command: FrameGraphCommand) -> FrameGraphInputResult {
        let actions = self
            .components
            .borrow_mut()
            .active_actions(|state| match command {
                FrameGraphCommand::PreviousKey => state.previous_key(),
                FrameGraphCommand::ToggleKey => state.toggle_key(),
                FrameGraphCommand::NextKey => state.next_key(),
            });
        FrameGraphInputResult {
            actions,
            focus: true,
            handled: true,
            redraw: true,
            ..Default::default()
        }
    }

    pub fn pointer_moved(&self, x: f64, y: f64) -> FrameGraphInputResult {
        self.components.borrow_mut().pointer_moved(x, y);
        FrameGraphInputResult {
            redraw: true,
            ..Default::default()
        }
    }

    pub fn pointer_left(&self) -> FrameGraphInputResult {
        self.components.borrow_mut().pointer_left();
        FrameGraphInputResult {
            redraw: true,
            ..Default::default()
        }
    }
}
