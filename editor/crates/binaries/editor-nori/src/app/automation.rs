use super::*;
use crate::inspect::{self, Command as Request, Target};
use nori::input::{KeyboardEvent, TouchChange, TouchPhase};
use serde_json::{Value, json};
use winit::event::MouseButton;

pub(super) struct Waiter {
    window: WindowId,
    id: Value,
    selector: String,
    deadline: Instant,
}

impl App {
    pub(super) fn inspect(&mut self, event_loop: &ActiveEventLoop, request: inspect::Request) {
        if let Request::WaitFor {
            selector,
            timeout_ms,
        } = request.command
        {
            self.waiters.push(Waiter {
                window: self.window().id(),
                id: request.id,
                selector,
                deadline: Instant::now()
                    + Duration::from_millis(timeout_ms.unwrap_or(5_000).min(60_000)),
            });
            self.window().request_redraw();
        } else {
            let result = self.inspect_checked(event_loop, request.command);
            inspect::respond(request.id, result);
        }
    }

    pub(super) fn poll_waiters(&mut self, rendered: bool) {
        if self.waiters.is_empty() {
            return;
        }
        let now = Instant::now();
        for waiter in std::mem::take(&mut self.waiters) {
            if rendered
                && waiter.window == self.window().id()
                && let Some(bounds) = self.selector_bounds(&waiter.selector, false)
            {
                inspect::respond(
                    waiter.id,
                    Ok(json!({"id": waiter.selector, "bounds": rect(bounds)})),
                );
            } else if now >= waiter.deadline {
                inspect::respond(
                    waiter.id,
                    Err(format!("Timed out waiting for {:?}", waiter.selector)),
                );
            } else {
                self.waiters.push(waiter);
            }
        }
    }

