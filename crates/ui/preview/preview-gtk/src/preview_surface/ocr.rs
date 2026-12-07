use super::*;
use shrimply_components_gtk::tr;
use shrimply_preview_interaction_nori::ocr::Status;
use shrimply_preview_render_core::playback::toolbar;

const TOOLTIP: &str = "Select text from settled frames using the configured compute server";

pub(crate) fn button(
    preview: &PreviewController,
    preferences: &preferences_store::SharedPreferences,
) -> gtk::ToggleButton {
    let button = crate::preview_toolbar_toggle();
    let face = gtk::Stack::new();
    face.add_named(
        &gtk::Image::from_icon_name(toolbar::TEXT_SELECTION_ICON),
        Some("scanner"),
    );
    let spinner = gtk::Spinner::new();
    spinner.set_size_request(16, 16);
    face.add_named(&spinner, Some("recognizing"));
    button.set_child(Some(&face));
    button.update_property(&[gtk::accessible::Property::Label(
        tr!(toolbar::TEXT_SELECTION_LABEL).as_ref(),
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
        let state = self.state.borrow();
        let toolbar = state.media.text_selection_toolbar();
        button.set_visible(toolbar.available);
        let enabled = toolbar.available && button.is_active();
        if !enabled && state.surface.cursor() == shrimply_preview_provider_nori::Cursor::Text {
            self.area.set_cursor_from_name(None);
        }
        let face = button
            .child()
            .and_downcast::<gtk::Stack>()
            .expect("text selection button stack");
        let spinner = face
            .child_by_name("recognizing")
            .and_downcast::<gtk::Spinner>()
            .expect("text selection spinner");
        let recognizing = enabled && toolbar.recognizing;
        if spinner.is_spinning() != recognizing {
            spinner.set_spinning(recognizing);
            face.set_visible_child_name(if recognizing {
                "recognizing"
            } else {
                "scanner"
            });
        }
        let text = if enabled {
            match state.surface.text_status() {
                Status::Waiting => tr!("Waiting for a settled frame…"),
                Status::Recognizing => tr!(toolbar::RECOGNIZING_TEXT_LABEL),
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

    pub(crate) fn clear_ocr_selection(&self) {
        let clock = current_clock(&self.player_state);
        if self.state.borrow_mut().surface.clear_text_selection(clock) {
            self.area.queue_render();
        }
    }

    pub(crate) fn copy_ocr_selection(&self) -> bool {
        self.dispatch().copy_ocr_selection()
    }

    pub(crate) fn create_ocr_highlights(&self) -> Result<(), String> {
        let (media, items) = {
            let state = self.state.borrow();
            (
                state.media.clone(),
                state.media.insert_text_highlights(&state.surface)?,
            )
        };
        media.select_text_highlights(&self.selection_state, items);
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
