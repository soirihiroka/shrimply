mod client;
pub use client::*;
use std::collections::BTreeMap;

pub use panko_core::Fraction;
use panko_core::{deserialize_fraction, serialize_fraction};
use serde::{Deserialize, Serialize};
use shrimply_asset::Asset;
const REFERENCE_AUDIO_KEY: &str = "reference_audio";
const LEGACY_REFERENCE_AUDIO_KEY: &str = "voice";

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct TtsSettings {
    pub model: Option<String>,
    #[serde(default)]
    pub inputs: BTreeMap<String, TtsValue>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TtsValue {
    Text {
        value: String,
    },
    Select {
        value: String,
    },
    Audio {
        value: Asset,
    },
    Toggle {
        value: bool,
    },
    Number {
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        value: Fraction,
    },
    Table {
        rows: Vec<BTreeMap<String, String>>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TtsModel {
    pub id: String,
    pub label: String,
    pub inputs: Vec<InputDefinition>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputDefinition {
    Text {
        key: String,
        label: String,
        default: String,
        required: bool,
        multiline: bool,
        max_length: usize,
        purpose: Option<InputPurpose>,
        visible_when: Option<VisibleWhen>,
    },
    Select {
        key: String,
        label: String,
        options: Vec<SelectOption>,
        default: String,
        visible_when: Option<VisibleWhen>,
    },
    Audio {
        key: String,
        label: String,
        required: bool,
        visible_when: Option<VisibleWhen>,
    },
    Toggle {
        key: String,
        label: String,
        default: bool,
        visible_when: Option<VisibleWhen>,
    },
    Number {
        key: String,
        label: String,
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        default: Fraction,
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        minimum: Fraction,
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        maximum: Fraction,
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        step: Fraction,
        presentation: NumberPresentation,
        purpose: Option<InputPurpose>,
        visible_when: Option<VisibleWhen>,
    },
    Table {
        key: String,
        label: String,
        columns: Vec<TableColumn>,
        visible_when: Option<VisibleWhen>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct VisibleWhen {
    pub input: String,
    pub values: Vec<ConditionValue>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ConditionValue {
    Text(String),
    Toggle(bool),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub purpose: Option<InputPurpose>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputPurpose {
    Text,
    Duration,
    SpeedFactor,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberPresentation {
    Number,
    Slider,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TableColumn {
    pub key: String,
    pub label: String,
    pub required: bool,
    pub max_length: usize,
}

impl InputDefinition {
    pub fn key(&self) -> &str {
        match self {
            Self::Text { key, .. }
            | Self::Select { key, .. }
            | Self::Audio { key, .. }
            | Self::Toggle { key, .. }
            | Self::Number { key, .. }
            | Self::Table { key, .. } => key,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Text { label, .. }
            | Self::Select { label, .. }
            | Self::Audio { label, .. }
            | Self::Toggle { label, .. }
            | Self::Number { label, .. }
            | Self::Table { label, .. } => label,
        }
    }

    pub fn visible_when(&self) -> Option<&VisibleWhen> {
        match self {
            Self::Text { visible_when, .. }
            | Self::Select { visible_when, .. }
            | Self::Audio { visible_when, .. }
            | Self::Toggle { visible_when, .. }
            | Self::Number { visible_when, .. }
            | Self::Table { visible_when, .. } => visible_when.as_ref(),
        }
    }

    pub fn purpose(&self) -> Option<InputPurpose> {
        match self {
            Self::Text { purpose, .. } | Self::Number { purpose, .. } => *purpose,
            _ => None,
        }
    }

    fn default_value(&self) -> Option<TtsValue> {
        match self {
            Self::Text { default, .. } => Some(TtsValue::Text {
                value: default.clone(),
            }),
            Self::Select { default, .. } => Some(TtsValue::Select {
                value: default.clone(),
            }),
            Self::Audio { .. } => None,
            Self::Toggle { default, .. } => Some(TtsValue::Toggle { value: *default }),
            Self::Number { default, .. } => Some(TtsValue::Number { value: *default }),
            Self::Table { .. } => Some(TtsValue::Table { rows: Vec::new() }),
        }
    }

    fn accepts(&self, value: &TtsValue) -> bool {
        match (self, value) {
            (Self::Text { .. }, TtsValue::Text { .. })
            | (Self::Audio { .. }, TtsValue::Audio { .. })
            | (Self::Toggle { .. }, TtsValue::Toggle { .. })
            | (Self::Number { .. }, TtsValue::Number { .. })
            | (Self::Table { .. }, TtsValue::Table { .. }) => true,
            (Self::Select { options, .. }, TtsValue::Select { value }) => {
                options.iter().any(|option| option.value == *value)
            }
            _ => false,
        }
    }
}

pub fn is_caption_input(input: &InputDefinition) -> bool {
    match input {
        InputDefinition::Text { purpose, .. } | InputDefinition::Number { purpose, .. } => {
            !matches!(
                purpose,
                Some(InputPurpose::Text | InputPurpose::Duration | InputPurpose::SpeedFactor)
            )
        }
        InputDefinition::Select { options, .. } => !options.iter().any(|option| {
            matches!(
                option.purpose,
                Some(InputPurpose::Duration | InputPurpose::SpeedFactor)
            )
        }),
        _ => true,
    }
}

pub fn sync_settings(settings: &mut TtsSettings, model: &TtsModel) {
    settings.model = Some(model.id.clone());
    if model
        .inputs
        .iter()
        .any(|input| input.key() == REFERENCE_AUDIO_KEY)
        && let Some(value) = settings.inputs.remove(LEGACY_REFERENCE_AUDIO_KEY)
    {
        settings
            .inputs
            .entry(REFERENCE_AUDIO_KEY.to_string())
            .or_insert(value);
    }
    for input in &model.inputs {
        let valid = settings
            .inputs
            .get(input.key())
            .is_some_and(|value| input.accepts(value));
        if !valid {
            if let Some(value) = input.default_value() {
                settings.inputs.insert(input.key().to_string(), value);
            } else {
                settings.inputs.remove(input.key());
            }
        }
    }
}

pub fn is_visible(input: &InputDefinition, values: &BTreeMap<String, TtsValue>) -> bool {
    let Some(condition) = input.visible_when() else {
        return true;
    };
    let Some(value) = values.get(&condition.input) else {
        return false;
    };
    condition
        .values
        .iter()
        .any(|expected| match (expected, value) {
            (ConditionValue::Text(expected), TtsValue::Select { value }) => expected == value,
            (ConditionValue::Toggle(expected), TtsValue::Toggle { value }) => expected == value,
            _ => false,
        })
}

pub fn set_text(settings: &mut TtsSettings, model: &TtsModel, text: String) {
    if let Some(input) = model
        .inputs
        .iter()
        .find(|input| input.purpose() == Some(InputPurpose::Text))
    {
        settings
            .inputs
            .insert(input.key().to_string(), TtsValue::Text { value: text });
    }
}

pub fn set_duration(settings: &mut TtsSettings, model: &TtsModel, duration: Fraction) {
    set_timing_mode(settings, model, InputPurpose::Duration);
    if let Some(input) = model
        .inputs
        .iter()
        .find(|input| input.purpose() == Some(InputPurpose::Duration))
    {
        settings.inputs.insert(
            input.key().to_string(),
            TtsValue::Number { value: duration },
        );
    }
}

pub fn apply_speed_factor(settings: &mut TtsSettings, model: &TtsModel, speed: Fraction) {
    set_timing_mode(settings, model, InputPurpose::SpeedFactor);
    if let Some(input) = model
        .inputs
        .iter()
        .find(|input| input.purpose() == Some(InputPurpose::SpeedFactor))
    {
        settings
            .inputs
            .insert(input.key().to_string(), TtsValue::Number { value: speed });
    }
}

fn set_timing_mode(settings: &mut TtsSettings, model: &TtsModel, purpose: InputPurpose) {
    if let Some((input, option)) = model.inputs.iter().find_map(|input| {
        let InputDefinition::Select { options, .. } = input else {
            return None;
        };
        options
            .iter()
            .find(|option| option.purpose == Some(purpose))
            .map(|option| (input, option))
    }) {
        settings.inputs.insert(
            input.key().to_string(),
            TtsValue::Select {
                value: option.value.clone(),
            },
        );
    }
}

pub fn is_caption_model(model: &TtsModel) -> bool {
    model
        .inputs
        .iter()
        .any(|input| input.purpose() == Some(InputPurpose::Duration))
}
