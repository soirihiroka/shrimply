//! Lower a speech editor directly into ordinary inspector controls.
use std::{path::PathBuf, sync::Arc};

use panko_core::fraction_as_f64;
use shrimply_editor_state::preferences;
use shrimply_tts::{InputDefinition, TtsModel, TtsValue, is_visible};

use super::{ConfigurationKind, EditorPresentation, TtsInputEdit as Edit};
use crate::{
    ActionButtonStyle, ControlKind as Kind, InspectorControl as Control, InspectorController,
    InspectorTarget, NumberSpec,
};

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

fn selector(path: &str, label: &str, value: &str, choices: Vec<(String, String)>) -> Control {
    let (values, labels) = choices.into_iter().unzip();
    Control::new(Kind::Selector, path, label)
        .value(value)
        .choices(values, labels)
}

impl Control {
    pub fn speech_input_edit(&self, part: &Part, change: Change<'_>) -> Result<Edit, String> {
        Ok(match (part, change) {
            (Part::Text(_), Change::Value(value)) => Edit::Text(value.into()),
            (Part::Value, Change::Value(value)) => match self.kind {
                Kind::Selector => Edit::Select(value.into()),
                Kind::Boolean => Edit::Toggle(value.parse().map_err(|_| "Invalid toggle value")?),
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
        })
    }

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
        let status_text = if !self.status.is_empty() {
            self.status.as_str()
        } else if !self.catalog_status.is_empty() {
            self.catalog_status.as_str()
        } else {
            super::READY_STATUS
        };
        let status = Control::speech_status(status_text, self.loading || self.running);
        let generate_label = if self.running {
            super::CANCEL_LABEL
        } else if self.generated {
            super::REGENERATE_LABEL
        } else {
            super::GENERATE_LABEL
        };
        let generate = Control::new(Kind::Action, "/source/generate", generate_label)
            .sensitive(self.model.is_some() && !self.cancelling)
            .action_style(ActionButtonStyle::Primary);
        let sensitive = !self.running;
        let server = self.server_url;
        let has_models = !self.models.is_empty();
        let mut controls = vec![
            selector(
                "/source/model",
                super::MODEL_LABEL,
                self.model.as_ref().map_or("", |m| &m.id),
                self.models,
            )
            .sensitive(!self.running && has_models)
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
            for def in model.inputs.iter().filter(|d| {
                (self.kind == ConfigurationKind::Regular || shrimply_tts::is_caption_input(d))
                    && is_visible(d, &self.settings.inputs)
            }) {
                let key = def.key().to_owned();
                let path = format!(
                    "/source/inputs/{}",
                    key.replace('~', "~0").replace('/', "~1")
                );
                let mut push = |control: Control, part| {
                    controls.push(control.sensitive(sensitive).bound(Binding::Input {
                        model: model.clone(),
                        key: key.clone(),
                        part,
                    }));
                };
                let stored = self.settings.inputs.get(&key);
                match def {
                    InputDefinition::Text {
                        label,
                        default,
                        multiline,
                        max_length,
                        ..
                    } => {
                        let val = match stored {
                            Some(TtsValue::Text { value }) => value.as_str(),
                            _ => default.as_str(),
                        };
                        push(
                            Control::new(
                                if *multiline {
                                    Kind::MultilineText
                                } else {
                                    Kind::Text
                                },
                                path,
                                label,
                            )
                            .value(val),
                            Part::Text(*max_length),
                        );
                    }
                    InputDefinition::Select {
                        label,
                        options,
                        default,
                        ..
                    } => {
                        let val = match stored {
                            Some(TtsValue::Select { value }) => value.as_str(),
                            _ => default.as_str(),
                        };
                        let choices = options
                            .iter()
                            .map(|o| (o.value.clone(), o.label.clone()))
                            .collect();
                        push(selector(&path, label, val, choices), Part::Value);
                    }
                    InputDefinition::Toggle { label, default, .. } => {
                        let val = match stored {
                            Some(TtsValue::Toggle { value }) => *value,
                            _ => *default,
                        };
                        push(
                            Control::new(Kind::Boolean, path, label).value(val.to_string()),
                            Part::Value,
                        );
                    }
                    InputDefinition::Number {
                        label,
                        default,
                        minimum,
                        maximum,
                        step,
                        ..
                    } => {
                        let val = match stored {
                            Some(TtsValue::Number { value }) => *value,
                            _ => *default,
                        };
                        let number = NumberSpec {
                            minimum: fraction_as_f64(*minimum),
                            maximum: fraction_as_f64(*maximum),
                            drag_step: fraction_as_f64(*step),
                            digits: super::decimal_places(*step) as i32,
                            unit: "",
                        };
                        push(
                            Control::new(Kind::Number, path, label)
                                .value(fraction_as_f64(val).to_string())
                                .number(number),
                            Part::Value,
                        );
                    }
                    InputDefinition::Audio { label, .. } => {
                        let file = match stored {
                            Some(TtsValue::Audio { value }) => Some(value.path().to_path_buf()),
                            _ => None,
                        };
                        push(Control::new(Kind::Action, &path, label), Part::Audio(file));
                    }
                    InputDefinition::Table { label, columns, .. } => {
                        push(
                            Control::new(Kind::ReadOnly, &path, label).read_only(),
                            Part::Value,
                        );
                        let rows = match stored {
                            Some(TtsValue::Table { rows }) => rows.as_slice(),
                            _ => &[],
                        };
                        for (row, values) in rows.iter().enumerate() {
                            for (column, col) in columns.iter().enumerate() {
                                let value = values.get(&col.key).map_or("", String::as_str);
                                push(
                                    Control::new(
                                        Kind::Text,
                                        format!("{path}/{row}/{column}"),
                                        &col.label,
                                    )
                                    .value(value),
                                    Part::Cell {
                                        row,
                                        column,
                                        limit: col.max_length,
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
            controls.push(generate.bound(if self.running {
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
    Audio(Option<super::ReferenceAudio>),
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
                if self.tts_running(target) {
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
                let edit = control.speech_input_edit(part, change)?;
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
