use super::*;
use crate::inspect::{self, Command as Request, Target};
use serde_json::{Value, json};
use winit::{
    dpi::PhysicalPosition,
    event::{MouseButton, MouseScrollDelta},
    keyboard::{Key, NamedKey},
};

impl App {
    pub(super) fn inspect(&mut self, event_loop: &ActiveEventLoop, request: inspect::Request) {
        let result = self.inspect_checked(event_loop, request.command);
        inspect::respond(request.id, result);
    }

    fn inspect_checked(
        &mut self,
        event_loop: &ActiveEventLoop,
        request: Request,
    ) -> Result<Value, String> {
        if self.last_canvas.is_none() {
            self.redraw();
        }
        match request {
            Request::Snapshot => {
                let mut nodes = self.nodes.iter().map(|(id, role, bounds)| {
                    json!({"id": id, "role": role, "bounds": rect(*bounds)})
                }).collect::<Vec<_>>();
                nodes.extend(self.controls.targets().iter().map(|target| {
                    json!({
                        "id": self.selector(target.action),
                        "role": "button",
                        "name": target.label,
                        "selected": target.selected,
                        "focused": self.controls.focused == Some(target.action),
                        "bounds": rect(target.bounds),
                    })
                }));
                let dialog_message = self.dialog.as_ref().map(|dialog| &dialog.message);
                let state = match &self.screen {
                    Screen::Launcher(_) => "launcher",
                    Screen::Loading(_) => "loading",
                    Screen::Editor(_) => "editor",
                };
                let size = self.logical_size();
                let player = match &self.screen {
                    Screen::Editor(editor) => {
                        let snapshot = player_state::snapshot(&editor.session.player_state);
                        Some(json!({
                            "playing": snapshot.playing,
                            "frame": snapshot.position.as_frame(snapshot.frame_rate),
                            "total_frames": snapshot.duration.as_frame(snapshot.frame_rate),
                        }))
                    }
                    _ => None,
                };
                Ok(json!({
                    "screen": state, "theme": self.style.label(), "dark": self.dark, "size": [size.x, size.y],
                    "dialog": self.dialog.as_ref().map(|dialog| &dialog.title), "dialog_message": dialog_message, "status": self.status,
                    "player": player, "nodes": nodes,
                }))
            }
            Request::Move { target } => {
                self.motion(self.target(target)?);
                self.redraw();
                Ok(Value::Null)
            }
            Request::Click { target, secondary } => {
                self.motion(self.target(target)?);
                let button = if secondary {
                    MouseButton::Right
                } else {
                    MouseButton::Left
                };
                self.mouse(event_loop, button, true, false);
                self.redraw();
                self.mouse(event_loop, button, false, false);
                self.redraw();
                Ok(Value::Null)
            }
            Request::Drag { target, delta } => {
                let start = self.target(target)?;
                let delta = Vec2::from_array(delta);
                self.motion(start);
                self.mouse(event_loop, MouseButton::Left, true, false);
                self.redraw();
                for index in 1..=4 {
                    self.motion(start + delta * (index as f32 / 4.0));
                    self.redraw();
                }
                self.mouse(event_loop, MouseButton::Left, false, false);
                self.redraw();
                Ok(Value::Null)
            }
            Request::Scroll { target, delta } => {
                self.motion(self.target(target)?);
                let scale = self.window().scale_factor();
                self.scroll(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                    f64::from(delta[0]) * scale,
                    f64::from(delta[1]) * scale,
                )));
                self.redraw();
                Ok(Value::Null)
            }
            Request::Press { key } => {
                let (key, modifiers) = parse_key(&key)?;
                let previous = std::mem::replace(&mut self.modifiers, modifiers);
                self.key(event_loop, key, None, false);
                self.modifiers = previous;
                self.redraw();
                Ok(Value::Null)
            }
            Request::Type { text } => {
                if self
                    .dialog
                    .as_ref()
                    .and_then(|dialog| dialog.input.as_ref())
                    .is_none()
                {
                    return Err("No active text input".into());
                }
                self.text(&text);
                self.redraw();
                Ok(Value::Null)
            }
            Request::Screenshot { path } => {
                let canvas = self
                    .last_canvas
                    .as_ref()
                    .ok_or("No frame has been rendered")?;
                let rgba =
                    canvas.read_straight_rgba(self.style.activate(self.dark).colors.window_bg)?;
                let [width, height] = canvas.size();
                let image = shrimply_preview_render_core::capture::RgbaFrame::from_dimensions(
                    width, height, rgba,
                )?;
                std::fs::write(&path, image.png()?).map_err(|error| error.to_string())?;
                Ok(json!({"path": path, "width": width, "height": height}))
            }
            Request::Close => {
                self.close(event_loop);
                Ok(Value::Null)
            }
        }
    }

    fn target(&self, target: Target) -> Result<Vec2, String> {
        let position = match target {
            Target::Point(point) => Vec2::from_array(point),
            Target::Selector(selector) => {
                let modal = self.dialog.is_some();
                let bounds = self
                    .controls
                    .targets()
                    .iter()
                    .find_map(|target| {
                        (self.selector(target.action) == selector).then_some(target.bounds)
                    })
                    .or_else(|| {
                        self.nodes.iter().find_map(|(id, _, bounds)| {
                            (*id == selector && (!modal || id.starts_with("dialog.")))
                                .then_some(*bounds)
                        })
                    })
                    .ok_or_else(|| format!("No enabled Nori node with selector {selector:?}"))?;
                bounds.center()
            }
        };
        if !position.is_finite()
            || !Rect::from_min_size(Vec2::ZERO, self.logical_size()).contains(position)
        {
            return Err("Point is outside the Nori window".into());
        }
        Ok(position)
    }

    fn selector(&self, action: Action) -> String {
        match action {
            Action::Project(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.project(index)
                {
                    return format!("project.{}", entry.key());
                }
                format!("project.{index}")
            }
            Action::Property(index) => self.properties.get(index).map_or_else(
                || format!("property.{index}"),
                |property| format!("property.{}", property.control.path),
            ),
            Action::InspectorTab(tab) => {
                format!("inspector.{}", format!("{tab:?}").to_ascii_lowercase())
            }
            Action::Tool(index) => format!(
                "timeline.{}",
                shrimply_timeline_nori::TimelineTool::ALL[index]
                    .description()
                    .id
            ),
            Action::Choice(index) => {
                if let Some(choice) = self
                    .dialog
                    .as_ref()
                    .and_then(|dialog| dialog.choices.get(index))
                {
                    let key = match choice.command {
                        Command::Appearance(style) => style.id().into(),
                        Command::Project(action) => action.id().into(),
                        Command::Timeline(action) => action.id().into(),
                        _ => format!("{index}"),
                    };
                    format!("dialog.{key}")
                } else {
                    format!("dialog.{index}")
                }
            }
            Action::Dismiss => "dialog.dismiss".into(),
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

fn parse_key(value: &str) -> Result<(Key, ModifiersState), String> {
    let mut parts = value.split('+').peekable();
    let mut modifiers = ModifiersState::empty();
    while let Some(part) = parts.next() {
        if parts.peek().is_some() {
            modifiers |= match part {
                "Ctrl" => ModifiersState::CONTROL,
                "Shift" => ModifiersState::SHIFT,
                "Alt" => ModifiersState::ALT,
                "Meta" => ModifiersState::SUPER,
                "Primary" if cfg!(target_os = "macos") => ModifiersState::SUPER,
                "Primary" => ModifiersState::CONTROL,
                _ => return Err(format!("Unknown modifier {part:?}")),
            };
            continue;
        }
        let key = match part {
            "Enter" => NamedKey::Enter,
            "Escape" => NamedKey::Escape,
            "Tab" => NamedKey::Tab,
            "Space" => NamedKey::Space,
            "Backspace" => NamedKey::Backspace,
            "Delete" => NamedKey::Delete,
            "Left" => NamedKey::ArrowLeft,
            "Right" => NamedKey::ArrowRight,
            "Home" => NamedKey::Home,
            "End" => NamedKey::End,
            "F6" => NamedKey::F6,
            "F11" => NamedKey::F11,
            key if key.chars().count() == 1 => return Ok((Key::Character(key.into()), modifiers)),
            _ => return Err(format!("Unknown automation key {part:?}")),
        };
        return Ok((Key::Named(key), modifiers));
    }
    Err("Missing automation key".into())
}
