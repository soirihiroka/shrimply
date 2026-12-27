//! Keep graph navigation and selection bound to a specific inspector timeline.
use super::clipboard::{CopyText, Request};
use super::shortcuts::register;
use super::*;
use crate::editor::expression::Expression;
use nori::input::shortcut::Handler::Sync;
use nori::input::{
    PointerButton, PointerEvent, PointerInput, ScrollUnit, TouchChange, TouchPhase,
    TransformGesture,
};
use nori_ui::layout::RevealedList;
use panko_core::Time;
use panko_interpolation::Interpolation;
use shrimply_inspector_core::InspectorDocument;
use shrimply_inspector_core::{
    ControlKind, InspectorGraphEdit, document::graph, keyframe_model, same_graph_control,
};
use shrimply_keyframe_graph_nori::{
    FrameGraphAction as Event, FrameGraphInputResult as Input, FrameGraphKey as Key,
    FrameGraphState,
};
use std::rc::Weak;
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct Graphs {
    pub rows: RevealedList<usize, Graph>,
    pub expressions: RevealedList<usize, Expression>,
    mounted: Option<(Option<usize>, Weak<InspectorDocument>)>,
    capture: Option<(usize, PointerButton)>,
    touch: Option<usize>,
    hover: Option<usize>,
    playhead: Option<Time>,
}

pub(crate) struct Graph {
    pub state: FrameGraphState,
    property: Rc<Property>,
    edit: InspectorGraphEdit,
}

#[derive(Clone)]
pub(super) enum Menu {
    Key(Key),
    ResetAtPlayhead,
    ClearKeyframes,
    Interpolation(Uuid, Interpolation),
    Text(Uuid, usize),
}

impl Property {
    pub(super) fn same_control(&self, other: &Self) -> bool {
        self.target == other.target
            && same_graph_control(&self.control, &other.control)
            && self.control.speech == other.control.speech
    }
}

impl Graphs {
    pub fn settle(&mut self) {
        self.rows.settle();
        self.expressions.settle();
    }

    fn control(&mut self, index: usize, property: &Property) -> Result<&mut Graph, String> {
        self.rows
            .active
            .get_mut(&index)
            .filter(|row| row.property.same_control(property))
            .ok_or_else(|| "The keyframe graph is no longer available".into())
    }
}

