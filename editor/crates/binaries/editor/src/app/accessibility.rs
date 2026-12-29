use super::*;
use nori_ui::scrollbar::{self, Axis};
use nori_winit::accessibility::{self as access, Action as Request, ActionData, Node, Role, Tree};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Control(Action),
    Run(Action),
    Saturation,
    Scroll(&'static str),
    TextScroll(Action),
    Timeline(Axis),
    ExportProgress(usize),
    Pane(&'static str),
}

impl From<access::Event> for Event {
    fn from(event: access::Event) -> Self {
        Self::Accessibility(event)
    }
}

fn set_numeric_range(node: &mut Node, value: f64, min: f64, max: f64, step: f64) {
    node.set_numeric_value(value);
    node.set_min_numeric_value(min);
    node.set_max_numeric_value(max);
    node.set_numeric_value_step(step);
}

impl App {
    pub(super) fn update_accessibility(&mut self, scale: f32) {
        let origin = self.window_host().content_origin();
        let mut tree = std::mem::take(&mut self.ui.access_tree);
        let mut adapter = self.ui.access_adapter.take().expect("window accessibility");
        adapter.update_if_active(|| {
            let mut root = Node::new(Role::Window);
            root.set_label(
                self.ui
                    .dialog
                    .as_ref()
                    .map_or("Shrimply", Dialog::visible_title),
            );
            if let Screen::Revision(revision) = &self.screen {
                root.set_label(revision.title.as_str());
                root.set_read_only();
                if let Some(message) = &revision.error {
                    root.set_description(message.as_str());
                } else {
                    root.set_description(shrimply_i18n::text("Read Only").as_ref());
                }
            } else if let Some(dialog) = &self.ui.dialog
                && !dialog.message.is_empty()
            {
                root.set_description(dialog.message.as_str());
            }
            tree.update(root, scale, origin, |update| {
                self.accessible_panes(update);
                self.accessible_controls(update);
            })
        });
        self.ui.access_tree = tree;
        self.ui.access_adapter = Some(adapter);
    }

    fn accessible_panes(&mut self, update: &mut access::Update<'_, Key>) {
        let popup = self.popup_active();
        if !popup && let Some(form) = self.ui.dialog.as_ref().and_then(|d| d.form.as_ref()) {
            let mut status = Node::new(Role::Status);
            status.set_live(access::Live::Polite);
            status.set_label(form.feedback.as_str());
            update.push(
                Key::Pane("form-status"),
                status,
                form.feedback_bounds,
                false,
            );
        }
        if !popup && let Some(dialog) = &self.ui.dialog {
            let tracks = self
                .ui
                .nodes
                .iter()
                .filter(|(id, _, _)| *id == "dialog.progress");
            for (index, (row, &(_, _, bounds))) in dialog.export_rows.iter().zip(tracks).enumerate()
            {
                let mut node = Node::new(Role::ProgressIndicator);
                node.set_label(row.label.as_str());
                node.set_description(row.detail.as_str());
                if let Some(fraction) = row.fraction {
                    node.set_min_numeric_value(0.);
                    node.set_max_numeric_value(1.);
                    node.set_numeric_value(fraction);
                } else {
                    node.set_busy();
                }
                update.push(Key::ExportProgress(index), node, bounds, false);
            }
        }
        if !popup && self.ui.dialog.is_none() {
            for &(id, _, bounds) in &self.ui.nodes {
                let label = match id {
                    "preview" => "Preview",
                    "timeline" => "Timeline",
                    "scopes" => "Scopes",
                    "inspector" => "Inspector",
                    _ => continue,
                };
                let mut node = Node::new(Role::Pane);
                if id == "inspector"
                    && let Screen::Editor(editor) = &self.screen
                    && let Some(live) = &editor.inspector_state.performance
                {
                    node.set_label(shrimply_i18n::text("Performance").as_ref());
                    node.set_description(live.description());
                } else {
                    node.set_label(label);
                }
                update.push(Key::Pane(id), node, bounds, false);
                if id == "timeline"
                    && let Screen::Editor(editor) = &self.screen
                {
                    for bar in editor.timeline.scrollbars() {
                        if let Some((node, area)) =
                            scrollbar::accessible(bar, shrimply_i18n::text(label).as_ref())
                        {
                            update.push(
                                Key::Timeline(bar.axis),
                                node,
                                area.translated(bounds.min),
                                false,
                            );
                        }
                    }
                }
            }
        }
        for (name, list) in self.scroll_lists() {
            if let Some((node, area)) =
                scrollbar::accessible_list(list, shrimply_i18n::text(name).as_ref())
            {
                update.push(Key::Scroll(name), node, area, false);
            }
        }
    }

    fn accessible_controls(&self, update: &mut access::Update<'_, Key>) {
        let active_text = self.text_action();
        for target in self.ui.controls.targets().iter() {
            let mut node = target.accessible_node();
            let action = target.action;
            let mut focused = self.ui.controls.focused() == Some(action);
            match action {
                Action::Code(id) => {
                    if let Some(draft) = self.code_field(id) {
                        let text = draft.editor.input_text();
                        let selection = [draft.editor.anchor_utf16(), draft.editor.caret_utf16()]
                            .map(|offset| {
                                text[..ebi_editor::byte_at_utf16(text, offset)]
                                    .chars()
                                    .count()
                            });
                        update.text(&mut node, Key::Run(action), text, selection);
                    }
                }
                action if action.is_named_text() || Some(action) == active_text => {
                    if let Some(field) = self.text_field_for(Some(action)) {
                        if field.is_read_only() {
                            node.set_read_only();
                        }
                        update.text(
                            &mut node,
                            Key::Run(action),
                            &field.display_text(),
                            field.selection_chars(),
                        );
                        if let Some((node, area)) =
                            field.accessible_scrollbar(&target.label, target.bounds)
                        {
                            update.push(Key::TextScroll(action), node, area, false);
                        }
                    }
                }
                Action::Picker(PickerAction::Adjust(axis)) => {
                    if let Some(session) = self.ui.dialog.as_ref().and_then(|d| d.picker.as_ref()) {
                        let (value, max) = session.picker.range(axis);
                        set_numeric_range(&mut node, value.into(), 0., max.into(), 1.);
                        if axis == ColorSelection::Plane {
                            // AccessKit ranges have a single numeric value per node.
                            let mut saturation = node.clone();
                            saturation.set_label("Saturation");
                            saturation.set_numeric_value(session.picker.saturation().into());
                            update.push(
                                Key::Saturation,
                                saturation,
                                target.bounds,
                                focused && session.focus_saturation,
                            );
                            focused &= !session.focus_saturation;
                            node.set_label("Value");
                            node.set_description(
                                "Left and right adjust value. Up and down adjust saturation.",
                            );
                        }
                    }
                }
                Action::PaintSize => {
                    if let Some(size) = self.paint_size() {
                        set_numeric_range(
                            &mut node,
                            size.value.into(),
                            size.minimum.into(),
                            size.maximum.into(),
                            size.step.into(),
                        );
                    }
                }
                Action::Seek(player) => {
                    if let Some(transport) = self.transport(player) {
                        let (frame, end) = transport.frames();
                        set_numeric_range(&mut node, frame as f64, 0., end as f64, 1.);
                    }
                }
                _ => {}
            }
            update.push(Key::Control(action), node, target.bounds, focused);
        }
    }

    pub(super) fn accessibility(&mut self, event: access::Event, event_loop: &ActiveEventLoop) {
        if self.window().id() != event.window_id {
            return;
        }
        let access::WindowEvent::ActionRequested(request) = event.window_event else {
            self.ui.access_tree = Tree::default();
            return;
        };
        let Some(key) = self.ui.access_tree.key(request.target_node) else {
            return;
        };
        let action = match key {
            Key::Control(action) => action,
            Key::Scroll(name) => {
                if let Some((_, list)) = self.scroll_lists().find(|(id, _)| *id == name) {
                    scrollbar::adjust_list(list, &request);
                }
                return;
            }
            Key::TextScroll(action) => {
                if self.ui.has_target(action)
                    && let Some(field) = self.input_for(Some(action))
                    && field.adjust_scrollbar(&request)
                    && matches!(
                        action,
                        Action::InspectorText(_) | Action::ExpressionText(..)
                    )
                    && let Screen::Editor(editor) = &mut self.screen
                {
                    editor.layers.inspector.invalidate();
                }
                return;
            }
            Key::Timeline(axis) => {
                if self.ui.dialog.is_none()
                    && !self.popup_active()
                    && let Screen::Editor(editor) = &mut self.screen
                {
                    editor.timeline.adjust_scrollbar(axis, &request);
                }
                return;
            }
            Key::Saturation => Action::Picker(PickerAction::Adjust(ColorSelection::Plane)),
            _ => return,
        };
        if let Some(popup) = self.ui.active_dropdown_mut() {
            match action {
                Action::DropdownOption(i) if request.action == Request::Focus => {
                    popup.state.highlight(i)
                }
                Action::DropdownSearch => popup.state.highlighted = None,
                _ => {}
            }
        }
        if let Action::Picker(PickerAction::Adjust(axis)) = action
            && let Some(dialog) = &mut self.ui.dialog
        {
            let saturation = key == Key::Saturation;
            match request.action {
                Request::Focus => {
                    if let Some(session) = &mut dialog.picker {
                        session.focus_saturation = saturation;
                    }
                }
                Request::Increment | Request::Decrement => {
                    let increase = request.action == Request::Increment;
                    let direction = match (saturation, increase) {
                        (true, true) => nori::input::Key::ArrowUp,
                        (true, false) => nori::input::Key::ArrowDown,
                        (false, true) => nori::input::Key::ArrowRight,
                        (false, false) => nori::input::Key::ArrowLeft,
                    };
                    dialog.update_color(|p| p.arrow(axis, direction));
                    return;
                }
                Request::SetValue => {
                    if let Some(ActionData::NumericValue(value)) = request.data
                        && value.is_finite()
                    {
                        dialog.update_color(|p| {
                            if saturation {
                                p.set_saturation(value as f32)
                            } else {
                                p.set_value(axis, value as f32)
                            }
                        });
                    }
                    return;
                }
                _ => {}
            }
        }
        if matches!(
            request.action,
            Request::Focus
                | Request::SetValue
                | Request::ReplaceSelectedText
                | Request::SetTextSelection
        ) && self.text_action() != Some(action)
        {
            self.finish_number_edit(0);
            if self.ui.dialog.is_none() {
                self.finish_edit(true);
            }
            self.focus_inline(action, event_loop);
        }
        match request.action {
            Request::Focus => {
                self.reveal_control(action);
                self.ui.controls.focus(Some(action));
            }
            Request::Click => self.activate_control(action, event_loop),
            Request::Increment | Request::Decrement | Request::SetValue
                if action == Action::PaintSize =>
            {
                match (request.action, request.data) {
                    (Request::Increment, _) => self.step_paint_size(1),
                    (Request::Decrement, _) => self.step_paint_size(-1),
                    (_, Some(ActionData::NumericValue(v))) if v.is_finite() => {
                        self.set_paint_size(v as f32)
                    }
                    _ => (),
                }
            }
            Request::Increment | Request::Decrement | Request::SetValue
                if matches!(action, Action::Seek(_)) =>
            {
                let Action::Seek(player) = action else {
                    unreachable!()
                };
                if let Some(ActionData::NumericValue(frame)) = request.data
                    && frame.is_finite()
                    && let Some(transport) = self.transport(player)
                {
                    transport.seek_frame((frame.round() as u64).min(transport.frames().1));
                } else if request.action != Request::SetValue {
                    self.activate(
                        if request.action == Request::Increment {
                            Action::Next(player)
                        } else {
                            Action::Previous(player)
                        },
                        event_loop,
                    );
                }
            }
            Request::SetTextSelection | Request::SetValue | Request::ReplaceSelectedText
                if Some(action) == self.text_action()
                    || action.is_named_text()
                    || matches!(action, Action::Code(_)) =>
            {
                self.ui.controls.focus(Some(action));
                if request.action != Request::SetTextSelection
                    && self.text_field().is_some_and(TextField::is_read_only)
                {
                    return;
                }
                match request.data {
                    Some(ActionData::SetTextSelection(selection))
                        if self.ui.access_tree.key(selection.anchor.node)
                            == Some(Key::Run(action))
                            && selection.anchor.node == selection.focus.node =>
                    {
                        if matches!(action, Action::Code(_)) {
                            self.edit_code(|draft| {
                                let [anchor, focus] = [
                                    selection.anchor.character_index,
                                    selection.focus.character_index,
                                ]
                                .map(|end| {
                                    draft
                                        .editor
                                        .input_text()
                                        .chars()
                                        .take(end)
                                        .map(char::len_utf16)
                                        .sum()
                                });
                                draft.editor.select_utf16(anchor, focus);
                            });
                        } else if let Some(field) = self.input_field() {
                            field.select_chars(
                                selection.anchor.character_index,
                                selection.focus.character_index,
                            );
                        }
                    }
                    Some(ActionData::Value(value)) => {
                        if request.action == Request::SetValue && matches!(action, Action::Code(_))
                        {
                            self.edit_code(|draft| {
                                draft
                                    .editor
                                    .command(ebi_editor::Command::SelectAll, false, false);
                            });
                        } else if request.action == Request::SetValue
                            && let Some(field) = self.input_field()
                        {
                            field.select_all();
                        }
                        self.text(&value);
                        if request.action == Request::SetValue {
                            if matches!(action, Action::Property(..)) {
                                self.finish_edit(true);
                            } else if matches!(action, Action::Choice(_)) {
                                self.finish_number_edit(0);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
