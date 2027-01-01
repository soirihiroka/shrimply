use super::{
    settings::{
        Page, Panel,
        model::{Group, Row},
    },
    *,
};
use shrimply_i18n::text;
use shrimply_nori_components::project_settings::ProjectSettings;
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
    #[cfg(target_arch = "wasm32")]
    pub(super) in_browser: bool,
    pub(super) settings: ProjectSettings,
    pub(super) tags: Vec<String>,
}

pub(crate) struct Draft {
    locations: Vec<String>,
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
    pub(super) fn create_project(locations: Vec<String>) -> Self {
        Self::project_form(
            locations,
            Request {
                name: text("Untitled Project").into_owned(),
                #[cfg(target_arch = "wasm32")]
                in_browser: true,
                settings: ProjectSettings::default(),
                tags: Vec::new(),
            },
        )
    }

    pub(super) fn project_form(locations: Vec<String>, request: Request) -> Self {
        let mut dialog = Self::new(
            text(if locations.is_empty() {
                "Import Timeline"
            } else {
                "Create Project"
            }),
            Vec::new(),
        );
        dialog.creation = Some(Box::new(Draft {
            locations,
            location: 0,
            locked: false,
            settings: request.settings,
            tags: request.tags,
        }));
        dialog.panel = Some(Panel {
            fields: vec![TextField::new(request.name), TextField::new(String::new())],
            ..Panel::standalone(Page::CreateProject)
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
                let label = labels[selected].clone();
                let items = labels
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        Choice::new(label, Command::SetProjectOption(field, index))
                            .selected(index == selected)
                    })
                    .collect();
                let choice = Choice::new(label, Command::Options(items))
                    .selector(id)
                    .push_to(choices);
                Row::combo(text(title), "", choice)
            };
        let location = (!draft.locations.is_empty()).then(|| {
            combo(
                "Location",
                OptionField::Location,
                draft.location,
                draft.locations.clone(),
                "location",
            )
        });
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
                .chain(settings.custom_frame_rate.map(|fps| fps.to_string()))
                .collect(),
            "fps",
        );
        let (canvas, _) = settings.settings().expect("valid frame rate");
        let property = Rc::new(Property {
            target: shrimply_inspector::InspectorTarget::Project,
            control: shrimply_inspector::project::resolution_control(canvas),
        });
        let resolution = Row::dimensions(
            text(&property.control.label).into_owned(),
            property,
            draft.locked,
            choices,
        );
        let name = Row::entry(text("Project Name"), NAME);
        let tags = Row::tags(&draft.tags, TAG, choices);
        let label = if location.is_none() {
            text("Save As…")
        } else {
            (&self.title[..]).into()
        };
        let submit = Choice::new(label, Command::CreateProject)
            .primary()
            .selector("create")
            .push_to(choices);
        panel.groups = vec![
            Group::rows(location.into_iter().chain([name, tags]).collect()),
            Group::new(text("Project Settings"), vec![preset, resolution, rate]),
            Group::rows(vec![Row::Footer(submit)]),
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
            #[cfg(target_arch = "wasm32")]
            in_browser: draft.location == 0,
            settings: draft.settings,
            tags: edit_tags(&draft.tags, TagEdit::Add(fields[TAG].text())),
        });
        #[cfg(not(target_arch = "wasm32"))]
        if draft.locations.is_empty() {
            let stem = shrimply_project_document::project::creation::filename_stem(&request.name);
            let path = self
                .path
                .as_ref()
                .expect("import source")
                .with_file_name(format!("{stem}.shrimplydb"));
            self.choose_project_destination(
                PathAction::ImportProject(Some(request)),
                &shrimply_i18n::text("Import Timeline as Shrimply Project"),
                &path,
            );
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        let server = (draft.location != 0).then(|| draft.locations[draft.location].clone());
        #[cfg(not(target_arch = "wasm32"))]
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
        shrimply_rpc::spawn_blocking(move || {
            let settings = request.settings.settings().expect("valid frame rate");
            let result = launcher::create_project(location, &request.name, settings, &request.tags);
            let _ = proxy.send_event(Event::ProjectCreated(result));
        });
    }
}
