use super::{Action, App, Screen, TextField, view};
use crate::window::clipboard;
use nori_ui::text_entry::Movement;
use panko::Vec2;
use std::time::{Duration, Instant};
use winit::keyboard::{Key, NamedKey};

const MULTI_CLICK_TIME: Duration = Duration::from_millis(250);
const MULTI_CLICK_DISTANCE: f32 = 5.0;

impl App {
    pub(super) fn clear_search(&mut self) {
        if let Screen::Launcher(launcher) = &mut self.screen {
            launcher.search.select_all();
            launcher.search.insert("");
            launcher.apply_search();
            self.controls.focus(Some(Action::Search));
        }
    }

    pub(super) fn search_focused(&self) -> bool {
        self.dialog.is_none() && self.controls.focused() == Some(Action::Search)
    }

    pub(super) fn accepts_text(&self) -> bool {
        self.dialog
            .as_ref()
            .is_some_and(|dialog| dialog.input.is_some())
            || self.search_focused()
    }

    pub(super) fn text(&mut self, text: &str) {
        if let Some(input) = self
            .dialog
            .as_mut()
            .and_then(|dialog| dialog.input.as_mut())
        {
            input.insert(text);
            self.update_settings_search();
        } else if self.search_focused()
            && let Screen::Launcher(launcher) = &mut self.screen
        {
            launcher.search.insert(text);
            launcher.update_search();
        }
    }

    pub(super) fn edit_text(&mut self, key: &Key, text: Option<&str>) -> bool {
        let (shift, control, alt) = (
            self.modifiers.shift_key(),
            self.modifiers.control_key(),
            self.modifiers.alt_key(),
        );
        let primary = if cfg!(target_os = "macos") {
            self.modifiers.super_key()
        } else {
            control
        };
        let search = self.search_focused();
        let field = if search {
            match &mut self.screen {
                Screen::Launcher(launcher) => Some(&mut launcher.search),
                _ => None,
            }
        } else {
            self.dialog
                .as_mut()
                .and_then(|dialog| dialog.input.as_mut())
        };
        let Some(field) = field else { return false };
        let word = control || (cfg!(target_os = "macos") && alt);
        let edited = match key {
            Key::Character(value) if primary => match value.to_ascii_lowercase().as_str() {
                "a" if shift => {
                    field.select_none();
                    false
                }
                "a" | "/" => {
                    field.select_all();
                    false
                }
                "\\" => {
                    field.select_none();
                    false
                }
                "z" | "y" => {
                    field.undo(shift || value.eq_ignore_ascii_case("y"));
                    true
                }
                "c" | "x" if !field.selection().is_empty() => {
                    match clipboard::copy(field.selected_text()) {
                        Ok(()) if value.eq_ignore_ascii_case("x") => {
                            field.insert("");
                            true
                        }
                        Ok(()) => false,
                        Err(error) => {
                            tracing::warn!(%error, "Text clipboard");
                            false
                        }
                    }
                }
                "v" => match clipboard::paste() {
                    Ok(text) => {
                        field.insert(&text);
                        true
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Text clipboard");
                        false
                    }
                },
                _ => false,
            },
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                let direction = if *key == Key::Named(NamedKey::ArrowLeft) {
                    -1
                } else {
                    1
                };
                field.move_cursor(
                    if word {
                        Movement::Word(direction)
                    } else {
                        Movement::Character(direction)
                    },
                    shift,
                );
                false
            }
            Key::Named(NamedKey::Home | NamedKey::End) => {
                field.move_cursor(
                    Movement::End(if *key == Key::Named(NamedKey::Home) {
                        -1
                    } else {
                        1
                    }),
                    shift,
                );
                false
            }
            Key::Named(NamedKey::Backspace | NamedKey::Delete) => {
                field.delete(*key == Key::Named(NamedKey::Backspace), word);
                true
            }
            _ => {
                if let Some(text) = text.filter(|text| !text.chars().any(char::is_control)) {
                    field.insert(text);
                    true
                } else {
                    false
                }
            }
        };
        if search
            && edited
            && let Screen::Launcher(launcher) = &mut self.screen
        {
            launcher.update_search();
        }
        if edited && !search {
            self.update_settings_search();
        }
        true
    }

    fn text_target(&self) -> Option<view::InputGeometry> {
        if let Some(dialog) = &self.dialog {
            dialog.input.as_ref()?;
            return dialog.input_geometry;
        }
        if matches!(self.screen, Screen::Launcher(_)) {
            let bounds = self
                .controls
                .targets()
                .iter()
                .find(|target| target.action == Action::Search)?
                .bounds;
            let content = self
                .nodes
                .iter()
                .find_map(|(id, _, bounds)| (*id == "search.projects.text").then_some(*bounds))?;
            return Some(view::InputGeometry {
                bounds,
                content,
                transform: panko::Affine2::IDENTITY,
            });
        }
        None
    }

    pub(super) fn text_hover(&self, position: Vec2) -> bool {
        self.text_target().is_some_and(|geometry| {
            geometry
                .bounds
                .contains(geometry.transform.inverse().transform_point2(position))
        }) && self.controls.hit(position) != Some(Action::ClearSearch)
    }

    fn input_field(&mut self) -> Option<&mut TextField> {
        if let Some(dialog) = &mut self.dialog {
            return dialog.input.as_mut();
        }
        if let Screen::Launcher(launcher) = &mut self.screen {
            return Some(&mut launcher.search);
        }
        None
    }

    pub(super) fn text_press(&mut self, position: Vec2) -> bool {
        let Some(geometry) = self.text_target() else {
            return false;
        };
        if !self.text_hover(position) {
            return false;
        }
        let now = Instant::now();
        let clicks = self
            .entry_press
            .filter(|(time, point, _)| {
                now.duration_since(*time) < MULTI_CLICK_TIME
                    && point.distance(position) < MULTI_CLICK_DISTANCE
            })
            .map_or(1, |(_, _, clicks)| clicks + 1);
        self.entry_press = (clicks < 3).then_some((now, position, clicks));
        if self.dialog.is_none() {
            self.controls.focus(Some(Action::Search));
        }
        let shift = self.modifiers.shift_key();
        if let Some(field) = self.input_field() {
            field.press(
                geometry.content,
                geometry.transform.inverse().transform_point2(position),
                clicks,
                shift,
            );
        }
        true
    }

    pub(super) fn text_motion(&mut self, position: Vec2) -> bool {
        let Some(geometry) = self.text_target() else {
            return false;
        };
        if let Some(field) = self.input_field()
            && field.dragging()
        {
            field.drag(
                geometry.content,
                geometry.transform.inverse().transform_point2(position),
            );
            return true;
        }
        self.text_hover(position)
    }

    pub(super) fn text_release(&mut self) -> bool {
        if let Some(field) = self.input_field()
            && field.dragging()
        {
            field.release();
            return true;
        }
        false
    }
}
