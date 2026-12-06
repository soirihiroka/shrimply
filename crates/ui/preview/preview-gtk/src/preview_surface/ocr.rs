use super::*;
use shrimply_components_gtk::tr;
use shrimply_preview_interaction_nori::ocr::{State, Status};

const TOOLTIP: &str = "Select text from settled frames using the configured compute server";

pub(super) struct PreviewOcr {
    pub state: State,
    pub enabled: bool,
    server: String,
}

impl PreviewOcr {
    pub(super) fn new(server: String) -> Self {
        Self {
            state: State::default(),
            enabled: false,
            server,
        }
    }

    pub(super) fn reset(&mut self) {
        self.state = State::default();
    }

    pub(super) fn set_server(&mut self, server: &str) {
        if self.server != server {
            self.server = server.to_owned();
            self.reset();
        }
    }
}

impl VideoSurfaceState {
    pub(super) fn ocr_frame(&self, clock: Clock) -> Option<u64> {
        if !self.ocr.enabled
            || self.frame_excluded
            || clock.moving
            || self.presentation
                != Some(Presentation {
                    position: clock.position,
                    revision: clock.revision,
                    settled: true,
                })
        {
            return None;
        }
        Some(self.frame.as_ref()?.serial)
    }
}

pub(crate) fn button(preview: &PreviewController) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::with_label(tr!("OCR").as_ref());
    button.add_css_class("preview-control-chip");
    button.add_css_class("flat");
    button.set_tooltip_text(Some(tr!(TOOLTIP).as_ref()));
    let weak = preview.weak();
    button.connect_toggled(move |button| {
        let Some(preview) = weak() else { return };
        let enabled = button.is_active();
        {
            let mut state = preview.state.borrow_mut();
            state.ocr.enabled = enabled;
            state.ocr.reset();
            state.ebi_inspector.dismiss();
        }
        let text = if enabled {
            tr!("Waiting for a settled frame…")
        } else {
            tr!(TOOLTIP)
        };
        button.set_tooltip_text(Some(text.as_ref()));
        cancel_provider(preview.widget(), &preview.project, &preview.state, true);
        preview.area.set_cursor_from_name(None);
        preview.area.queue_render();
    });
    button
}

impl PreviewController {
    pub(crate) fn poll_ocr(&self, button: &gtk::ToggleButton) {
        if !button.is_active() {
            return;
        }
        let clock = current_clock(&self.player_state);
        let mut state = self.state.borrow_mut();
        let serial = state.ocr_frame(clock);
        let VideoSurfaceState { frame, ocr, .. } = &mut *state;
        if ocr.state.poll(serial, &ocr.server, || {
            let frame = frame.as_ref().expect("settled OCR frame").clone();
            move || frame.png()
        }) {
            self.area.queue_render();
            let text = match ocr.state.status() {
                Status::Waiting => tr!("Waiting for a settled frame…"),
                Status::Recognizing => tr!("Recognizing preview text…"),
                Status::Empty => tr!("No text recognized in this frame"),
                Status::Ready => tr!("Drag to select text. Press Ctrl+C to copy."),
                Status::Error(error) => error.into(),
            };
            button.set_tooltip_text(Some(text.as_ref()));
        }
    }

    pub(crate) fn has_ocr_selection(&self) -> bool {
        let state = self.state.borrow();
        state
            .ocr_selection(current_clock(&self.player_state))
            .is_some_and(|selection| selection.has_selection())
    }

    pub(crate) fn copy_ocr_selection(&self) -> bool {
        self.dispatch().copy_ocr_selection()
    }

    pub(crate) fn create_ocr_highlights(&self, duration: Time) -> Result<(), String> {
        let clock = current_clock(&self.player_state);
        let mut project = self.project.borrow().clone();
        let items = {
            let state = self.state.borrow();
            let Some(selection) = state.ocr_selection(clock) else {
                return Err(tr!("Select text again on the current frame").into_owned());
            };
            selection.insert_highlights(&mut project, clock.position, duration)?
        };
        crate::project::commit_edit_checked(&project, "create-ocr-highlights")?;
        let focus = items.first().cloned();
        *self.project.borrow_mut() = project;
        selection_state::set_selected_item_addresses(
            &self.selection_state,
            &self.project.borrow(),
            items,
            focus,
        );
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}

impl VideoSurfaceState {
    fn ocr_selection(
        &self,
        clock: Clock,
    ) -> Option<&shrimply_preview_interaction_nori::ocr::Selection> {
        self.ocr.state.selection(self.ocr_frame(clock))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Pointer {
    Hover,
    Begin,
    Drag,
    End,
    Cancel,
}

impl ProviderDispatch<'_> {
    pub(super) fn ocr_pointer(self, point: GlamVec2, event: Pointer) -> bool {
        let mut state = self.state.borrow_mut();
        let clock = self.clock();
        if !state.ocr.enabled || clock.moving {
            return false;
        }
        let layout = state
            .surface
            .layout(&self.project.borrow(), state.configuration(self.area));
        let inside =
            layout.clip_rect.contains(point) && layout.viewport.content_rect.contains(point);
        let serial = state.ocr_frame(clock);
        let selection = state.ocr.state.selection_mut(serial);
        match event {
            Pointer::Hover => {
                if inside
                    && selection.is_some_and(|selection| selection.hit(layout.viewport, point))
                {
                    self.area.set_cursor_from_name(Some("text"));
                    true
                } else {
                    false
                }
            }
            Pointer::Begin => {
                let Some(selection) = selection else {
                    return false;
                };
                if !inside {
                    if selection.clear() {
                        self.area.queue_render();
                    }
                    return false;
                }
                let dragging = selection.begin(layout.viewport, point);
                self.area.queue_render();
                dragging
            }
            Pointer::Drag | Pointer::End => {
                if let Some(selection) = selection {
                    if selection.extend(layout.viewport, point) {
                        self.area.queue_render();
                    }
                    if matches!(event, Pointer::End) {
                        selection.end();
                        return selection.has_selection();
                    }
                }
                false
            }
            Pointer::Cancel => {
                if selection.is_some_and(|selection| selection.clear()) {
                    self.area.queue_render();
                }
                true
            }
        }
    }

    fn copy_ocr_selection(self) -> bool {
        let state = self.state.borrow();
        if let Some(text) = state
            .ocr_selection(self.clock())
            .and_then(|selection| selection.text())
        {
            self.area.display().clipboard().set_text(&text);
            return true;
        }
        false
    }

    pub(super) fn ocr_key(self, event: KeyboardEvent) -> bool {
        if matches!(event.key, Key::Character('c' | 'C')) && event.modifiers == Modifiers::CONTROL {
            return self.copy_ocr_selection();
        }
        if event.key != Key::Escape {
            return false;
        }
        let mut state = self.state.borrow_mut();
        let serial = state.ocr_frame(self.clock());
        if state
            .ocr
            .state
            .selection_mut(serial)
            .is_some_and(|selection| selection.clear())
        {
            self.area.queue_render();
            return true;
        }
        false
    }
}
