//! Launcher creation uses the same staged settings as the GTK selector.
use super::{
    settings::{
        Page, Panel,
        model::{Group, Row},
    },
    *,
};
use shrimply_components_core::project_settings::ProjectSettings;
use shrimply_i18n::text;
use shrimply_project_types::{
    COMMON_FRAME_RATES, PROJECT_PRESETS,
    tags::{TagEdit, edit_tags},
};

const NAME: usize = 0;
pub(super) const TAG: usize = 1;

#[derive(Clone, Copy)]
pub(super) enum OptionField {
    Location,
    Preset,
    FrameRate,
}

#[derive(Clone)]
pub(super) struct Request {
    pub name: String,
    pub(super) settings: ProjectSettings,
    pub(super) tags: Vec<String>,
}

pub(crate) struct Draft {
    servers: Vec<String>,
    location: usize,
    pub(super) locked: bool,
    pub(super) settings: ProjectSettings,
    tags: Vec<String>,
}

impl Draft {
    pub(super) fn edit_tag(&mut self, edit: TagEdit<'_>) {
        self.tags = edit_tags(&self.tags, edit);
    }
}

impl Dialog {
    pub(super) fn create_project() -> Self {
        let mut dialog = Self::new(text("Create Project"), Vec::new());
        dialog.creation = Some(Box::new(Draft {
            #[cfg(not(target_arch = "wasm32"))]
            servers: launcher::project_servers(),
            #[cfg(target_arch = "wasm32")]
            servers: Vec::new(),
            location: 0,
            locked: false,
            settings: ProjectSettings::default(),
            tags: Vec::new(),
        }));
        dialog.panel = Some(Panel {
            category: Page::CreateProject,
            pages: Vec::new(),
            properties: None,
            fields: vec![
                TextField::new(text("Untitled Project").into_owned()),
                TextField::new(String::new()),
            ],
            groups: Vec::new(),
            layout: None,
            server_config: false,
            header_action: None,
        });
        dialog.mount_creation();
        dialog
    }

    pub(super) fn validate_creation(&mut self) {
        let panel = self.panel.as_mut().expect("creation panel");
        let submit = self.choices.last_mut().expect("create action");
        let enabled = !panel.fields[NAME].text().trim().is_empty();
        if enabled != submit.enabled {
            submit.enabled = enabled;
            panel.groups.last_mut().expect("create group").layer = None;
        }
    }

    pub(super) fn mount_creation(&mut self) {
        let draft = self.creation.as_ref().expect("creation draft");
        let panel = self.panel.as_mut().expect("creation panel");
        let settings = draft.settings;
        let choices = &mut self.choices;
        choices.clear();
        let mut combo =
            |title: &str, field: OptionField, selected: usize, labels: Vec<String>, id: &str| {
                let choice = choices.len();
                let label = labels[selected].clone();
                let items = labels
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| Choice {
                        selected: index == selected,
                        ..Choice::new(label, Command::SetProjectOption(field, index))
                    })
                    .collect();
                choices.push(Choice::new(label, Command::ProjectOptions(items)).selector(id));
                Row::Combo {
                    title: text(title).into_owned(),
                    choice,
                }
            };
        let location = combo(
            "Location",
            OptionField::Location,
            draft.location,
            std::iter::once(text("Local").into_owned())
                .chain(draft.servers.iter().cloned())
                .collect(),
            "location",
        );
        let preset = combo(
            "Preset",
            OptionField::Preset,
            settings.preset,
            PROJECT_PRESETS
                .iter()
                .map(|p| p.label)
                .chain(["Custom"])
                .map(|s| text(s).into_owned())
                .collect(),
            "preset",
        );
        let rate = combo(
            "Frame Rate",
            OptionField::FrameRate,
            settings.frame_rate,
            COMMON_FRAME_RATES
                .iter()
                .map(|r| r.label.to_owned())
                .collect(),
            "fps",
        );
        let (canvas, _) = settings.settings().expect("valid frame rate");
        let property = Rc::new(Property {
            target: shrimply_inspector_core::InspectorTarget::Project,
            control: shrimply_inspector_core::project::resolution_control(canvas),
        });
        let resolution = Row::dimensions(
            text(&property.control.label).into_owned(),
            property,
            draft.locked,
            choices,
        );
        let name = Row::Entry {
            title: text("Project Name").into_owned(),
            field: NAME,
            add: String::new(),
            pills: Vec::new(),
            height: 0.,
        };
        let tags = Row::tags(&draft.tags, TAG, choices);
        let submit = choices.len();
        choices.push(Choice {
            primary: true,
            ..Choice::new(&self.title, Command::CreateProject).selector("create")
        });
        let group = |title, rows| Group {
            layer: None,
            header: None,
            title,
            rows,
        };
        panel.groups = vec![
            group(String::new(), vec![location, name, tags]),
            group(
                text("Project Settings").into_owned(),
                vec![preset, resolution, rate],
            ),
            group(String::new(), vec![Row::Footer(submit)]),
        ];
        panel.layout = None;
        self.validate_creation();
    }
}

impl App {
    pub(super) fn set_project_option(
        &mut self,
        field: OptionField,
        index: usize,
    ) -> Result<(), String> {
        let dialog = self.ui.dialog.as_mut().ok_or("Create Project is closed")?;
        let draft = dialog.creation.as_mut().ok_or("Create Project is closed")?;
        match field {
            OptionField::Location => draft.location = index,
            OptionField::Preset => draft.settings.select_preset(index),
            OptionField::FrameRate if index == draft.settings.frame_rate => return Ok(()),
            OptionField::FrameRate => draft.settings.set_frame_rate(index),
        }
        dialog.mount_creation();
        Ok(())
    }

    pub(super) fn submit_creation(&mut self) -> Result<(), String> {
        let dialog = self.ui.dialog.as_ref().ok_or("Create Project is closed")?;
        let draft = dialog.creation.as_ref().ok_or("Create Project is closed")?;
        let fields = &dialog.panel.as_ref().expect("creation panel").fields;
        let name = fields[NAME].text().trim();
        if name.is_empty() {
            return Ok(());
        }
        let request = Box::new(Request {
            name: name.to_owned(),
            settings: draft.settings,
            tags: edit_tags(&draft.tags, TagEdit::Add(fields[TAG].text())),
        });
        #[cfg(not(target_arch = "wasm32"))]
        let server = draft
            .location
            .checked_sub(1)
            .map(|index| draft.servers[index].clone());
        self.pop_modal();
        #[cfg(target_arch = "wasm32")]
        self.open_path(PathAction::New(request));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(server) = server {
            self.create_launcher_project(launcher::ProjectLocation::Remote(server), request);
        } else {
            self.open_path(PathAction::New(request));
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn create_launcher_project(
        &self,
        location: launcher::ProjectLocation,
        request: Box<Request>,
    ) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let settings = request.settings.settings().expect("valid frame rate");
            let result = launcher::create_project(location, &request.name, settings, &request.tags);
            let _ = proxy.send_event(Event::ProjectCreated(result));
        });
    }
}
