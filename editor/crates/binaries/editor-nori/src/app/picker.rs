use super::*;
use shrimply_cross_ui_core::screen_color;

pub(crate) struct Session {
    pub picker: ColorPicker,
    pub reset: bool,
    pub focus_saturation: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub sample: Option<nori_signals::Resource<Result<[f64; 3], String>>>,
    pub valid: bool,
}
pub(crate) fn property_color(control: &shrimply_inspector_core::InspectorControl) -> Color<u8> {
    let [r, g, b, a] = control.components.as_slice() else {
        panic!("color presentation needs four components")
    };
    Color::from([r, g, b, a].map(|v| v.parse::<u8>().expect("color component")))
}

impl Dialog {
    pub(super) fn color(self, initial: Color<u8>, alpha: bool, reset: bool) -> Self {
        let picker = ColorPicker::new(initial, alpha).recent(screen_color::recent_colors());
        let text = picker.hex();
        let mut dialog = self.input(text);
        dialog.picker = Some(Session {
            picker,
            reset,
            focus_saturation: false,
            #[cfg(not(target_arch = "wasm32"))]
            sample: None,
            valid: true,
        });
        dialog
    }

    pub(super) fn update_color(&mut self, change: impl FnOnce(&mut ColorPicker)) {
        if let Some(input) = &mut self.input {
            input.begin_value_edit();
        }
        self.preview_color(change);
    }

    fn preview_color(&mut self, change: impl FnOnce(&mut ColorPicker)) {
        let Some(session) = &mut self.picker else {
            return;
        };
        change(&mut session.picker);
        self.input
            .as_mut()
            .expect("picker entry")
            .preview_value(&session.picker.hex());
        session.valid = true;
        self.message.clear();
    }

    // Parse only user edits. Going through the byte representation on
    // every frame would destroy hue and saturation at black.
    pub(super) fn edit_color(&mut self) {
        let Some(session) = &mut self.picker else {
            return;
        };
        let text = self.input.as_ref().expect("picker entry").text();
        let color = session.picker.parse(text);
        session.valid = color.is_some() || session.reset && text.trim().is_empty();
        self.message.clear();
        if let Some(color) = color {
            session.picker.select(color);
        } else if !session.valid {
            self.message = "Enter a valid color".into();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn sync_picker(&mut self) {
        let Some(session) = &mut self.picker else {
            return;
        };
        if let Some(result) = session.sample.as_ref().and_then(|task| task.read().get()) {
            session.sample = None;
            match result {
                Ok([r, g, b]) => self.update_color(|p| {
                    p.select(Color::from_srgba([r as f32, g as f32, b as f32, 1.]))
                }),
                Err(error) => self.message = error,
            }
        }
    }
}
impl App {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn sample_screen(&mut self) {
        let wake = self.window_host().surface_handle();
        if let Some(session) = self.ui.dialog.as_mut().and_then(|d| d.picker.as_mut())
            && session.sample.is_none()
        {
            session.sample = Some(
                self.reactive
                    .resource(move || wake.request_redraw(), screen_color::pick_blocking),
            );
        }
    }
    pub(super) fn drag_picker(&mut self, position: Vec2) -> bool {
        let Some(action @ Action::Picker(PickerAction::Adjust(axis))) = self.ui.controls.captured()
        else {
            return false;
        };
        let Some(dialog) = &mut self.ui.dialog else {
            return false;
        };
        if self.ui.controls.focused() != Some(action) {
            if let Some(session) = &mut dialog.picker {
                session.focus_saturation = false;
            }
            self.ui.controls.focus(Some(action));
            dialog
                .input
                .as_mut()
                .expect("picker entry")
                .begin_value_edit();
        }
        dialog.preview_color(|p| p.drag(axis, position));
        true
    }
}

impl Session {
    pub(crate) fn sampling(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.sample.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
}
