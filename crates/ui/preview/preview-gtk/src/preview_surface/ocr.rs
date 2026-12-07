use super::*;
use shrimply_components_gtk::tr;
use shrimply_preview_interaction_nori::ocr::Status;

const TOOLTIP: &str = "Select text from settled frames using the configured compute server";

pub(crate) fn button(
    preview: &PreviewController,
    preferences: &preferences_store::SharedPreferences,
) -> gtk::ToggleButton {
    let button = crate::preview_toolbar_toggle();
    button.set_child(Some(&gtk::Image::from_icon_name("scanner-symbolic")));
    button.update_property(&[gtk::accessible::Property::Label(
        tr!("Text selection").as_ref(),
    )]);
    button.set_visible(false);
    button.set_active(preferences_store::snapshot(preferences).preview_ocr_enabled);
    let weak = preview.weak();
    let store = preferences.clone();
    button.connect_toggled(move |button| {
        preferences_store::set_preview_ocr_enabled(&store, button.is_active());
        let saved = preferences_store::snapshot(&store).preview_ocr_enabled;
        if button.is_active() != saved {
            button.set_active(saved);
        } else if let Some(preview) = weak() {
            preview.update_text_button(button);
        }
    });
    let synced_button = button.downgrade();
    preferences_store::connect(preferences, move |snapshot| {
        if let Some(button) = synced_button.upgrade()
            && button.is_active() != snapshot.preview_ocr_enabled
        {
            button.set_active(snapshot.preview_ocr_enabled);
        }
    });
    button
}

impl PreviewController {
    pub(crate) fn update_text_button(&self, button: &gtk::ToggleButton) {
        let available = self.state.borrow().media.text_selection_available();
        button.set_visible(available);
        let enabled = available && button.is_active();
        if self.state.borrow().surface.text_selection_enabled() != enabled {
            let mut state = self.state.borrow_mut();
            state.surface.set_text_selection(enabled);
            if state.surface.cursor() == shrimply_preview_provider_nori::Cursor::Text {
                self.area.set_cursor_from_name(None);
            }
            self.area.queue_render();
        }
        let state = self.state.borrow();
        let text = if enabled {
            match state.surface.text_status() {
                Status::Waiting => tr!("Waiting for a settled frame…"),
                Status::Recognizing => tr!("Recognizing preview text…"),
                Status::Empty => tr!("No text recognized in this frame"),
                Status::Ready => tr!("Drag to select text. Right-click for options."),
                Status::Error(error) => error.into(),
            }
        } else {
            tr!(TOOLTIP)
        };
        if button.tooltip_text().as_deref() != Some(text.as_ref()) {
            button.set_tooltip_text(Some(text.as_ref()));
        }
    }

    pub(crate) fn select_ocr_context(&self, point: GlamVec2) -> bool {
        let mut state = self.state.borrow_mut();
        let layout = state
            .surface
            .layout(&self.project.borrow(), state.configuration(&self.area));
        state
            .surface
            .select_text_context(current_clock(&self.player_state), layout, point)
    }

    pub(crate) fn copy_ocr_selection(&self) -> bool {
        self.dispatch().copy_ocr_selection()
    }

    pub(crate) fn create_ocr_highlights(&self, duration: Time) -> Result<(), String> {
        let clock = current_clock(&self.player_state);
        let mut project = self.project.borrow().clone();
        let items = {
            let state = self.state.borrow();
            let Some(selection) = state.surface.recognized_text(clock) else {
                return Err(tr!("Select text again on the current frame").into_owned());
            };
            selection.insert_highlights(
                &mut project,
                clock.position,
                duration,
                state.text_selection_color,
            )?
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

impl ProviderDispatch<'_> {
    fn copy_ocr_selection(self) -> bool {
        let state = self.state.borrow();
        if let Some(text) = state
            .surface
            .recognized_text(self.clock())
            .and_then(|selection| selection.text())
        {
            self.area.display().clipboard().set_text(&text);
            return true;
        }
        false
    }

    pub(super) fn ocr_key(self, event: KeyboardEvent) -> bool {
        matches!(event.key, Key::Character('c' | 'C'))
            && event.modifiers == Modifiers::CONTROL
            && self.copy_ocr_selection()
    }
}