impl Editor {
    pub(super) fn sync_controls(&mut self, tab: Option<usize>) -> Result<(), String> {
        let graphs = &mut self.inspector_state.graphs;
        let mut status = Ok(());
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
                        let editor = &mut expr.field.widget.editor;
                        if editor.source() != control.layered.expression_source {
                            editor.synchronize(control.layered.expression_source.clone());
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
                let mut row = if old.get(&index).is_some_and(|r| matches(&r.property)) {
                    let mut row = old.remove(&index).unwrap();
                    row.state.replace_graph(
                        model,
                        source.range,
                        source.frame_step,
                        source.playhead,
                    );
                    row.property = property;
                    row
                } else {
                    Graph {
                        state: FrameGraphState::new(
                            model,
                            source.range,
                            source.frame_step,
                            source.playhead,
                            self.graph_snap_radius.clone(),
                        ),
                        property,
                        edit: Default::default(),
                    }
                };
                row.state
                    .set_text_interpolation(control.kind == ControlKind::LayeredText);
                graphs.rows.active.insert(index, row);
            }
            for (i, mut expr) in expressions {
                expr.focus(false, &self.inspector);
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
        }
        if !graphs.rows.active.is_empty() || !graphs.expressions.active.is_empty() {
            let time = self
                .inspector
                .current_keyframe_time(&self.document.target)?;
            if graphs.playhead.replace(time) != Some(time) {
                for row in graphs.rows.active.values_mut() {
                    row.state.set_playhead(time);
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

    pub(super) fn graph_at(&self, point: Vec2) -> Option<usize> {
        match self.ui.controls.hit(point) {
            Some(Action::Graph(i)) if self.ui.no_overlay() => Some(i),
            _ => None,
        }
    }

    pub(super) fn graph_input(
        &mut self,
        i: usize,
        run: impl FnOnce(&mut FrameGraphState) -> Input,
    ) -> bool {
        let Some(row) = self
            .graph_rows()
            .and_then(|graphs| graphs.rows.active.get_mut(&i))
        else {
            return false;
        };
        let input = run(&mut row.state);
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
        let row = editor.inspector_state.graphs.control(index, property)?;
        let control = &row.property.control;
        let target = &property.target;
        match menu {
            Menu::Key(key) => {
                self.graph_input(index, |core| core.key(key));
            }
            Menu::ResetAtPlayhead => {
                editor
                    .inspector
                    .reset_control_at_playhead(target, control)?;
            }
            Menu::ClearKeyframes => {
                editor
                    .inspector
                    .set_control_keyframes(target, control, false)?;
            }
            Menu::Interpolation(owner, value) => {
                let id = Interpolation::KEYFRAME
                    .iter()
                    .position(|&v| v == value)
                    .ok_or("Unknown interpolation")?;
                editor
                    .inspector
                    .set_control_interpolation(target, control, owner, id)?;
                row.state.set_interpolation(owner, value);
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
        if input.actions.is_empty() {
            return Ok(());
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
        for action in input.actions {
            row.edit.apply(controller, target, action, |action| {
                let menu_item = |label: &str, menu, selected| {
                    Choice::new(
                        shrimply_i18n::text(label),
                        Command::Graph(i, property.clone(), menu),
                    )
                    .selected(selected)
                };
                match action {
                    Event::ContextMenuRequested { point, touch } => {
                        let mut items: Vec<_> = [
                            ("Copy keyframes", Key::Copy),
                            ("Paste keyframes", Key::Paste),
                            ("Delete keyframes", Key::Delete),
                        ]
                        .into_iter()
                        .map(|(label, key)| menu_item(label, Menu::Key(key), false))
                        .collect();
                        items.push(menu_item(
                            "Reset at playhead (keep keyframes)",
                            Menu::ResetAtPlayhead,
                            false,
                        ));
                        items.push(menu_item(
                            "Clear all keyframes (keep value)",
                            Menu::ClearKeyframes,
                            false,
                        ));
                        items.extend(
                            [("Zoom In", Key::ZoomIn), ("Zoom Out", Key::ZoomOut)]
                                .into_iter()
                                .map(|(label, key)| menu_item(label, Menu::Key(key), false)),
                        );
                        popup = Some((point, items, touch, true));
                    }
                    Event::InterpolationRequested {
                        owner_id,
                        interpolation,
                        point,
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
                        popup = Some((point, items, touch, false));
                    }
                    Event::TextInterpolationRequested {
                        owner_id,
                        point,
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
                        popup = Some((point, items, touch, false));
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
                            let row = editor.inspector_state.graphs.control(i, &property)?;
                            let count = snapshot.paste_control_keyframes(
                                &property.target,
                                &row.property.control,
                                time,
                            )?;
                            if let Some(text) = graph::confirmation(count, true) {
                                app.ui.toasts.push(text);
                            }
                            Ok(())
                        })));
                    }
                    Event::CopyRequested(times) => {
                        let count = controller.copy_control_keyframes(target, control, &times)?;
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
                        |moves, times| row.state.settle_key_moves(moves, times),
                    )?,
                }
                Ok(())
            })?;
        }
        if let Some((at, items, touch, is_context_menu)) = popup {
            if is_context_menu {
                self.context_menu(Action::Graph(i), at, items, touch);
            } else {
                self.present_dropdown_at(
                    MenuAnchor::Context(at, Some(Action::Graph(i))),
                    items,
                    touch,
                );
            }
        }
        for request in clipboard {
            self.submit_clipboard(request);
        }
        if let Some(text) = confirmation {
            self.ui.toasts.push(text);
        }
        Ok(())
    }

    pub(super) fn graph_mouse(&mut self, point: Vec2, button: PointerButton, press: bool) -> bool {
        let input = PointerInput {
            button,
            ..PointerInput::new(point, self.ui.modifiers)
        };
        let Some(graphs) = self.graph_rows() else {
            return false;
        };
        if let Some((i, captured)) = graphs.capture {
            if !press && button == captured {
                graphs.capture = None;
                self.graph_input(i, |core| core.pointer_event(PointerEvent::End(input)));
            }
            return true;
        }
        if !press {
            return false;
        }
        let Some(i) = self.graph_at(point) else {
            return false;
        };
        self.finish_edit(true);
        if button != PointerButton::Secondary {
            self.graph_rows().unwrap().capture = Some((i, button));
        }
        self.graph_input(i, |core| core.pointer_event(PointerEvent::Begin(input)))
    }

    pub(super) fn graph_motion(&mut self, point: Vec2) -> bool {
        let hit = self.graph_at(point);
        let modifiers = self.ui.modifiers;
        let Some(graphs) = self.graph_rows() else {
            return false;
        };
        if let Some((i, button)) = graphs.capture {
            let input = PointerInput {
                button,
                ..PointerInput::new(point, modifiers)
            };
            self.graph_input(i, |core| core.pointer_event(input.event(TouchPhase::Move)));
            return true;
        }
        if hit != graphs.hover {
            self.leave_graph();
            self.graph_rows().unwrap().hover = hit;
        }
        if let Some(i) = hit {
            let input = PointerInput::new(point, modifiers);
            self.graph_input(i, |core| core.pointer_event(PointerEvent::Hover(input)));
        }
        false
    }

    pub(super) fn leave_graph(&mut self) {
        if let Some(i) = self.graph_rows().and_then(|g| g.hover.take()) {
            self.graph_input(i, |core| core.pointer_event(PointerEvent::Leave));
        }
    }

    pub(super) fn cancel_graph(&mut self) -> bool {
        if let Some(i) = self
            .graph_rows()
            .and_then(|g| g.touch.take().or_else(|| g.capture.take().map(|(i, _)| i)))
        {
            self.graph_input(i, FrameGraphState::cancel);
            return true;
        }
        false
    }

    pub(super) fn graph_scroll(&mut self, point: Vec2, delta: Vec2, unit: ScrollUnit) -> bool {
        let Some(i) = self.graph_at(point) else {
            return false;
        };
        let input = PointerInput::new(point, self.ui.modifiers);
        self.graph_input(i, |core| {
            core.pointer_event(PointerEvent::Scroll {
                input,
                delta: -delta,
                unit,
            })
        })
    }

    pub(super) fn graph_transform(&mut self, i: usize, gesture: TransformGesture) {
        self.graph_input(i, |core| core.transform(gesture));
    }

    pub(super) fn graph_touch(&mut self, change: TouchChange) -> bool {
        let Some(i) = self.graph_rows().and_then(|g| g.touch).or_else(|| {
            (change.phase == TouchPhase::Begin)
                .then(|| self.graph_at(change.point))
                .flatten()
        }) else {
            return false;
        };
        if self.graph_rows().unwrap().touch.is_none() {
            self.finish_edit(true);
            self.ui.touch_scroll = Default::default();
        }
        self.graph_input(i, |core| core.touch(change));
        if let Some(graphs) = self.graph_rows() {
            graphs.touch = graphs
                .rows
                .active
                .get(&i)
                .filter(|r| r.state.touch_active())
                .map(|_| i);
        }
        true
    }

    pub(super) fn poll_graph(&mut self) -> bool {
        let Some(i) = self.graph_rows().and_then(|g| g.touch) else {
            return false;
        };
        self.graph_input(i, FrameGraphState::poll_long_press)
    }
}

register! { Graph {
    GRAPH_COPY ("graph-copy", "Copy keyframes"): ["Primary+C"] => Sync(|app, _| app.graph_command(Key::Copy));
    GRAPH_PASTE ("graph-paste", "Paste keyframes"): ["Primary+V"] => Sync(|app, _| app.graph_command(Key::Paste));
    GRAPH_DELETE ("graph-delete", "Delete keyframes"): ["Delete", "Backspace"] => Sync(|app, _| app.graph_command(Key::Delete));
    GRAPH_TOGGLE_KEY ("graph-toggle-key", "Toggle keyframe"): [] once => Sync(|app, _| app.graph_command(Key::ToggleKey));
    GRAPH_LINEAR ("graph-linear", "Linear interpolation"): [] once => Sync(|app, _| app.graph_command(Key::SetInterpolation(Interpolation::Linear)));
    GRAPH_EASE_OUT ("graph-ease-out", "Ease out (Cubic In)"): [] once => Sync(|app, _| app.graph_command(Key::SetInterpolation(Interpolation::CubicIn)));
    GRAPH_EASE_IN ("graph-ease-in", "Ease in (Cubic Out)"): [] once => Sync(|app, _| app.graph_command(Key::SetInterpolation(Interpolation::CubicOut)));
    GRAPH_EASE_IN_OUT ("graph-ease-in-out", "Ease in and out (Cubic In Out)"): [] once => Sync(|app, _| app.graph_command(Key::SetInterpolation(Interpolation::CubicInOut)));
    GRAPH_START ("graph-start", "Go to clip start"): ["Home"] => Sync(|app, _| app.graph_command(Key::Start));
    GRAPH_END ("graph-end", "Go to clip end"): ["End"] => Sync(|app, _| app.graph_command(Key::End));
    GRAPH_ZOOM_IN ("graph-zoom-in", "Zoom in"): ["+", "="] => Sync(|app, _| app.graph_command(Key::ZoomIn));
    GRAPH_ZOOM_OUT ("graph-zoom-out", "Zoom out"): ["-"] => Sync(|app, _| app.graph_command(Key::ZoomOut));
}}

impl App {
    pub(super) fn graph_command(&mut self, key: Key) {
        if let Some(Action::Graph(i)) = self.ui.controls.focused() {
            self.graph_input(i, |state| state.key(key));
        }
    }
}
