//! Native preview events bind shared playback presentation and guide interaction.
use super::Runtime;
use serde_json::{Value, json};
use shrimply_player_core as player;
use shrimply_preview_interaction_nori::surface::{
    Clock, Configuration, PointerEvent, PointerInput, PointerSample, PreviewResponse,
};

impl Runtime {
    pub(super) fn preview_controls(&self) -> Value {
        let transport = player::snapshot(&self.player);
        let preferences = shrimply_preferences_core::snapshot(&self.backend.preferences);
        use shrimply_preview_render_core::playback::toolbar;
        let speed = transport.playback_speed;
        let idle = || toolbar::Presentation::idle(speed);
        #[cfg(target_os = "android")]
        let model = self
            .media
            .as_ref()
            .map_or_else(idle, |media| media.toolbar());
        #[cfg(not(target_os = "android"))]
        let model = idle();
        #[cfg(target_os = "android")]
        let text = self
            .media
            .as_ref()
            .map(|media| media.text_selection_toolbar());
        #[cfg(not(target_os = "android"))]
        let text: Option<toolbar::TextSelection> = None;
        json!({
            "visible": preferences.preview_controls_visible,
            "rail": toolbar::SideRail::ANDROID,
            "loading": model.loading,
            "loading_status": model.loading_status,
            "status": model.status,
            "status_icon": toolbar::READY_ICON,
            "frame_rate": model.frame_rate,
            "performance_active": shrimply_timeline_edit::selection_state::performance_inspector(&self.backend.selection),
            "frame_rate_label": model.frame_rate_tooltip,
            "speed": model.speed,
            "speed_label": model.speed_tooltip,
            "close_label": shrimply_i18n::text("Close"),
            "paint": self.preview_paint_controls(),
            "clipboard_serial":self.preview_clipboard.as_ref().map(|(serial, _)| serial),
            "text_selection": text.filter(|text| text.available).map(|text| json!({
                "label":shrimply_i18n::text(toolbar::TEXT_SELECTION_LABEL),
                "icon":toolbar::TEXT_SELECTION_ICON,
                "recognizing":text.recognizing,
                "recognizing_label":shrimply_i18n::text(toolbar::RECOGNIZING_TEXT_LABEL),
                "active":text.enabled,
                "has_selection":self.preview_has_selected_text(),
                "command":{"op":"preview_text_selection","enabled":!text.enabled}
            })),
            "guide": {"label":model.guides,"icon":toolbar::GUIDE_ICON,
                "active":preferences.preview_guides_visible,"enabled":self.backend.project().is_some(),
                "command":{"op":"preview_guides","visible":!preferences.preview_guides_visible}}
        })
    }

    pub(super) fn preview_request(&mut self, request: &Value) -> Result<Value, String> {
        let visible = request["visible"]
            .as_bool()
            .ok_or("guide visibility requires a boolean")?;
        if !visible {
            self.cancel_preview_edit()?;
        }
        shrimply_preferences_core::set_preview_guides_visible(&self.backend.preferences, visible);
        Ok(self.preview_controls())
    }

    pub(super) fn preview_text_request(&self, request: &Value) -> Result<Value, String> {
        let enabled = request["enabled"]
            .as_bool()
            .ok_or("Text selection requires a boolean")?;
        shrimply_preferences_core::set_preview_ocr_enabled(&self.backend.preferences, enabled);
        Ok(self.preview_controls())
    }

    fn preview_clock(&self) -> Clock {
        let player = player::snapshot(&self.player);
        Clock {
            revision: player.revision,
            position: player.position,
            moving: player.playing || player.scrubbing,
        }
    }

    pub fn preview_has_selected_text(&self) -> bool {
        self.preview_interaction
            .recognized_text(self.preview_clock())
            .is_some_and(|selection| selection.has_selection())
    }

    pub(super) fn preview_selected_text(&self) -> Option<String> {
        self.preview_interaction
            .recognized_text(self.preview_clock())?
            .text()
    }

    #[cfg(target_os = "android")]
    pub fn copy_preview_shortcut(&mut self) -> bool {
        let Some(text) = self.preview_selected_text() else {
            return false;
        };
        self.context_serial = self
            .context_serial
            .checked_add(1)
            .expect("preview clipboard serial overflow");
        self.preview_clipboard = Some((self.context_serial, text));
        true
    }

    pub(super) fn copy_preview_text(&mut self, serial: Option<u64>) -> Value {
        let text = if let Some(serial) = serial {
            self.preview_clipboard
                .take_if(|(pending, _)| *pending == serial)
                .map(|(_, text)| text)
        } else {
            self.preview_selected_text()
        };
        json!({"clipboard_text":text})
    }

