//! Keep graph navigation and selection bound to a specific inspector timeline.
use super::clipboard::{CopyText, Request};
use super::*;
use crate::editor::expression::Expression;
use nori::input::TouchChange;
use nori_ui::layout::RevealedList;
use panko_core::Time;
use panko_interpolation::Interpolation;
use shrimply_framegraph_nori::{
    FRAME_GRAPH_CONTEXT_ACTIONS, FrameGraphAction as Event, FrameGraphCore as Core,
    FrameGraphInputResult as Input, FrameGraphKey as Key, FrameGraphModifiers,
    FrameGraphPointerButton as Button, FrameGraphScrollInput, view::position,
};
use shrimply_inspector_core::InspectorDocument;
use shrimply_inspector_core::{
    ControlKind, InspectorGraphEdit, document::graph, keyframe_model, same_graph_control,
};
use std::rc::Weak;
use uuid::Uuid;
use winit::event::MouseButton;

#[derive(Default)]
pub(crate) struct Graphs {
    pub rows: RevealedList<usize, Graph>,
    pub expressions: RevealedList<usize, Expression>,
    mounted: Option<(Option<usize>, Weak<InspectorDocument>)>,
    capture: Option<(usize, MouseButton)>,
    touch: Option<usize>,
    hover: Option<usize>,
    snapping: Option<(bool, f64)>,
    playhead: Option<Time>,
}

pub(crate) struct Graph {
    pub core: Core,
    pub plot: Rect,
    property: Rc<Property>,
    edit: InspectorGraphEdit,
}

#[derive(Clone)]
pub(super) enum Menu {
    Key(Key),
    Interpolation(Uuid, Interpolation),
    Text(Uuid, usize),
}

impl Graphs {
    pub fn settle(&mut self) {
        self.rows.settle();
        self.expressions.settle();
    }
}

impl Property {
    pub(super) fn same_control(&self, other: &Self) -> bool {
        self.target == other.target
            && same_graph_control(&self.control, &other.control)
            && self.control.speech == other.control.speech
    }
}

impl Editor {
    fn graph_control(&self, index: usize, property: &Property) -> Result<&Graph, String> {
        self.inspector_state
            .graphs
            .rows
            .active
            .get(&index)
            .filter(|row| row.property.same_control(property))
            .ok_or_else(|| "The keyframe graph is no longer available".into())
    }

