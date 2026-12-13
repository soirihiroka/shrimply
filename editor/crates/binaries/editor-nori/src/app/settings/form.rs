use super::*;

pub(crate) struct Form {
    pub model: Value,
    pub fields: Vec<TextField>,
    pub pending: bool,
    pub feedback: String,
    pub feedback_bounds: nori_ui::canvas::Rect,
    pub discovery: Value,
    probe: Option<shrimply_settings_ffi::ComputeProbe>,
    valid: bool,
}

impl Form {
    pub(crate) fn selected_server(&self) -> Option<usize> {
        model::items(&self.discovery["servers"])
            .iter()
            .position(|server| server["url"] == self.fields[0].text())
    }

    pub(crate) fn can_submit(&self) -> bool {
        self.valid && !self.pending
    }
    pub(crate) fn changed(&mut self) {
        self.feedback.clear();
        if self.model["probe_server"] != true {
            return;
        }
        self.probe = None;
        self.valid = false;
        let url = self.fields[0].text().trim();
        if !url.is_empty() {
            match shrimply_settings_ffi::probe_compute_server(url) {
                Ok(receiver) => {
                    self.valid = true;
                    self.probe = Some(receiver);
                    self.feedback = "Checking…".into();
                }
                Err(error) => self.feedback = error,
            }
        }
    }
}

impl App {
    pub(in crate::app) fn open_form(&mut self, model: Value) -> Result<(), String> {
        let fields = model::items(&model["fields"])
            .iter()
            .map(|field| {
                TextField::new(model::text(field, "value").into())
                    .password(field["keyboard"] == "password")
            })
            .collect::<Vec<_>>();
        if fields.is_empty() {
            return Err("Settings editor has no fields".into());
        }
        let discovery = if model["discovery"].is_object() {
            let store = self.preferences.clone();
            self.settings.bridge.apply(&store, &model["discovery"])?["project_server_discovery"]
                .take()
        } else {
            Value::Null
        };
        let mut dialog = Dialog::new(model::text(&model, "title"), vec![])
            .return_to(self.settings.page.unwrap_or(PreferencePage::Appearance));
        let mut form = Form {
            model,
            fields,
            discovery,
            pending: false,
            valid: true,
            feedback: String::new(),
            feedback_bounds: Default::default(),
            probe: None,
        };
        form.changed();
        dialog.form = Some(Box::new(form));
        self.ui.dialog = Some(dialog);
        Ok(())
    }
    pub(in crate::app) fn submit_form(&mut self) {
        let store = self.preferences.clone();
        let Some(form) = self
            .ui
            .dialog
            .as_mut()
            .and_then(|d| d.form.as_mut())
            .filter(|f| f.can_submit())
        else {
            return;
        };
        let mut request = form.model["command"].clone();
        request["values"] = Value::Array(
            form.fields
                .iter()
                .map(|f| Value::String(f.text().into()))
                .collect(),
        );
        match self.settings.bridge.apply(&store, &request) {
            Err(err) => form.feedback = err,
            Ok(document) => self.finish_form(document),
        }
    }
    fn finish_form(&mut self, document: Value) {
        let form = self.ui.dialog.as_mut().unwrap().form.as_mut().unwrap();
        if let Some(key) = form.model["status"].as_str() {
            form.pending = document[key]["pending"] == true;
            if form.pending {
                form.feedback = model::text(&form.model, "pending_label").into();
                return;
            }
            if let Some(error) = document[key]["error"].as_str() {
                form.feedback = error.into();
                let field = form
                    .fields
                    .iter()
                    .position(TextField::is_password)
                    .unwrap_or(0);
                self.ui.controls.focus(Some(Action::Field(field)));
                return;
            }
        }
        let category = self.settings.page.unwrap_or(PreferencePage::Appearance);
        let mut panel = model::dialog(category, &document);
        self.restore_settings_panel(&mut panel);
        let closed = self.ui.dialog.replace(panel);
        self.animate_closed_dialog(closed);
    }
    pub(in crate::app) fn poll_form(&mut self) -> bool {
        let Some(form) = self.ui.dialog.as_mut().and_then(|d| d.form.as_mut()) else {
            return false;
        };
        if let Some(probe) = &form.probe
            && (!probe.is_empty() || probe.is_closed())
        {
            form.feedback = probe
                .try_recv()
                .ok()
                .and_then(Result::ok)
                .unwrap_or_else(|| "Could not reach a Shrimply server at this URL".into());
            form.probe = None;
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pending = form.pending;
            let discovering = form.discovery["pending"] == true;
            if !pending && !discovering {
                return false;
            }
            let store = self.preferences.clone();
            let Some(mut snapshot) =
                self.settings
                    .bridge
                    .poll_server_form(&store, pending, discovering)
            else {
                return false;
            };
            if discovering && let Some(form) = self.ui.dialog.as_mut().and_then(|d| d.form.as_mut())
            {
                form.discovery = snapshot["project_server_discovery"].take();
            }
            if pending {
                self.finish_form(snapshot);
            }
            true
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
    pub(in crate::app) fn nearby_menu(&mut self) {
        let Some(form) = self.ui.dialog.as_ref().and_then(|d| d.form.as_ref()) else {
            return;
        };
        let selected = form.selected_server();
        let choices = model::items(&form.discovery["servers"])
            .iter()
            .enumerate()
            .map(|(index, item)| Choice {
                selected: selected == Some(index),
                ..Choice::new(
                    model::text(item, "label"),
                    Command::UseServer(model::text(item, "url").into()),
                )
            })
            .collect();
        self.present_dropdown(Action::Nearby, choices);
    }
}