    pub fn clear_preview_text(&mut self) -> bool {
        let cleared = self.preview_interaction.clear_text_selection();
        if self
            .preview_context
            .as_ref()
            .is_some_and(|menu| menu.content.is_text())
        {
            self.preview_context = None;
            return true;
        }
        cleared
    }

    fn preview_paint_controls(&self) -> Value {
        use shrimply_project_document::project::{VideoItemContent, generated_item_time};
        let Some(project) = self.backend.shared_project() else {
            return Value::Null;
        };
        let project = project.borrow();
        let Some(address) = self
            .timeline
            .as_ref()
            .and_then(|scene| scene.focused_video_address())
        else {
            return Value::Null;
        };
        let Some(item) = project.video_item(&address) else {
            return Value::Null;
        };
        let VideoItemContent::Paint(paint) = &item.content else {
            return Value::Null;
        };
        let Some(sequence_time) =
            project.timeline_time_to_sequence(&address.track(), player::current_time(&self.player))
        else {
            return Value::Null;
        };
        let time = generated_item_time(item, sequence_time).unwrap_or(panko_core::Time::ZERO);
        let model = self.preview_interaction.paint_toolbar(paint, time);
        let buttons = model.buttons.into_iter().map(|button| {
            let editor = (button.action == shrimply_preview_interaction_nori::surface::paint_toolbar::Action::Size).then(||json!({"label":model.size.label,"value":model.size.value,"minimum":model.size.minimum,"maximum":model.size.maximum,"step":model.size.step}));
            json!({"label":button.label,"icon":button.icon,"text":button.text,"color":button.color,"active":button.active,"separator":button.separator,"editor":editor,
                "command":{"op":"preview_paint","project_path":self.backend.path(),"item":item.id.to_string(),"action":button.action.id()}})
        }).collect::<Vec<_>>();
        json!({"buttons":buttons})
    }

    pub(super) fn preview_paint_request(&mut self, request: &Value) -> Result<Value, String> {
        self.cancel_preview_edit()?;
        let project = self.backend.shared_project().ok_or("No project is open")?;
        let project = project.borrow();
        let address = self
            .timeline
            .as_ref()
            .and_then(|scene| scene.focused_video_address())
            .ok_or("No paint item is selected")?;
        let item = project
            .video_item(&address)
            .ok_or("Paint item is unavailable")?;
        if request["item"].as_str() != Some(item.id.to_string().as_str()) {
            return Err("Paint selection changed".into());
        }
        let shrimply_project_document::project::VideoItemContent::Paint(paint) = &item.content
        else {
            return Err("Selected item is not paint".into());
        };
        let action = shrimply_preview_interaction_nori::surface::paint_toolbar::Action::parse(
            request["action"]
                .as_str()
                .ok_or("Paint action is required")?,
        )?;
        self.preview_interaction.paint_toolbar_action(
            paint,
            action,
            request["value"].as_f64().map(|value| value as f32),
        )?;
        drop(project);
        self.prepare_preview_overlay(self.preview_size, self.preview_density)?;
        Ok(self.preview_controls())
    }

    /// Native coordinates are logical pixels; all controls and gestures are shared.
    pub fn preview_native_pointer(
        &mut self,
        phase: u8,
        position: panko::Vec2,
        size: panko::Vec2,
        flags: u32,
    ) -> Result<bool, String> {
        if phase == 3 {
            return self.cancel_preview_edit();
        }
        let input = native_pointer(position, flags);
        let event = match phase {
            0 => PointerEvent::Begin(input),
            1 => PointerEvent::Samples {
                input,
                samples: &[],
            },
            2 => PointerEvent::End(input),
            4 => PointerEvent::Hover(input),
            5 => PointerEvent::Leave,
            _ => return Err("Invalid native preview pointer phase".into()),
        };
        self.dispatch_preview(size, Event::Pointer(event))
            .map(|(committed, _)| committed)
    }

    pub fn preview_pen(
        &mut self,
        phase: u8,
        flags: u32,
        size: panko::Vec2,
        samples: &[PointerSample],
    ) -> Result<bool, String> {
        if phase == 3 {
            return self.cancel_preview_edit();
        }
        let sample = samples.last().ok_or("Pen event requires samples")?;
        let input = PointerInput {
            sample: *sample,
            ..native_pointer(sample.position, flags)
        };
        let event = match phase {
            0 => PointerEvent::Begin(input),
            1 => PointerEvent::Samples { input, samples },
            2 => PointerEvent::End(input),
            4 => PointerEvent::Hover(input),
            5 => PointerEvent::Leave,
            _ => return Err("Invalid native pen phase".into()),
        };
        self.dispatch_preview(size, Event::Pointer(event))
            .map(|(committed, _)| committed)
    }