    pub(super) fn sync_controls(&mut self, tab: Option<usize>) -> Result<(), String> {
        let graphs = &mut self.inspector_state.graphs;
        let mut status = Ok(());
        let snapping = keyframe_model::graph_snapping(&self.session.preferences);
        if graphs
            .mounted
            .as_ref()
            .is_none_or(|(index, doc)| tab != *index || !doc.ptr_eq(&Rc::downgrade(&self.document)))
        {
            if graphs
                .mounted
                .as_ref()
                .is_some_and(|(index, _)| *index != tab)
            {
                graphs.settle();
            }
            let target = &self.document.target;
            self.inspector_state.families.clear();
            let mut fields = std::mem::take(&mut self.inspector_state.fields);
            let mut old = std::mem::take(&mut graphs.rows.active);
            let mut expressions = std::mem::take(&mut graphs.expressions.active);
            for (index, control) in tab
                .and_then(|i| self.document.categories.get(i))
                .into_iter()
                .flat_map(|c| c.controls())
                .enumerate()
                .filter(|(_, c)| c.visible)
            {
                if control.kind == ControlKind::FontFamilies {
                    let list: Vec<_> = serde_json::from_str(&control.value)
                        .expect("serialized inspector font families");
                    self.inspector_state.families.insert(
                        index,
                        shrimply_inspector_core::font_selector::normalized_families(&list),
                    );
                    continue;
                }
                let input = matches!(
                    control.kind,
                    ControlKind::Text | ControlKind::MultilineText | ControlKind::LayeredText
                );
                if !input && !control.layered.keyframes && !control.layered.expression {
                    continue;
                }
                let property = Rc::new(Property {
                    target: target.clone(),
                    control: control.clone(),
                });
                let matches = |p: &Property| property.same_control(p);
                if input {
                    let field = fields
                        .remove(&index)
                        .filter(|text| {
                            matches(&text.property)
                                && text.field.is_read_only() != control.value_editable()
                                && text.field.text() == control.value
                        })
                        .map(|text| text.field)
                        .unwrap_or_else(|| property::Text::entry(control));
                    self.inspector_state.fields.insert(
                        index,
                        property::Text {
                            property: property.clone(),
                            field,
                        },
                    );
                }
                if control.layered.expression {
                    let expression = if expressions
                        .get(&index)
                        .is_some_and(|expr| matches(&expr.property))
                    {
                        let mut expr = expressions.remove(&index).unwrap();
                        expr.property = property.clone();
                        if expr.field.editor.source() != control.layered.expression_source {
                            expr.field
                                .editor
                                .synchronize(control.layered.expression_source.clone());
                        }
                        expr
                    } else {
                        Expression::new(property.clone())
                    };
                    graphs.expressions.active.insert(index, expression);
                }
                let Some(source) = control
                    .scalar_graph
                    .as_ref()
                    .filter(|_| control.layered.keyframes)
                else {
                    continue;
                };
                // Retire a failed row like any other removed control. Finish the
                // entire reconciliation so stale captures cannot outlive a target.
                let model = match graph::graph_model(control, source) {
                    Ok(model) => model,
                    Err(error) => {
                        status = Err(error);
                        continue;
                    }
                };
                let row = if old.get(&index).is_some_and(|r| matches(&r.property)) {
                    let mut row = old.remove(&index).unwrap();
                    row.core.replace_active_graph(model);
                    row.property = property;
                    row
                } else {
                    Graph {
                        core: Core::single(shrimply_framegraph_nori::FrameGraphState::new(
                            model,
                            source.range,
                            source.frame_step,
                            source.playhead,
                        )),
                        plot: Rect::from_xywh(0., 0., 0., 0.),
                        property,
                        edit: Default::default(),
                    }
                };
                row.core.set_view(
                    source.range,
                    source.frame_step,
                    source.playhead,
                    snapping,
                    true,
                    control.kind == ControlKind::LayeredText,
                );
                graphs.rows.active.insert(index, row);
            }
            for (i, mut expr) in expressions {
                expr.focus(false);
                graphs.expressions.retire(i, expr);
            }
            for (i, mut row) in old {
                status = status.and(row.edit.cancel(&self.inspector));
                graphs.rows.retire(i, row);
                if graphs.capture.is_some_and(|(id, _)| id == i) {
                    graphs.capture = None;
                }
                if graphs.touch == Some(i) {
                    graphs.touch = None;
                }
                if graphs.hover == Some(i) {
                    graphs.hover = None;
                }
            }
            graphs.mounted = Some((tab, Rc::downgrade(&self.document)));
            graphs.playhead = None;
        } else if graphs.snapping != Some(snapping) {
            for row in graphs.rows.active.values() {
                row.core.set_snapping(snapping);
            }
        }
        graphs.snapping = Some(snapping);
        if !graphs.rows.active.is_empty() || !graphs.expressions.active.is_empty() {
            let time = self
                .inspector
                .current_keyframe_time(&self.document.target)?;
            if graphs.playhead.replace(time) != Some(time) {
                for row in graphs.rows.active.values() {
                    row.core.set_playhead(time);
                }
                for expr in graphs.expressions.active.values_mut() {
                    expr.refresh(&self.inspector);
                }
                self.layers.inspector.invalidate();
            }
        }
        status
    }
}

impl App {
    fn graph_rows(&mut self) -> Option<&mut Graphs> {
        let Screen::Editor(editor) = &mut self.screen else {
            return None;
        };
        Some(&mut editor.inspector_state.graphs)
    }

