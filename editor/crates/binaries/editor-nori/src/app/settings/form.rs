use super::*;
use shrimply_editor_state::preferences::remote::{
    DiscoveredServerInfo, DiscoveryState, FormSpec, FormSubmit, FormTarget, SettingsCommand,
    SettingsDocument,
};

pub(crate) struct Form {
    pub model: Value,
    pub fields: Vec<TextField>,
    pub pending: bool,
    pub feedback: String,
    pub feedback_bounds: nori_ui::canvas::Rect,
    pub discovery: Value,
    spec: FormSpec,
    #[cfg(not(target_arch = "wasm32"))]
    discovering: bool,
    servers: Vec<DiscoveredServerInfo>,
    probe: Option<shrimply_settings_ffi::ComputeProbe>,
    valid: bool,
}

impl Form {
    pub(crate) fn selected_server(&self) -> Option<usize> {
        self.servers
            .iter()
            .position(|server| server.url == self.fields[0].text())
    }

    pub(crate) fn can_submit(&self) -> bool {
        self.valid && !self.pending
    }

    pub(crate) fn changed(&mut self) {
        self.feedback.clear();
        if !self.spec.probe_server {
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

    fn set_discovery(&mut self, state: Option<DiscoveryState>) {
        match state {
            Some(state) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.discovering = state.pending;
                }
                self.discovery = state.to_view_value();
                self.servers = state.servers;
            }
            None => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.discovering = false;
                }
                self.discovery = Value::Null;
                self.servers.clear();
            }
        }
    }
}

impl App {
    pub(in crate::app) fn open_form(&mut self, target: FormTarget) -> Result<(), String> {
        let FormTarget::Editor(spec) = target else {
            return Err("Settings editor has no fields".into());
        };
        let fields = spec
            .fields
            .iter()
            .map(|field| TextField::new(field.value.clone()).password(field.password))
            .collect::<Vec<_>>();
        if fields.is_empty() {
            return Err("Settings editor has no fields".into());
        }
        let discovery = if spec.discover_project_servers {
            let store = self.preferences.clone();
            self.settings
                .bridge
                .apply(&store, SettingsCommand::ProjectServerDiscover)?
                .project_server_discovery
        } else {
            None
        };
        let mut dialog = Dialog::new(spec.title.clone(), vec![])
            .return_to(self.settings.page.unwrap_or(PreferencePage::Appearance));
        let mut form = Form {
            model: spec.to_view_value(),
            fields,
            discovery: Value::Null,
            spec,
            #[cfg(not(target_arch = "wasm32"))]
            discovering: false,
            servers: Vec::new(),
            pending: false,
            valid: true,
            feedback: String::new(),
            feedback_bounds: Default::default(),
            probe: None,
        };
        form.set_discovery(discovery);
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
        let field = |index: usize| {
            form.fields
                .get(index)
                .map_or_else(String::new, |field| field.text().to_owned())
        };
        let command = match &form.spec.submit {
            FormSubmit::ComputeServerAdd => SettingsCommand::ServerAdd { url: field(0) },
            FormSubmit::ComputeServerEdit(previous) => SettingsCommand::ServerEdit {
                previous: previous.clone(),
                url: field(0),
            },
            FormSubmit::ProjectServerSignIn(previous) => SettingsCommand::ProjectServerSignIn {
                previous: previous.clone(),
                address: field(0),
                username: field(1),
                password: field(2),
            },
            FormSubmit::PreferenceText(id) => SettingsCommand::SetText {
                id: *id,
                value: field(0),
            },
        };
        match self.settings.bridge.apply(&store, command) {
            Err(err) => form.feedback = err,
            Ok(document) => self.finish_form(document),
        }
    }

    fn finish_form(&mut self, document: SettingsDocument) {
        let form = self.ui.dialog.as_mut().unwrap().form.as_mut().unwrap();
        if let Some(pending_label) = form.spec.pending_label.as_deref() {
            form.pending = document.project_server_sign_in.pending;
            if form.pending {
                form.feedback = pending_label.into();
                return;
            }
            if let Some(error) = document.project_server_sign_in.error {
                form.feedback = error;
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
            let discovering = form.discovering;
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
                form.set_discovery(snapshot.project_server_discovery.take());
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
        let choices = form
            .servers
            .iter()
            .enumerate()
            .map(|(index, server)| Choice {
                selected: selected == Some(index),
                ..Choice::new(&server.label, Command::UseServer(server.url.clone()))
            })
            .collect();
        self.present_dropdown(Action::Nearby, choices);
    }
}