    pub fn preview_keyboard(
        &mut self,
        event: shrimply_preview_interaction_nori::surface::KeyboardEvent,
    ) -> Result<bool, String> {
        self.dispatch_preview(self.preview_size, Event::Keyboard(event))
            .map(|(_, handled)| handled)
    }

    pub fn preview_scroll(
        &mut self,
        position: panko::Vec2,
        delta: panko::Vec2,
        flags: u32,
    ) -> Result<bool, String> {
        let configuration = self.preview_configuration(self.preview_size);
        let delta = shrimply_preview_interaction_nori::surface::preview_scroll_delta(
            delta,
            flags & 64 != 0,
            configuration.navigation_enabled,
        );
        self.dispatch_preview(
            self.preview_size,
            Event::Pointer(PointerEvent::Scroll {
                input: native_pointer(position, flags),
                delta,
            }),
        )
        .map(|(committed, _)| committed)
    }

    fn preview_configuration(&self, size: panko::Vec2) -> Configuration {
        let preferences = shrimply_preferences_core::snapshot(&self.backend.preferences);
        Configuration {
            size,
            padding: preferences.preview_padding_px,
            guides_visible: preferences.preview_guides_visible,
            fullscreen: false,
            snap_enabled: preferences.timeline_magnet == "true",
            snap_radius: preferences.timeline_snap_radius_px as f32,
            navigation_enabled: preferences.preview_zoom_pan_enabled,
            text_selection_color: preferences.text_selection_color,
        }
    }

    fn dispatch_preview(
        &mut self,
        size: panko::Vec2,
        event: Event<'_>,
    ) -> Result<(bool, bool), String> {
        let Some(project) = self.backend.shared_project() else {
            return Ok((false, false));
        };
        let selected = self
            .timeline
            .as_ref()
            .and_then(|scene| scene.focused_video_address());
        let clock = self.preview_clock();
        let configuration = self.preview_configuration(size);
        self.preview_size = size;
        let output = {
            let mut project = project.borrow_mut();
            match event {
                Event::Pointer(event) => {
                    shrimply_preview_interaction_nori::surface::TouchResponse {
                        response: self.preview_interaction.pointer(
                            &mut project,
                            selected.as_ref(),
                            clock,
                            configuration,
                            event,
                        )?,
                        ..Default::default()
                    }
                }
                Event::Keyboard(event) => {
                    shrimply_preview_interaction_nori::surface::TouchResponse {
                        response: self.preview_interaction.keyboard(
                            &mut project,
                            selected.as_ref(),
                            clock,
                            configuration,
                            event,
                        )?,
                        ..Default::default()
                    }
                }
                Event::Touch(changes) => self.preview_interaction.touch(
                    &mut project,
                    selected.as_ref(),
                    clock,
                    configuration,
                    changes,
                )?,
                Event::Prepare => shrimply_preview_interaction_nori::surface::TouchResponse {
                    response: self.preview_interaction.prepare_overlay(
                        &mut project,
                        selected.as_ref(),
                        clock,
                        configuration,
                        self.preview_density,
                    )?,
                    ..Default::default()
                },
            }
        };
        let changed = self.apply_preview_response(output.response)?;
        if let Some(redo) = output.history {
            self.request(&json!({"op":if redo {"redo"} else {"undo"}}))?;
            return Ok((true, true));
        }
        Ok((changed, output.response.handled))
    }

    fn apply_preview_response(&mut self, response: PreviewResponse) -> Result<bool, String> {
        use shrimply_preview_interaction_nori::surface::PreviewRefresh;
        #[cfg(target_os = "android")]
        let committed = self.media.clone().map(|media| {
            media.apply_interaction(&response, |apply| apply(&mut self.preview_interaction))
        });
        #[cfg(not(target_os = "android"))]
        let committed = None;
        let committed = committed.unwrap_or_else(|| {
            shrimply_preview_render_core::playback::apply_interaction_edit(
                &self.player,
                &response,
                |apply| apply(&mut self.preview_interaction),
            )
        });
        if committed {
            self.inspector_stamp = None;
            if response.edit.refresh == PreviewRefresh::NONE {
                self.timeline_changed()?;
            }
        }
        Ok(committed)
    }

    #[cfg(target_os = "android")]
    pub fn poll_preview_media(
        &mut self,
    ) -> Option<
        shrimply_preview_render_core::playback::PreviewMediaUpdate<
            shrimply_preview_render_vulkan::worker::Frame,
        >,
    > {
        let media = self.media.clone()?;
        Some(media.poll_with_surface(|apply| apply(&mut self.preview_interaction)))
    }