    fn graph_at(&self, point: Vec2) -> Option<usize> {
        match self.ui.controls.hit(point) {
            Some(Action::Graph(i)) if self.ui.no_overlay() => Some(i),
            _ => None,
        }
    }

    pub(super) fn graph_input(&mut self, i: usize, run: impl FnOnce(&Core, Rect) -> Input) -> bool {
        let Some(row) = self
            .graph_rows()
            .and_then(|graphs| graphs.rows.active.get(&i))
        else {
            return false;
        };
        let input = run(&row.core, row.plot);
        let handled = input.handled;
        let res = self.graph_result(i, input);
        self.report_err(res);
        handled
    }

    pub(super) fn graph_menu(
        &mut self,
        index: usize,
        property: &Property,
        menu: Menu,
    ) -> Result<(), String> {
        let editor = self.active_editor()?;
        let row = editor.graph_control(index, property)?;
        let control = &row.property.control;
        let target = &property.target;
        match menu {
            Menu::Key(key) => {
                self.graph_input(index, |core, _| core.key(key));
            }
            Menu::Interpolation(owner, value) => {
                let id = Interpolation::KEYFRAME
                    .iter()
                    .position(|&v| v == value)
                    .ok_or("Unknown interpolation")?;
                editor
                    .inspector
                    .set_control_interpolation(target, control, owner, id)?;
                row.core.set_interpolation(owner, value);
                editor.layers.inspector.invalidate();
            }
            Menu::Text(owner, value) => editor
                .inspector
                .set_control_text_interpolation(target, control, owner, value)?,
        }
        Ok(())
    }

    fn graph_result(&mut self, i: usize, input: Input) -> Result<(), String> {
        if input.focus {
            self.ui.controls.focus(Some(Action::Graph(i)));
            self.pane_focus = Some(Pane::Inspector);
        }
        let editor = self.active_editor()?;
        if input.redraw {
            editor.layers.inspector.invalidate();
        }
        let Some(row) = editor.inspector_state.graphs.rows.active.get_mut(&i) else {
            return Ok(());
        };
        let controller = &editor.inspector;
        let property = &row.property;
        let target = &property.target;
        let control = &property.control;
        let mut popup = None;
        let mut confirmation = None;
        let mut clipboard = Vec::new();
        for action in input.into_actions(row.core.active_component()) {
            row.edit
                .apply(controller, target, action.action, |action| {
                    let menu_item = |label: &str, menu, selected| {
                        Choice::new(
                            shrimply_i18n::text(label),
                            Command::Graph(i, property.clone(), menu),
                        )
                        .selected(selected)
                    };
                    match action {
                        Event::ContextMenuRequested { x, y, touch } => {
                            let items = FRAME_GRAPH_CONTEXT_ACTIONS
                                .iter()
                                .map(|a| menu_item(a.label, Menu::Key(a.key), false))
                                .collect();
                            popup = Some((x, y, items, touch));
                        }
                        Event::InterpolationRequested {
                            owner_id,
                            interpolation,
                            x,
                            y,
                            touch,
                        } => {
                            let items = Interpolation::KEYFRAME
                                .iter()
                                .map(|&v| {
                                    menu_item(
                                        v.label(),
                                        Menu::Interpolation(owner_id, v),
                                        v == interpolation,
                                    )
                                })
                                .collect();
                            popup = Some((x, y, items, touch));
                        }
                        Event::TextInterpolationRequested {
                            owner_id,
                            x,
                            y,
                            touch,
                        } => {
                            let menu = controller
                                .control_text_interpolation_menu(target, control, owner_id)?;
                            let items = menu
                                .values
                                .iter()
                                .zip(&menu.labels)
                                .map(|(value, label)| {
                                    menu_item(
                                        label,
                                        Menu::Text(
                                            owner_id,
                                            value.parse().expect("numeric text interpolation"),
                                        ),
                                        value == &menu.value,
                                    )
                                })
                                .collect();
                            popup = Some((x, y, items, touch));
                        }
                        Event::PasteRequested(time) => {
                            let property = property.clone();
                            let snapshot = controller.with_keyframe_clipboard_snapshot();
                            let project = Rc::downgrade(&editor.session.project);
                            clipboard.push(Request::ReadText(Box::new(move |app, text| {
                                if text.trim_end() != keyframe_model::KEYFRAME_CLIPBOARD_MARKER {
                                    return Ok(());
                                }
                                let editor = app.active_editor()?;
                                if !project.ptr_eq(&Rc::downgrade(&editor.session.project)) {
                                    return Ok(());
                                }
                                let row = editor.graph_control(i, &property)?;
                                let count = snapshot.paste_control_keyframes(
                                    &property.target,
                                    &row.property.control,
                                    time,
                                )?;
                                if let Some(text) = graph::confirmation(count, true) {
                                    app.status = text;
                                }
                                Ok(())
                            })));
                        }
                        Event::CopyRequested(times) => {
                            let count =
                                controller.copy_control_keyframes(target, control, &times)?;
                            if count > 0 {
                                clipboard.push(Request::Write(CopyText::Selection(
                                    keyframe_model::KEYFRAME_CLIPBOARD_MARKER.into(),
                                )));
                            }
                            confirmation = graph::confirmation(count, false);
                        }
                        event => controller.apply_control_graph_input(
                            target,
                            control,
                            event,
                            |moves, times| row.core.settle_key_moves(moves, times),
                        )?,
                    }
                    Ok(())
                })?;
        }
        if let Some((x, y, items, touch)) = popup {
            let at = row.plot.min + Vec2::new(x as f32, y as f32);
            self.context_menu(Action::Graph(i), at, items, touch);
        }
        for request in clipboard {
            self.submit_clipboard(request);
        }
        if let Some(text) = confirmation {
            self.status = text;
        }
        Ok(())
    }

