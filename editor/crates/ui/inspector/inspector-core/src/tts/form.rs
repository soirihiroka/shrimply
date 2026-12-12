//! Lower a speech editor into ordinary inspector properties for hosts that
//! render sections directly. Only the active model is shared by the controls.
use super::{EditorPresentation, TtsChoice, TtsEditorControl as Field, TtsInputEdit as Edit};
use crate::{
    ActionButtonStyle, ControlKind as Kind, InspectorControl as Control, InspectorController,
    InspectorTarget, NumberSpec,
};
use panko_core::fraction_as_f64;
use shrimply_editor_state::preferences;
use shrimply_tts::TtsModel;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    Status,
    Model(String),
    Retry(String),
    Generate(String, Arc<TtsModel>),
    Cancel,
    Input {
        model: Arc<TtsModel>,
        key: String,
        part: Part,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Value,
    Audio(Option<PathBuf>),
    Text(usize),
    Cell {
        row: usize,
        column: usize,
        limit: usize,
    },
    Add,
    Remove(usize),
}

impl Field {
    pub fn key(&self) -> &str {
        match self {
            Self::Text { key, .. }
            | Self::Select { key, .. }
            | Self::Toggle { key, .. }
            | Self::Number { key, .. }
            | Self::Audio { key, .. }
            | Self::Table { key, .. } => key,
        }
    }
}

fn selector(path: &str, label: &str, value: &str, choices: Vec<TtsChoice>) -> Control {
    let (values, labels) = choices.into_iter().map(|c| (c.value, c.label)).unzip();
    Control::new(Kind::Selector, path, label)
        .value(value)
        .choices(values, labels)
}

impl Control {
    pub fn speech_status(message: &str, busy: bool) -> Self {
        Control::new(Kind::ReadOnly, "/source/status", message)
            .busy(busy)
            .read_only()
            .bound(Binding::Status)
    }

    fn bound(mut self, binding: Binding) -> Self {
        self.speech = Some(Box::new(binding));
        self
    }
}

impl EditorPresentation {
    pub fn into_controls(self) -> Vec<Control> {
        let actions = self.actions();
        let status = Control::speech_status(actions.status, actions.busy);
        let model_sensitive = actions.model_sensitive;
        let sensitive = actions.inputs_sensitive;
        let generate = Control::new(Kind::Action, "/source/generate", actions.generate_label)
            .sensitive(actions.generate_sensitive)
            .action_style(ActionButtonStyle::Primary);
        let server = self.server_url;
        let mut controls = vec![
            selector(
                "/source/model",
                super::MODEL_LABEL,
                self.model.as_ref().map_or("", |m| &m.id),
                self.models,
            )
            .sensitive(model_sensitive)
            .bound(Binding::Model(server.clone())),
        ];
        if self.can_retry {
            controls.push(
                Control::new(Kind::Action, "/source/retry", super::RETRY_LABEL)
                    .bound(Binding::Retry(server.clone())),
            );
        }
        let model = self.model.map(Arc::new);
        if let Some(model) = &model {
            for field in self.controls {
                let key = field.key().to_owned();
                let path = format!(
                    "/source/inputs/{}",
                    key.replace('~', "~0").replace('/', "~1")
                );
                let mut push = |control: Control, part| {
                    controls.push(control.sensitive(sensitive).bound(Binding::Input {
                        model: model.clone(),
                        key: key.clone(),
                        part,
                    }))
                };
                match field {
                    Field::Text {
                        label,
                        value,
                        multiline,
                        max_length,
                        ..
                    } => {
                        let kind = if multiline {
                            Kind::MultilineText
                        } else {
                            Kind::Text
                        };
                        push(
                            Control::new(kind, path, label).value(value),
                            Part::Text(max_length),
                        );
                    }
                    Field::Select {
                        label,
                        value,
                        choices,
                        ..
                    } => push(selector(&path, &label, &value, choices), Part::Value),
                    Field::Toggle { label, value, .. } => push(
                        Control::new(Kind::Boolean, path, label).value(value.to_string()),
                        Part::Value,
                    ),
                    Field::Number {
                        label,
                        value,
                        minimum,
                        maximum,
                        step,
                        digits,
                        ..
                    } => {
                        let number = NumberSpec {
                            minimum: fraction_as_f64(minimum),
                            maximum: fraction_as_f64(maximum),
                            drag_step: fraction_as_f64(step),
                            digits: digits as i32,
                            unit: "",
                        };
                        push(
                            Control::new(Kind::Number, path, label)
                                .value(fraction_as_f64(value).to_string())
                                .number(number),
                            Part::Value,
                        );
                    }
                    Field::Audio {
                        label, path: file, ..
                    } => {
                        push(Control::new(Kind::Action, &path, label), Part::Audio(file));
                    }
                    Field::Table {
                        label,
                        columns,
                        rows,
                        ..
                    } => {
                        push(
                            Control::new(Kind::ReadOnly, &path, label).read_only(),
                            Part::Value,
                        );
                        for (row, values) in rows.into_iter().enumerate() {
                            for (column, def) in columns.iter().enumerate() {
                                let value = values.get(&def.key).cloned().unwrap_or_default();
                                push(
                                    Control::new(
                                        Kind::Text,
                                        format!("{path}/{row}/{column}"),
                                        &def.label,
                                    )
                                    .value(value),
                                    Part::Cell {
                                        row,
                                        column,
                                        limit: def.max_length,
                                    },
                                );
                            }
                            push(
                                Control::new(
                                    Kind::Action,
                                    format!("{path}/{row}/remove"),
                                    super::REMOVE_ROW_LABEL,
                                ),
                                Part::Remove(row),
                            );
                        }
                        push(
                            Control::new(Kind::Action, format!("{path}/add"), super::ADD_ROW_LABEL),
                            Part::Add,
                        );
                    }
                }
            }
        }
        controls.push(status);
        if let Some(model) = model {
            controls.push(generate.bound(if self.generation.running {
                Binding::Cancel
            } else {
                Binding::Generate(server, model)
            }));
        }
        controls
    }
}

