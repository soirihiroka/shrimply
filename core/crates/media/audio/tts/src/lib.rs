mod client;
pub use client::*;

use std::collections::BTreeMap;

pub use panko_core::Fraction;
use serde::{Deserialize, Serialize};
use shrimply_asset::Asset;

const REFERENCE_AUDIO_KEY: &str = "reference_audio";
const LEGACY_REFERENCE_AUDIO_KEY: &str = "voice";

mod fraction_serde {
    pub use panko_core::{deserialize_fraction as deserialize, serialize_fraction as serialize};
}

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
        #[serde(with = "fraction_serde")]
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
    #[serde(default)]
    pub groups: Box<[InputGroup]>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct InputGroup {
    pub key: Box<str>,
    pub label: Box<str>,
    pub inputs: Box<[Box<str>]>,
    #[serde(default)]
    pub default_expanded: bool,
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
        #[serde(with = "fraction_serde")]
        default: Fraction,
        #[serde(with = "fraction_serde")]
        minimum: Fraction,
        #[serde(with = "fraction_serde")]
        maximum: Fraction,
        #[serde(with = "fraction_serde")]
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

macro_rules! common_input_field {
    ($self:expr, $field:ident) => {
        match $self {
            Self::Text { $field, .. }
            | Self::Select { $field, .. }
            | Self::Audio { $field, .. }
            | Self::Toggle { $field, .. }
            | Self::Number { $field, .. }
            | Self::Table { $field, .. } => $field,
        }
    };
}

impl InputDefinition {
    pub fn key(&self) -> &str {
        common_input_field!(self, key)
    }

    pub fn label(&self) -> &str {
        common_input_field!(self, label)
    }

    pub fn visible_when(&self) -> Option<&VisibleWhen> {
        common_input_field!(self, visible_when).as_ref()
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
        if !settings
            .inputs
            .get(input.key())
            .is_some_and(|value| input.accepts(value))
        {
            match input.default_value() {
                Some(value) => settings.inputs.insert(input.key().to_string(), value),
                None => settings.inputs.remove(input.key()),
            };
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

fn set_by_purpose(
    settings: &mut TtsSettings,
    model: &TtsModel,
    purpose: InputPurpose,
    value: TtsValue,
) {
    if let Some(input) = model
        .inputs
        .iter()
        .find(|input| input.purpose() == Some(purpose))
    {
        settings.inputs.insert(input.key().to_string(), value);
    }
}

fn set_timing_input(
    settings: &mut TtsSettings,
    model: &TtsModel,
    purpose: InputPurpose,
    value: Fraction,
) {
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
    set_by_purpose(settings, model, purpose, TtsValue::Number { value });
}

pub fn set_text(settings: &mut TtsSettings, model: &TtsModel, text: String) {
    set_by_purpose(
        settings,
        model,
        InputPurpose::Text,
        TtsValue::Text { value: text },
    );
}

pub fn set_duration(settings: &mut TtsSettings, model: &TtsModel, duration: Fraction) {
    set_timing_input(settings, model, InputPurpose::Duration, duration);
}

pub fn apply_speed_factor(settings: &mut TtsSettings, model: &TtsModel, speed: Fraction) {
    set_timing_input(settings, model, InputPurpose::SpeedFactor, speed);
}

pub fn is_caption_model(model: &TtsModel) -> bool {
    model
        .inputs
        .iter()
        .any(|input| input.purpose() == Some(InputPurpose::Duration))
}