    fn inspect_checked(
        &mut self,
        event_loop: &ActiveEventLoop,
        request: Request,
    ) -> Result<Value, String> {
        if self.ui.last_canvas.is_none() {
            self.redraw(event_loop);
        }
        match request {
            Request::WaitFor { .. } => unreachable!("waits are serviced by the event loop"),
            Request::Snapshot => {
                let mut nodes = self.ui.nodes.iter().map(|(id, role, bounds)| {
                    json!({"id": id, "role": role, "bounds": rect(*bounds)})
                }).collect::<Vec<_>>();
                nodes.extend(self.ui.controls.targets().iter().map(|target| {
                    json!({
                        "id": self.selector(target.action),
                        "role": match target.role { nori_ui::Role::Status=>"status", nori_ui::Role::GraphicsObject=>"canvas", nori_ui::Role::PasswordInput|nori_ui::Role::SearchInput|nori_ui::Role::MultilineTextInput|nori_ui::Role::TextInput => "textbox", nori_ui::Role::ListBoxOption => "option", nori_ui::Role::MenuItem => "menuitem", nori_ui::Role::MenuItemCheckBox => "menuitemcheckbox", nori_ui::Role::MenuItemRadio => "menuitemradio",nori_ui::Role::Tab=>"tab",nori_ui::Role::ComboBox=>"combobox",nori_ui::Role::Slider=>"slider",nori_ui::Role::Switch=>"switch",nori_ui::Role::RadioButton=>"radio",nori_ui::Role::CheckBox=>"checkbox", _ => "button" },
                        "name": target.label.as_ref(),
                        "busy": target.progress.is_some(),
                        "progress": match target.progress { Some(nori_ui::Progress::Fraction(value)) => Some(value), _ => None },
                        "tooltip": target.tooltip.as_deref(),
                        "selected": target.selected,
                        "disabled": target.disabled && target.role != nori_ui::Role::Status,
                        "focused": self.ui.controls.focused() == Some(target.action),
                        "bounds": rect(target.bounds),
                    })
                }));
                let dialog_message = self.ui.dialog.as_ref().map(|dialog| &dialog.message);
                let state = match &self.screen {
                    Screen::Launcher(_) => "launcher",
                    Screen::Loading(_) => "loading",
                    Screen::Editor(_) => "editor",
                    Screen::Revision(_) => "revision",
                };
                let size = self.logical_size();
                let player = match self.transport(Player::Main) {
                    Some(transport) => {
                        let snapshot = player_state::snapshot(transport.state);
                        Some(json!({
                            "playing": snapshot.playing,
                            "frame": snapshot.position.as_frame(snapshot.frame_rate),
                            "total_frames": snapshot.duration.as_frame(snapshot.frame_rate),
                        }))
                    }
                    _ => None,
                };
                let gpu = self.gpu.as_ref().map(|gpu| {
                    json!({
                        "adapter": gpu.adapter.name,
                        "backend": format!("{:?}", gpu.adapter.backend),
                        "device_type": format!("{:?}", gpu.adapter.device_type),
                    })
                });
                let text_entry = self.text_field()
                    .map(|input| {
                        let selection = input.display_selection();
                        json!({"text": input.display_text(),"composing":input.composing(),"caret":input.caret_bounds().map(rect), "selection_bytes": [selection.start, selection.end]})
                    }).or_else(||self.focused_code().map(|draft| {
                        let editor = &draft.editor;
                        let text = editor.input_text();
                        let selection = editor.selection_utf16();
                        let selection_bytes = [selection.start, selection.end].map(|offset| ebi_editor::byte_at_utf16(text, offset));
                        json!({"text": text, "composing": editor.composition_utf16().is_some(), "caret": rect(draft.caret), "selection_bytes": selection_bytes})
                    }));
                let preview_focus = if let Screen::Editor(editor) = &self.screen {
                    shrimply_editor_state::preview_focus::snapshot(&editor.session.preview_focus)
                        .map(|f| json!({"section":f.card_key,"facet":f.target.facet().as_str()}))
                } else {
                    None
                };
                let layers = self.ui.controls.layer_stats();
                Ok(json!({
                    "layers": {"recorded":layers.recorded, "reused":layers.reused},
                    "screen": state,"auto_scroll":self.ui.gesture.auto_scroll().is_some(), "gpu": gpu, "theme": self.appearance().style.label(), "dark": self.appearance().dark(), "size": [size.x, size.y],
                    "pointer_locked":self.ui.gesture.pointer_lock().is_some(),
                    "software_cursor": match &self.screen {Screen::Editor(editor)=>editor.timeline.software_cursor_position().map(|p|p.to_array()), _=>None},
                    "window_inset": self.window_host().inset(),
                    "frame_size": self.ui.last_canvas.as_ref().map(|(canvas, _)| canvas.size()),
                    "dialog": self.ui.dialog.as_ref().map(Dialog::visible_title), "dialog_message": dialog_message, "status": match &self.screen {
                        Screen::Loading(loading) => loading.status.as_str(),
                        _ => self.ui.toasts.current().unwrap_or_default(),
                    },
                    "player": player, "preview_focus":preview_focus, "nodes": nodes, "text_entry": text_entry,
                }))
            }
            Request::Move { target } => {
                self.motion(self.target(target)?);
                self.redraw(event_loop);
                Ok(Value::Null)
            }
            Request::Click {
                target,
                secondary,
                middle,
                clicks,
            } => {
                self.motion(self.target(target)?);
                let button = if middle {
                    MouseButton::Middle
                } else if secondary {
                    MouseButton::Right
                } else {
                    MouseButton::Left
                };
                for _ in 0..clicks.clamp(1, 3) {
                    self.mouse(event_loop, button, true, false);
                    self.redraw(event_loop);
                    self.mouse(event_loop, button, false, false);
                    self.redraw(event_loop);
                }
                Ok(Value::Null)
            }
            Request::Drag {
                target,
                delta,
                touch,
                middle,
            } => {
                let start = self.target(target)?;
                let delta = Vec2::from_array(delta);
                let button = if middle {
                    MouseButton::Middle
                } else {
                    MouseButton::Left
                };
                let step = |app: &mut Self, point: Vec2, phase| {
                    if touch {
                        app.touch(
                            TouchChange {
                                id: 0,
                                point,
                                phase,
                            },
                            event_loop,
                        );
                    } else {
                        match phase {
                            TouchPhase::Begin => {
                                app.motion(point);
                                app.mouse(event_loop, button, true, false);
                            }
                            TouchPhase::Move => app.motion(point),
                            TouchPhase::End => app.mouse(event_loop, button, false, false),
                            TouchPhase::Cancel => {}
                        }
                    }
                    app.redraw(event_loop);
                };
                step(self, start, TouchPhase::Begin);
                for index in 1..=4 {
                    step(self, start + delta * (index as f32 / 4.0), TouchPhase::Move);
                }
                step(self, start + delta, TouchPhase::End);
                Ok(Value::Null)
            }
            Request::Scroll { target, delta } => {
                self.motion(self.target(target)?);
                self.scroll_pixels(Vec2::from_array(delta), TouchPhase::Move);
                self.redraw(event_loop);
                Ok(Value::Null)
            }
            Request::Press { key } => {
                let event: KeyboardEvent = key
                    .parse()
                    .map_err(|_| format!("Unknown automation key {key:?}"))?;
                let previous = std::mem::replace(&mut self.ui.modifiers, event.modifiers);
                self.key(event_loop, event, None);
                self.ui.modifiers = previous;
                self.redraw(event_loop);
                Ok(Value::Null)
            }
            Request::Preedit { .. } | Request::Type { .. } => {
                if !self.accepts_text() {
                    return Err("No active text input".into());
                }
                self.ime(match request {
                    Request::Preedit { text, cursor } => winit::event::Ime::Preedit(text, cursor),
                    Request::Type { text } => winit::event::Ime::Commit(text),
                    _ => unreachable!(),
                });
                self.redraw(event_loop);
                Ok(Value::Null)
            }
            Request::Screenshot { path, crop } => {
                let (canvas, clear) = self
                    .ui
                    .last_canvas
                    .as_ref()
                    .ok_or("No frame has been rendered")?;
                let region = if let Some(crop) = crop {
                    let bounds = match crop {
                        Target::Selector(selector) => self
                            .selector_bounds(&selector, true)
                            .ok_or_else(|| format!("No Nori node with selector {selector:?}"))?,
                        Target::Coordinates([x, y, w, h]) => Rect::from_xywh(x, y, w, h),
                    };
                    let origin = self.window_host().content_origin();
                    let scale = self.window().scale_factor() as f32;
                    let min = (bounds.min + origin) * scale;
                    let max = (bounds.max + origin) * scale;
                    if !min.is_finite() || !max.is_finite() || !min.cmplt(max).all() {
                        return Err(
                            "Screenshot crop must have finite bounds and positive size".into()
                        );
                    }
                    ika::gpu::canvas::region_for_size(
                        canvas.size(),
                        nori_ui::canvas::ika_rect(Rect { min, max }),
                    )
                    .ok_or("Screenshot crop is outside the frame")?
                } else {
                    ika::gpu::scene::Region::full(canvas.size())
                };
                let rgba = canvas.read_straight_rgba_region(*clear, region)?;
                let [width, height] = region.size;
                let image = shrimply_preview_render_core::capture::RgbaFrame::from_dimensions(
                    width, height, rgba,
                )?;
                std::fs::write(&path, image.png()?).map_err(|error| error.to_string())?;
                Ok(json!({"path": path, "width": width, "height": height, "origin": region.origin}))
            }
            Request::Close => {
                self.close(event_loop)?;
                Ok(Value::Null)
            }
        }
    }

