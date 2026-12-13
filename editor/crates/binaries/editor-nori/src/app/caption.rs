//! Caption configuration uses the same speech bindings as the audio inspector.
//! The timeline owns the selection, exact caption durations and undo transaction.
use super::{
    settings::{
        NumberTarget, Panel, RowControl,
        model::{Group, Row, push_button},
    },
    *,
};
use shrimply_i18n::text;
use shrimply_inspector_core::{
    ControlKind, InspectorControl,
    tts::{self, Binding, Change, ConfigurationKind::Caption, Part},
};
use shrimply_timeline_nori::caption_speech::{Handle, Options, Plan, Update};

pub(super) struct Page {
    plan: Plan,
    server: String,
    remembered: String,
    settings: shrimply_tts::TtsSettings,
    runtime: tts::Runtime,
    controls: Vec<InspectorControl>,
    // Only editable fields have a corresponding model input.
    inputs: Vec<usize>,
}

pub(super) struct Job {
    label: String,
    handle: Handle,
    cancelling: bool,
}

impl Job {
    pub(super) fn cancel(&mut self) {
        self.cancelling = true;
        self.handle.cancel();
    }
}

#[derive(Clone)]
pub(super) enum Edit {
    Activate(usize),
    Value(usize, String),
    Audio(usize, Option<tts::ReferenceAudio>),
}

const GENERATE: &str = "Generate Speech";

impl Page {
    fn mount(
        &mut self,
        store: &preferences::SharedPreferences,
        choices: &mut Vec<Choice>,
    ) -> Panel {
        let presentation =
            self.runtime
                .configuration(&mut self.settings, &self.server, &self.remembered, Caption);
        if let Some(model) = &presentation.model
            && model.id != self.remembered
        {
            self.remembered.clone_from(&model.id);
            preferences::set_last_tts_model(store, &model.id);
        }
        let ready = presentation.model.is_some();
        self.controls = presentation.into_controls();
        self.inputs.clear();
        choices.clear();
        let mut panel = Panel::standalone(settings::Page::CaptionSpeech);
        let mut rows = Vec::new();
        let mut submit = None;
        let mut cells = Vec::new();
        let mut table: Option<usize> = None;
        for (i, control) in self.controls.iter().enumerate() {
            let binding = control.speech.as_deref().expect("speech binding");
            let title = text(&control.label).into_owned();
            let key = control.path.trim_start_matches("/source/");
            let activate =
                |label: &str| Choice::new(label, Command::Caption(Edit::Activate(i))).selector(key);
            let mut buttons = Vec::new();
            match binding {
                Binding::Status if ready => continue,
                Binding::Status if control.busy => rows.push(Row::Loading(title)),
                Binding::Status => rows.push(Row::detail(
                    &mut panel.fields,
                    text(tts::MODEL_LABEL).into_owned(),
                    title,
                    None,
                )),
                Binding::Retry(_) => {
                    submit = Some(choices.len());
                    choices.push(activate(&title));
                }
                Binding::Generate(..) => {
                    submit = Some(choices.len());
                    choices.push(Choice {
                        primary: true,
                        ..activate(&text(GENERATE))
                    });
                }
                Binding::Model(_) if !ready => continue,
                Binding::Model(_) | Binding::Input { .. } if control.kind.is_selector() => {
                    let options =
                        property::options(control, |value| Command::Caption(Edit::Value(i, value)));
                    let choice = choices.len();
                    choices.push(
                        Choice::new(property::value(control, 0), Command::Options(options))
                            .selector(key),
                    );
                    rows.push(Row::Combo { title, choice });
                }
                Binding::Input {
                    part: part @ (Part::Text(_) | Part::Cell { .. }),
                    ..
                } => {
                    let field = panel.fields.len();
                    self.inputs.push(i);
                    panel.fields.push(property::Text::entry(control));
                    if matches!(part, Part::Cell { .. }) {
                        cells.push((field, title));
                        continue;
                    }
                    rows.push(Row::Entry {
                        title,
                        field,
                        add: String::new(),
                        pills: vec![],
                        height: 0.,
                    });
                }
                Binding::Input {
                    part: Part::Value, ..
                } if control.kind == ControlKind::Number => {
                    let mut config = property::config(control);
                    config.fallback =
                        shrimply_components_core::number::parse_fraction(&control.value)
                            .expect("model number");
                    rows.push(Row::spin(
                        choices,
                        &title,
                        "",
                        Some(key),
                        true,
                        config,
                        NumberTarget::Caption(i),
                    ));
                }
                Binding::Input {
                    part: Part::Add, ..
                } => {
                    let header = table.take().expect("table heading");
                    let Row::Setting { controls, .. } = &mut rows[header] else {
                        unreachable!("table heading")
                    };
                    controls.push(push_button(
                        choices,
                        activate(&title),
                        "list-add-symbolic",
                        None,
                    ));
                }
                Binding::Input { part, .. } => {
                    let mut subtitle = String::new();
                    match part {
                        Part::Value if control.kind == ControlKind::Boolean => {
                            let checked = control.value == "true";
                            buttons.push(RowControl::Toggle {
                                choice: choices.len(),
                                checked,
                            });
                            choices.push(
                                Choice::new(
                                    &title,
                                    Command::Caption(Edit::Value(i, (!checked).to_string())),
                                )
                                .selector(key),
                            );
                        }
                        Part::Audio(file) => {
                            subtitle = file.as_ref().map_or_else(
                                || text(tts::AUDIO_EMPTY_LABEL).into_owned(),
                                |path| path.display().to_string(),
                            );
                            buttons.push(push_button(
                                choices,
                                activate(&text(tts::CHOOSE_AUDIO_LABEL)),
                                "",
                                None,
                            ));
                            if let Some(path) = file {
                                let options = property::audio_options(
                                    path,
                                    Command::Caption(Edit::Audio(i, None)),
                                );
                                let more = Choice::new(
                                    text(tts::AUDIO_ACTIONS_LABEL),
                                    Command::Options(options),
                                )
                                .selector(format!("{key}.menu"));
                                buttons.push(push_button(
                                    choices,
                                    more,
                                    "view-more-symbolic",
                                    None,
                                ));
                            }
                        }
                        Part::Remove(_) => {
                            rows.push(Row::Fields {
                                cells: std::mem::take(&mut cells),
                                remove: choices.len(),
                            });
                            choices.push(activate(&title));
                            continue;
                        }
                        Part::Value if control.kind == ControlKind::ReadOnly => {
                            table = Some(rows.len())
                        }
                        _ => unreachable!("unhandled speech input"),
                    }
                    rows.push(Row::Setting {
                        title,
                        subtitle,
                        controls: buttons,
                    });
                }
                Binding::Cancel | Binding::Model(_) => {
                    unreachable!("invalid caption configuration")
                }
            }
        }
        if ready {
            rows.push(Row::detail(
                &mut panel.fields,
                text("Captions").into_owned(),
                self.plan.description(),
                None,
            ));
        }
        if let Some(submit) = submit {
            panel.groups.push(Group {
                title: String::new(),
                header: None,
                layer: None,
                rows,
            });
            rows = vec![Row::Footer(submit)];
        }
        panel.groups.push(Group {
            title: String::new(),
            header: None,
            layer: None,
            rows,
        });
        panel
    }

