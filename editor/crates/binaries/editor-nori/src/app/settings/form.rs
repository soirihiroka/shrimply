use super::*;
use shrimply_editor_state::preferences::remote::{
    DiscoveryState, FormSpec, FormSubmit, FormTarget, ServerCommand, SettingsCommand,
    SettingsDocument,
};

pub(crate) struct Form {
    pub spec: FormSpec,
    pub fields: Vec<TextField>,
    pub pending: bool,
    pub feedback: String,
    pub feedback_bounds: nori_ui::canvas::Rect,
    pub discovery: Option<DiscoveryState>,
    probe: Option<preferences::settings::ComputeProbe>,
    valid: bool,
}

impl Form {
    pub(crate) fn selected_server(&self) -> Option<usize> {
        let current = self.fields[0].text().trim();
        self.discovery
            .as_ref()?
            .servers
            .iter()
            .position(|server| server.url == current)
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
            match preferences::settings::probe_compute_server(url) {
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
        #[cfg(not(target_arch = "wasm32"))]
        let discovery = if let Some(kind) = spec.discover_servers {
            let store = self.preferences.clone();
            self.settings
                .apply(
                    &store,
                    SettingsCommand::Server(ServerCommand::Discover(kind)),
                )?
                .server_discovery
        } else {
            None
        };
        #[cfg(target_arch = "wasm32")]
        let discovery = None;
        let mut dialog =
            Dialog::new(spec.title.clone(), vec![]).return_to(self.settings.current_page());
        let mut form = Form {
            spec,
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
        let field = |index: usize| {
            form.fields
                .get(index)
                .map_or_else(String::new, |field| field.text().to_owned())
        };
        let command = match &form.spec.submit {
            FormSubmit::ComputeServerAdd => SettingsCommand::Server(ServerCommand::Add(field(0))),
            FormSubmit::ComputeServerEdit(previous) => {
                SettingsCommand::Server(ServerCommand::Edit {
                    previous: previous.clone(),
                    url: field(0),
                })
            }
            FormSubmit::ProjectServerSignIn(previous) => {
                SettingsCommand::Server(ServerCommand::ProjectSignIn {
                    previous: previous.clone(),
                    address: field(0),
                    username: field(1),
                    password: field(2),
                })
            }
            FormSubmit::PreferenceText(id) => SettingsCommand::SetText {
                id: *id,
                value: field(0),
            },
            FormSubmit::GoogleAiApiKey => SettingsCommand::GoogleAiApiKey(Some(field(0))),
        };
        match self.settings.apply(&store, command) {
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
        let category = self.settings.current_page();
        let closed = self.mount_settings_panel(Page::Category(category), &document);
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
            let discovering = form.discovery.as_ref().is_some_and(|d| d.pending);
            if !pending && !discovering {
                return false;
            }
            let store = self.preferences.clone();
            let Some(mut snapshot) = self.settings.poll_server_form(&store, pending, discovering)
            else {
                return false;
            };
            if discovering && let Some(form) = self.ui.dialog.as_mut().and_then(|d| d.form.as_mut())
            {
                form.discovery = snapshot.server_discovery.take();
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
            .discovery
            .as_ref()
            .into_iter()
            .flat_map(|d| d.servers.iter())
            .enumerate()
            .map(|(index, server)| {
                Choice::new(&server.label, Command::UseServer(server.url.clone()))
                    .selected(selected == Some(index))
            })
            .collect();
        self.present_dropdown(Action::Field(0), choices);
    }
}