    fn target(&self, target: Target) -> Result<Vec2, String> {
        let position = match target {
            Target::Coordinates(point) => Vec2::from_array(point),
            Target::Selector(selector) => self
                .selector_bounds(&selector, false)
                .ok_or_else(|| format!("No enabled Nori node with selector {selector:?}"))?
                .center(),
        };
        if !position.is_finite()
            || !(Rect::from_min_size(Vec2::ZERO, self.logical_size()).contains(position)
                || self
                    .ui
                    .dropdown
                    .as_ref()
                    .and_then(|popup| popup.state.bounds)
                    .is_some_and(|bounds| bounds.contains(position)))
        {
            return Err("Point is outside the Nori window".into());
        }
        Ok(position)
    }

    fn selector_bounds(&self, selector: &str, include_inactive: bool) -> Option<Rect> {
        self.ui
            .controls
            .targets()
            .iter()
            .find_map(|target| {
                ((include_inactive || !target.disabled) && self.selector(target.action) == selector)
                    .then_some(target.bounds)
            })
            .or_else(|| {
                self.ui.nodes.iter().find_map(|(id, _, bounds)| {
                    (*id == selector
                        && (include_inactive
                            || self.ui.dialog.is_none()
                            || id.starts_with("dialog.")))
                    .then_some(*bounds)
                })
            })
    }