    fn edit(&mut self, i: usize, change: Change<'_>) -> Result<(), String> {
        let control = self
            .controls
            .get(i)
            .ok_or("Speech input is no longer available")?;
        match (control.speech.as_deref(), change) {
            (Some(Binding::Model(server)), Change::Value(id)) => self
                .runtime
                .select_configuration_model(&mut self.settings, server, id, Caption),
            (Some(Binding::Retry(server)), Change::Activate) => {
                self.runtime.retry_models(server);
                Ok(())
            }
            (Some(Binding::Input { model, key, part }), change) => {
                let edit = control.speech_input_edit(part, change)?;
                tts::edit_input(&mut self.settings, model, key, edit).map(drop)
            }
            _ => Err("Invalid caption speech action".into()),
        }
    }
}

impl Dialog {
    pub(super) fn caption_text(&mut self, field: usize) -> Result<(), String> {
        let page = self.caption.as_mut().expect("caption form");
        if let Some(&i) = page.inputs.get(field) {
            let value = self.panel.as_ref().expect("caption panel").fields[field].text();
            page.edit(i, Change::Value(value))?;
        }
        Ok(())
    }
}

impl App {
    pub(super) fn open_caption(&mut self) -> Result<(), String> {
        let editor = self.active_editor()?;
        let store = &editor.session.preferences;
        let preferences = preferences::snapshot(store);
        let server = preferences.compute_server_url;
        if server.trim().is_empty() {
            self.ui.dialog = Some(
                Dialog::new(text("Compute server is not configured"), vec![])
                    .warning()
                    .message(text(
                        "Set the Server URL in Preferences before generating speech.",
                    )),
            );
            return Ok(());
        }
        let mut page = Box::new(Page {
            plan: editor.timeline.caption_speech_plan()?,
            server,
            remembered: preferences.last_tts_model,
            settings: Default::default(),
            runtime: Default::default(),
            controls: vec![],
            inputs: vec![],
        });
        let mut dialog = Dialog::new(text(GENERATE), vec![]);
        dialog.panel = Some(page.mount(store, &mut dialog.choices));
        dialog.caption = Some(page);
        self.ui.dialog = Some(dialog);
        Ok(())
    }