    pub(super) fn graph_mouse(&mut self, point: Vec2, button: MouseButton, press: bool) -> bool {
        let Some(graphs) = self.graph_rows() else {
            return false;
        };
        if let Some((i, captured)) = graphs.capture {
            if !press && button == captured {
                graphs.capture = None;
                self.graph_input(i, |core, _| core.end_pointer());
            }
            return true;
        }
        if !press {
            return false;
        }
        let Some(i) = self.graph_at(point) else {
            return false;
        };
        let key = match button {
            MouseButton::Left => Button::Primary,
            MouseButton::Right => Button::Secondary,
            MouseButton::Middle => Button::Middle,
            _ => return false,
        };
        self.finish_edit(true);
        if key != Button::Secondary {
            self.graph_rows().unwrap().capture = Some((i, button));
        }
        let modifiers = FrameGraphModifiers {
            ctrl: self.primary(),
            shift: self.ui.modifiers.shift_key(),
            ..Default::default()
        };
        self.graph_input(i, |core, plot| {
            core.begin_pointer(key, position(plot, point), modifiers)
        })
    }

    pub(super) fn graph_motion(&mut self, point: Vec2) -> bool {
        let hit = self.graph_at(point);
        let Some(graphs) = self.graph_rows() else {
            return false;
        };
        if let Some((i, _)) = graphs.capture {
            self.graph_input(i, |core, plot| core.update_pointer(position(plot, point)));
            return true;
        }
        if hit != graphs.hover {
            self.leave_graph();
            self.graph_rows().unwrap().hover = hit;
        }
        if let Some(i) = hit {
            self.graph_input(i, |core, plot| {
                let p = position(plot, point);
                core.pointer_moved(p.x, p.y)
            });
        }
        false
    }

    pub(super) fn leave_graph(&mut self) {
        if let Some(i) = self.graph_rows().and_then(|g| g.hover.take()) {
            self.graph_input(i, |core, _| core.pointer_left());
        }
    }

    pub(super) fn cancel_graph(&mut self) -> bool {
        if let Some(i) = self
            .graph_rows()
            .and_then(|g| g.touch.take().or_else(|| g.capture.take().map(|(i, _)| i)))
        {
            self.graph_input(i, |core, _| {
                if core.touch_active() {
                    core.cancel_touch()
                } else {
                    core.cancel_pointer()
                }
            });
            return true;
        }
        false
    }