    fn selector(&self, action: Action) -> String {
        match action {
            Action::Window(window::Command::Close) => "button.close".into(),
            Action::Window(window::Command::Minimize) => "button.minimize".into(),
            Action::Window(window::Command::Maximize) => "button.maximize".into(),
            Action::Project(index) | Action::ProjectOptions(index) => {
                let prefix = if action == Action::Project(index) {
                    "project"
                } else {
                    "project-options"
                };
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.model.project(index)
                {
                    return format!("{prefix}.{}", entry.key());
                }
                format!("{prefix}.{index}")
            }
            Action::Source(index) => format!("source.{index}"),
            Action::Picker(PickerAction::Palette(i)) => format!("picker.palette.{i}"),
            Action::Picker(PickerAction::Recent(i)) => format!("picker.recent.{i}"),
            Action::Picker(PickerAction::Adjust(axis)) => format!("picker.{axis:?}").to_lowercase(),
            #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
            Action::SampleScreen => "picker.screen".into(),
            Action::ResetColor => "picker.reset".into(),
            Action::Entry if self.ui.dialog.is_some() => "dialog.input".into(),
            Action::Entry => "project.rename".into(),
            Action::Search => "search.projects".into(),
            Action::InspectorText(index) => self.inspector_control(index).map_or_else(
                || format!("property.{index}"),
                |control| format!("property.{}", control.path),
            ),
            Action::Property(index, axis) => self.inspector_control(index).map_or_else(
                || format!("property.{index}.{axis}"),
                |control| {
                    if control.kind.is_modifier_menu() {
                        if axis == 0 {
                            "inspector.add-modifier"
                        } else {
                            "inspector.paste-modifiers"
                        }
                        .into()
                    } else if control.path.is_empty() {
                        format!("property.{index}.{axis}")
                    } else if axis != 0 || control.kind.is_vector() || !control.icons.is_empty() {
                        format!("property.{}.{axis}", control.path)
                    } else {
                        format!("property.{}", control.path)
                    }
                },
            ),
            Action::CurvePoint(i) => format!("inspector.curve.point.{i}"),
            Action::EqPlot(i) => format!("inspector.eq.{i}.plot"),
            Action::EqBand(i, band) => format!("inspector.eq.{i}.band.{band}"),
            Action::ColorGrading(i, _) => format!("inspector.color_grading.{i}"),
            Action::Animation(i, _)
            | Action::Graph(i)
            | Action::GraphCommand(i, _)
            | Action::Code(CodeId::Expression(i))
            | Action::ExpandExpression(i)
            | Action::ExpressionText(i, _) => {
                use crate::framegraph::FrameGraphCommand::*;
                let part = match action {
                    Action::Animation(_, toggle) => toggle.action(),
                    Action::GraphCommand(_, PreviousKey) => "previous",
                    Action::GraphCommand(_, ToggleKey) => "toggle",
                    Action::GraphCommand(_, NextKey) => "next",
                    Action::Code(_) => "source",
                    Action::ExpandExpression(_) => "expand",
                    Action::ExpressionText(_, ResultText::Output) => "output",
                    Action::ExpressionText(_, ResultText::Diagnostic) => "diagnostic",
                    _ => "plot",
                };
                self.inspector_control(i).map_or_else(
                    || format!("graph.{i}.{part}"),
                    |c| format!("graph.{}.{part}", c.path),
                )
            }
            Action::Scope(mode) => format!("scopes.tab.{mode:?}"),
            Action::CopyConsole => "scopes.console.copy".into(),
            Action::ClearConsole => "scopes.console.clear".into(),
            Action::ScopeMenu => "scopes.mode".into(),
            Action::PickElement => "scopes.pick".into(),
            Action::SelectElement(i, nori_ui::tree_view::RowPart::Open) => {
                format!("scopes.element.{i}")
            }
            Action::SelectElement(i, nori_ui::tree_view::RowPart::Close) => {
                format!("scopes.element.{i}.close")
            }
            Action::FoldElement(i) => format!("scopes.fold.{i}"),
            Action::ToggleControlTree(i) => format!("inspector.control_tree.{i}"),
            Action::InspectNode(i) => format!("inspector.tree.{i}"),
            Action::SelectInspectNode(i) => format!("inspector.tree.select.{i}"),
            Action::ExpandSection(i) => format!("inspector.section.{i}"),
            Action::Section(i, command) => {
                use shrimply_inspector_core::HeaderCommand::*;
                match command {
                    Reset => format!("inspector.reset.{i}"),
                    Toggle => format!("inspector.toggle.{i}"),
                    ButtonToggle => format!("inspector.mask.{i}"),
                    Action(j) => format!("inspector.action.{i}.{j}"),
                }
            }
            Action::LockComponents(i) => format!("inspector.lock.{i}"),
            Action::Paint(tool) => format!("paint.{}", tool.id()),
            Action::PaintSize => "paint.scale".into(),
            Action::Seek(Player::Waveform) => "inspector.waveform".into(),
            Action::Play(player)
            | Action::Next(player)
            | Action::Previous(player)
            | Action::Seek(player) => {
                let prefix = if player == Player::Main {
                    "button"
                } else {
                    "inspector"
                };
                let verb = match action {
                    Action::Play(_) => "play",
                    Action::Previous(_) => "previous",
                    Action::Next(_) => "next",
                    _ => "seek",
                };
                format!("{prefix}.{verb}")
            }
            Action::EbiPreview(false) => "inspector.ebi.code".into(),
            Action::EbiPreview(true) => "inspector.ebi.preview".into(),
            Action::InspectInfo => "inspector.info".into(),
            Action::Code(CodeId::Script) => "inspector.code".into(),
            Action::DiscardScript => "inspector.code.discard".into(),
            Action::Category(tab) => {
                format!("inspector.category.{tab}")
            }
            Action::Tool(index) => format!(
                "timeline.{}",
                shrimply_timeline_nori::TimelineTool::ALL[index]
                    .description()
                    .id
            ),
            Action::Field(index) => format!("dialog.field.{index}"),
            Action::SubmitForm => "dialog.submit".into(),
            Action::Nearby => "dialog.nearby".into(),
            Action::FontFamily(i, action) => format!("font-family.{i}.{action:?}").to_lowercase(),
            Action::Font(index) => format!("font.{index}"),
            Action::Choice(index) => {
                if let Some(choice) = self
                    .ui
                    .dialog
                    .as_ref()
                    .and_then(|dialog| dialog.choices.get(index))
                {
                    if let Some(selector) = &choice.selector {
                        return format!("dialog.{selector}");
                    }
                    let key = match &choice.action {
                        Command::Settings(page) => page.id().into(),
                        Command::ThemeColor => "theme-color".into(),
                        Command::Project(action) => action.id().into(),
                        Command::Timeline(action) => action.id().into(),
                        _ => format!("{index}"),
                    };
                    format!("dialog.{key}")
                } else {
                    format!("dialog.{index}")
                }
            }
            Action::SettingsBack => "dialog.back".into(),
            Action::Dismiss => "dialog.dismiss".into(),
            Action::DropdownSearch => "dropdown.search".into(),
            Action::DropdownOption(index) => self
                .ui
                .dropdown
                .as_ref()
                .and_then(|popup| popup.choices.get(index))
                .and_then(|choice| choice.selector.as_deref())
                .map_or_else(
                    || format!("dropdown.{index}"),
                    |name| format!("dropdown.{name}"),
                ),
            _ => {
                let mut name = "button.".to_string();
                for (index, character) in format!("{action:?}").chars().enumerate() {
                    if index > 0 && character.is_ascii_uppercase() {
                        name.push('-');
                    }
                    name.push(character.to_ascii_lowercase());
                }
                name
            }
        }
    }
}

fn rect(rect: Rect) -> [f32; 4] {
    [rect.left(), rect.top(), rect.width(), rect.height()]
}