    pub fn preview_position(&self) -> panko_core::Time {
        let player = player::snapshot(&self.player);
        self.preview_interaction.displayed_position(Clock {
            revision: player.revision,
            position: player.position,
            moving: player.playing || player.scrubbing,
        })
    }

    pub fn prepare_preview_overlay(
        &mut self,
        size: panko::Vec2,
        density: f32,
    ) -> Result<(), String> {
        self.preview_density = density;
        self.dispatch_preview(size, Event::Prepare).map(|_| ())
    }

    pub fn cancel_preview_edit(&mut self) -> Result<bool, String> {
        let Some(project) = self.backend.shared_project() else {
            return Ok(false);
        };
        let response = self.preview_interaction.cancel(&mut project.borrow_mut());
        self.apply_preview_response(response)
    }
}

enum Event<'a> {
    Pointer(PointerEvent<'a>),
    Keyboard(shrimply_preview_interaction_nori::surface::KeyboardEvent),
    Touch(&'a [shrimply_components_nori::input::TouchChange]),
    Prepare,
}

pub(super) struct Menu {
    serial: u64,
    point: panko::Vec2,
    touch: bool,
    content: MenuContent,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum MenuContent {
    Preview,
    Text,
    TouchText,
}

impl MenuContent {
    fn is_text(self) -> bool {
        self != Self::Preview
    }
}

impl Runtime {
    pub(super) fn preview_context_snapshot(&self) -> Value {
        let Some(menu) = &self.preview_context else {
            return Value::Null;
        };
        let touch_selection = if menu.content == MenuContent::TouchText {
            let Some(project) = self.backend.shared_project() else {
                return Value::Null;
            };
            let configuration = self.preview_configuration(self.preview_size);
            let layout = self
                .preview_interaction
                .layout(&project.borrow(), configuration);
            let Some(bounds) = self
                .preview_interaction
                .touch_text_bounds(self.preview_clock(), layout)
            else {
                return Value::Null;
            };
            json!({"bounds":[bounds.min.x,bounds.min.y,bounds.max.x,bounds.max.y],
                "touch_active":self.preview_interaction.touch_active()})
        } else {
            Value::Null
        };
        let items = if menu.content.is_text() {
            [
                (shrimply_preview_render_core::playback::toolbar::COPY_TEXT_LABEL, "copy-text"),
                (shrimply_preview_render_core::playback::toolbar::CREATE_SELECTION_LABEL, "create-selection"),
            ].into_iter().map(|(label, action)| {
                json!({"label":shrimply_i18n::text(label),"checked":null,"enabled":true,"command":{"op":"preview_context_action","project_path":self.backend.path(),"serial":menu.serial,"action":action}})
            }).collect::<Vec<_>>()
        } else {
            shrimply_preview_render_core::playback::toolbar::context_menu(&self.backend.preferences,cfg!(target_os = "android")).into_iter().map(|item| {
            #[cfg(target_os = "android")]
            let enabled = item.checked.is_some() || self.preview_image_available();
            #[cfg(not(target_os = "android"))]
            let enabled = true;
            json!({"label":item.label,"checked":item.checked,"enabled":enabled,"command":{"op":"preview_context_action","project_path":self.backend.path(),"serial":menu.serial,"action":item.action.id()}})
        }).collect::<Vec<_>>()
        };
        json!({"serial":menu.serial,"bottom_sheet":shrimply_components_core::layout::menu_uses_bottom_sheet(if menu.touch {"touch"} else {"pointer"}),"x":menu.point.x,"y":menu.point.y,"items":items,"touch_selection":touch_selection,"dismiss":{"op":"preview_context_dismiss","project_path":self.backend.path(),"serial":menu.serial}})
    }

    pub fn show_preview_context(&mut self, point: panko::Vec2, touch: bool) {
        if !self.preview_interaction.finish_text_press()
            && let Err(error) = self.cancel_preview_edit()
        {
            self.error = Some(error);
            return;
        }
        let configuration = self.preview_configuration(self.preview_size);
        let clock = self.preview_clock();
        let text = self.backend.shared_project().is_some_and(|project| {
            let layout = self
                .preview_interaction
                .layout(&project.borrow(), configuration);
            self.preview_interaction
                .select_text_context(clock, layout, point)
        });
        self.open_preview_context(
            point,
            touch,
            if text {
                MenuContent::Text
            } else {
                MenuContent::Preview
            },
        );
    }

    fn open_preview_context(&mut self, point: panko::Vec2, touch: bool, content: MenuContent) {
        self.context_menu = None;
        self.context_serial = self
            .context_serial
            .checked_add(1)
            .expect("preview context serial overflow");
        self.preview_context = Some(Menu {
            serial: self.context_serial,
            point,
            touch,
            content,
        });
    }

    pub(super) fn preview_context_request(&mut self, request: &Value) -> Result<Value, String> {
        let serial = request["serial"].as_u64();
        if request["op"] == "preview_context_dismiss"
            && self
                .preview_context
                .as_ref()
                .is_none_or(|menu| serial != Some(menu.serial))
        {
            return Ok(self.preview_controls());
        }
        let menu = self
            .preview_context
            .as_ref()
            .ok_or("Preview menu is closed")?;
        if serial != Some(menu.serial) {
            return Err("Preview menu changed; open it again".into());
        }
        let touch_selection = menu.content == MenuContent::TouchText;
        if request["op"] == "preview_context_action" && menu.content.is_text() {
            self.preview_context = None;
            return match request["action"].as_str() {
                Some("copy-text") => {
                    let text = self.preview_selected_text();
                    if touch_selection {
                        self.clear_preview_text();
                    }
                    Ok(json!({"clipboard_text":text}))
                }
                Some("create-selection") => self.create_preview_selection(),
                _ => Err("Preview text action is unavailable".into()),
            };
        }
        if request["op"] == "preview_context_action" {
            let action = shrimply_preview_render_core::playback::toolbar::context_menu(
                &self.backend.preferences,
                cfg!(target_os = "android"),
            )
            .into_iter()
            .find(|item| request["action"] == item.action.id())
            .ok_or("Preview action is unavailable")?
            .action;
            if let Some(_capture) = action.activate(&self.backend.preferences) {
                #[cfg(target_os = "android")]
                self.capture_preview_image(_capture)?;
                #[cfg(not(target_os = "android"))]
                return Err("Preview image delivery requires the native host".into());
            }
        }
        self.preview_context = None;
        if touch_selection {
            self.clear_preview_text();
        }
        Ok(self.preview_controls())
    }

    fn create_preview_selection(&mut self) -> Result<Value, String> {
        #[cfg(target_os = "android")]
        {
            let media = self.media.as_ref().ok_or("Preview is unavailable")?;
            let items = media.insert_text_highlights(&self.preview_interaction)?;
            media.select_text_highlights(&self.backend.selection, items);
            self.inspector_stamp = None;
            self.timeline_changed()?;
            Ok(self.preview_controls())
        }
        #[cfg(not(target_os = "android"))]
        Err("Preview text selection requires the native host".into())
    }

    pub fn preview_touch(
        &mut self,
        changes: &[shrimply_components_nori::input::TouchChange],
        size: panko::Vec2,
    ) -> Result<bool, String> {
        self.dispatch_preview(size, Event::Touch(changes))
            .map(|(committed, _)| committed)
    }

    pub fn poll_preview_input(&mut self) -> bool {
        if !self.foreground {
            return false;
        }
        if self.preview_interaction.touch_waiting_long_press()
            && let Some(project) = self.backend.shared_project()
        {
            let clock = self.preview_clock();
            let configuration = self.preview_configuration(self.preview_size);
            let long_press =
                self.preview_interaction
                    .poll_touch_text(&project.borrow(), clock, configuration);
            if let Some((point, text)) = long_press {
                if text {
                    self.open_preview_context(point, true, MenuContent::TouchText);
                } else if let Err(error) = self.cancel_preview_edit() {
                    self.error = Some(error);
                } else {
                    self.clear_preview_text();
                    self.open_preview_context(point, true, MenuContent::Preview);
                }
                return true;
            }
        }
        if self
            .preview_context
            .as_ref()
            .is_some_and(|menu| menu.content == MenuContent::TouchText)
            && !self.preview_has_selected_text()
        {
            self.preview_context = None;
            return true;
        }
        false
    }
}

fn native_pointer(position: panko::Vec2, flags: u32) -> PointerInput {
    use shrimply_preview_interaction_nori::surface::{PointerButton, PointerTool};
    PointerInput {
        sample: PointerSample {
            position,
            ..Default::default()
        },
        tool: if flags & 128 != 0 {
            PointerTool::Eraser
        } else if flags & 1 != 0 {
            PointerTool::Pen
        } else {
            PointerTool::Mouse
        },
        button: if flags & 2 != 0 {
            PointerButton::Middle
        } else {
            PointerButton::Primary
        },
        modifiers: crate::input::preview_modifiers(flags),
        click_count: (flags >> 8).max(1),
    }
}