    pub(super) fn graph_scroll(
        &mut self,
        point: Vec2,
        delta: Vec2,
        input: FrameGraphScrollInput,
    ) -> bool {
        let Some(i) = self.graph_at(point) else {
            return false;
        };
        let wheel = matches!(input, FrameGraphScrollInput::Wheel);
        if !wheel && delta.y.abs() >= delta.x.abs() {
            return false;
        }
        let zoom = wheel && self.primary();
        self.graph_input(i, |core, plot| {
            core.scroll(
                -f64::from(delta.x),
                if wheel { -f64::from(delta.y) } else { 0. },
                position(plot, point),
                zoom,
                input,
            )
        })
    }

    pub(super) fn graph_trackpad_at(&mut self, i: usize, gesture: nori::input::TrackpadGesture) {
        self.graph_input(i, |core, plot| {
            let pos = position(plot, gesture.pointer);
            let mut handled = false;
            if (gesture.scale - 1.0).abs() > f64::EPSILON && gesture.scale > 0.0 {
                handled |= core.magnify(gesture.scale.ln(), pos);
            }
            if gesture.pan.x.abs() > f32::EPSILON {
                handled |= core.scroll(
                    -f64::from(gesture.pan.x),
                    0.0,
                    pos,
                    false,
                    FrameGraphScrollInput::Surface,
                );
            }
            handled
        });
    }

    pub(super) fn graph_touch(&mut self, mut change: TouchChange) -> bool {
        let Some(i) = self.graph_rows().and_then(|g| g.touch).or_else(|| {
            (change.phase == nori::input::TouchPhase::Begin)
                .then(|| self.graph_at(change.point))
                .flatten()
        }) else {
            return false;
        };
        if self.graph_rows().unwrap().touch.is_none() {
            self.finish_edit(true);
            self.ui.touch_scroll = Default::default();
        }
        self.graph_input(i, |core, plot| {
            let p = position(plot, change.point);
            change.point -= plot.min;
            core.touch(&[change], p)
        });
        if let Some(graphs) = self.graph_rows() {
            graphs.touch = graphs
                .rows
                .active
                .get(&i)
                .filter(|r| r.core.touch_active())
                .map(|_| i);
        }
        true
    }

    pub(super) fn poll_graph(&mut self) -> bool {
        let Some(i) = self.graph_rows().and_then(|g| {
            g.touch.filter(|i| {
                g.rows
                    .active
                    .get(i)
                    .is_some_and(|row| row.core.waiting_long_press())
            })
        }) else {
            return false;
        };
        self.graph_input(i, |core, plot| {
            core.poll_long_press(position(plot, plot.center()))
        })
    }

    pub(super) fn graph_key(&mut self, key: &winit::keyboard::Key) -> bool {
        use winit::keyboard::{Key as K, NamedKey::*};
        if *key == K::Named(Escape) && self.cancel_graph() {
            return true;
        }
        let Some(Action::Graph(i)) = self.ui.controls.focused() else {
            return false;
        };
        if !self.ui.no_overlay() {
            return false;
        }
        let command = match key {
            K::Named(Space) => Key::TogglePlayback,
            K::Named(ArrowLeft) => Key::PreviousFrame,
            K::Named(ArrowRight) => Key::NextFrame,
            K::Named(Home) => Key::Start,
            K::Named(End) => Key::End,
            K::Named(Delete | Backspace) => Key::Delete,
            K::Character(c) if self.primary() && c.eq_ignore_ascii_case("c") => Key::Copy,
            K::Character(c) if self.primary() && c.eq_ignore_ascii_case("v") => Key::Paste,
            K::Character(c) if matches!(c.as_str(), "+" | "=") => Key::ZoomIn,
            K::Character(c) if c == "-" => Key::ZoomOut,
            _ => return false,
        };
        self.graph_input(i, |core, _| core.key(command))
    }
}