pub enum Change<'a> {
    Value(&'a str),
    Activate,
    #[cfg(target_arch = "wasm32")]
    Audio(Option<shrimply_project_document::project::Asset>),
    #[cfg(not(target_arch = "wasm32"))]
    Audio(Option<PathBuf>),
}

impl InspectorController {
    pub fn apply_speech_control(
        &self,
        target: &InspectorTarget,
        control: &Control,
        change: Change<'_>,
    ) -> Result<(), String> {
        if self.target() != *target || !control.value_editable() {
            return Err("Speech control is no longer available".into());
        }
        let binding = control.speech.as_deref().ok_or("Missing speech control")?;
        match (binding, change) {
            (Binding::Retry(server), Change::Activate) => self.retry_tts_models(server),
            (Binding::Cancel, Change::Activate) => self.cancel_tts_generation(target)?,
            (Binding::Generate(server, model), Change::Activate) => {
                if self.tts_generation(target).running {
                    return Err("Speech generation is already running".into());
                }
                self.finish_live_edit();
                self.toggle_tts_generation(target, server, model)?;
                preferences::set_last_tts_model(self.preferences(), &model.id);
            }
            (Binding::Model(server), Change::Value(value)) => {
                self.select_tts_model(target, server, value)?;
                preferences::set_last_tts_model(self.preferences(), value);
            }
            (Binding::Input { model, key, part }, change) => {
                let edit = match (part, change) {
                    (Part::Text(_), Change::Value(value)) => Edit::Text(value.into()),
                    (Part::Value, Change::Value(value)) => match control.kind {
                        Kind::Selector => Edit::Select(value.into()),
                        Kind::Boolean => {
                            Edit::Toggle(value.parse().map_err(|_| "Invalid toggle value")?)
                        }
                        Kind::Number => Edit::Number(
                            shrimply_components_core::number::parse_fraction(value)
                                .ok_or("Invalid speech parameter")?,
                        ),
                        _ => return Err("Unsupported speech input".into()),
                    },
                    (Part::Cell { row, column, .. }, Change::Value(value)) => Edit::TableCell {
                        row: *row,
                        column: *column,
                        value: value.into(),
                    },
                    (Part::Audio(_), Change::Audio(audio)) => Edit::Audio(audio),
                    (Part::Add, Change::Activate) => Edit::AddTableRow,
                    (Part::Remove(row), Change::Activate) => Edit::RemoveTableRow(*row),
                    _ => return Err("Invalid speech input".into()),
                };
                // Text retains its local draft. A provisional number drag needs
                // a player revision for the undo transaction to observe it.
                if self.edit_tts_input(target, model, key, edit)? && control.kind != Kind::Number {
                    return Ok(());
                }
            }
            _ => return Err("Invalid speech action".into()),
        }
        use shrimply_editor_state::player_state;
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}