    pub(super) fn edit_caption(&mut self, edit: Edit) -> Result<(), String> {
        let Screen::Editor(editor) = &mut self.screen else {
            return Err("No active editor".into());
        };
        let dialog = self
            .ui
            .dialog
            .as_mut()
            .ok_or("Caption configuration closed")?;
        let page = dialog
            .caption
            .as_mut()
            .ok_or("Caption configuration closed")?;
        let focused = match self.ui.controls.focused() {
            Some(Action::Choice(index)) => dialog
                .choices
                .get(index)
                .and_then(|choice| choice.selector.clone()),
            _ => None,
        };
        match edit {
            Edit::Value(i, value) => page.edit(i, Change::Value(&value))?,
            Edit::Audio(i, file) => page.edit(i, Change::Audio(file))?,
            Edit::Activate(i) => match page.controls.get(i).and_then(|c| c.speech.as_deref()) {
                Some(Binding::Generate(server, model)) => {
                    let handle = editor.timeline.start_caption_speech(
                        page.plan.clone(),
                        Options {
                            server_url: server.clone(),
                            model: (**model).clone(),
                            settings: page.settings.clone(),
                        },
                    )?;
                    let mut progress = Dialog::new(text("Generating Speech…"), vec![])
                        .message(format!("{}\n{}", model.label, text("Sending request…")));
                    progress.cancel = true;
                    progress.busy = true;
                    progress.speech_job = Some(Job {
                        label: model.label.clone(),
                        handle,
                        cancelling: false,
                    });
                    self.ui.dialog = Some(progress);
                    return Ok(());
                }
                Some(Binding::Input {
                    part: Part::Audio(file),
                    ..
                }) => {
                    let file = file.clone();
                    self.choose_speech_audio(PathAction::CaptionAudio(i), file.as_deref());
                    return Ok(());
                }
                Some(Binding::Input {
                    part: Part::Remove(_),
                    ..
                }) => {
                    page.edit(i, Change::Activate)?;
                    // Do not transfer focus to a different row or to Generate.
                    self.ui.controls.focus(None);
                }
                _ => page.edit(i, Change::Activate)?,
            },
        }
        dialog.panel = Some(page.mount(&editor.session.preferences, &mut dialog.choices));
        if let Some(id) = focused
            && self.ui.controls.focused().is_some()
        {
            let index = dialog
                .choices
                .iter()
                .position(|choice| choice.selector.as_ref() == Some(&id));
            self.ui.controls.focus(index.map(Action::Choice));
        }
        Ok(())
    }

    pub(super) fn poll_caption(&mut self) -> bool {
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return false;
        };
        if let Some(page) = dialog.caption.as_mut()
            && page.runtime.poll_catalog()
        {
            dialog.panel = Some(page.mount(&editor.session.preferences, &mut dialog.choices));
            return true;
        }
        let Some(job) = &dialog.speech_job else {
            return false;
        };
        let result = match editor.timeline.take_caption_speech_update() {
            None => return false,
            Some(Update::Progress {
                current,
                total,
                message,
                preview,
            }) => {
                if job.cancelling {
                    return false;
                }
                dialog.message = format!(
                    "{}\nChunk {current}/{total} · {message}\n{preview}",
                    job.label
                );
                return true;
            }
            Some(Update::Finished(summary)) if summary.needs_summary() => Some(
                Dialog::new(text("Speech generation finished"), vec![])
                    .message(summary.to_string()),
            ),
            Some(Update::Finished(_)) => None,
            Some(Update::Failed(error)) => {
                Some(Dialog::error(text("Could not generate speech"), vec![]).message(error))
            }
        };
        let closing = std::mem::replace(&mut self.ui.dialog, result);
        self.animate_closed_dialog(closing);
        true
    }
}
