#[cfg(not(target_arch = "wasm32"))]
mod client;
#[cfg(not(target_arch = "wasm32"))]
pub use client::*;
use std::collections::BTreeMap;
use std::path::Path;

pub use panko_core::Fraction;
use panko_core::{deserialize_fraction, serialize_fraction};
use serde::{Deserialize, Serialize};
use shrimply_asset::Asset;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct VideoGenerationSettings {
    pub model: Option<String>,
    #[serde(default)]
    pub inputs: BTreeMap<String, VideoGenerationValue>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VideoGenerationValue {
    Text {
        value: String,
    },
    Select {
        value: String,
    },
    Number {
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        value: Fraction,
    },
    Media {
        items: Vec<MediaAsset>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MediaAsset {
    pub kind: MediaKind,
    pub value: Asset,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct VideoGenerationModel {
    pub id: String,
    pub label: String,
    pub inputs: Vec<InputDefinition>,
    pub output: ModelOutput,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub struct ModelOutput {
    pub video: bool,
    pub audio: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputDefinition {
    Text {
        key: String,
        label: String,
        default: String,
        required: bool,
        multiline: bool,
        max_length: usize,
        visible_when: Option<VisibleWhen>,
    },
    Select {
        key: String,
        label: String,
        options: Vec<SelectOption>,
        default: String,
        visible_when: Option<VisibleWhen>,
    },
    Number {
        key: String,
        label: String,
        #[serde(deserialize_with = "deserialize_fraction")]
        default: Fraction,
        #[serde(deserialize_with = "deserialize_fraction")]
        minimum: Fraction,
        #[serde(deserialize_with = "deserialize_fraction")]
        maximum: Fraction,
        #[serde(deserialize_with = "deserialize_fraction")]
        step: Fraction,
        presentation: NumberPresentation,
        visible_when: Option<VisibleWhen>,
    },
    Media {
        key: String,
        label: String,
        accepted: Vec<MediaKind>,
        minimum_items: usize,
        maximum_items: usize,
        ordered: bool,
        visible_when: Option<VisibleWhen>,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct VisibleWhen {
    pub input: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum NumberPresentation {
    Number,
    Slider,
}

impl InputDefinition {
    pub fn key(&self) -> &str {
        match self {
            Self::Text { key, .. }
            | Self::Select { key, .. }
            | Self::Number { key, .. }
            | Self::Media { key, .. } => key,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Text { label, .. }
            | Self::Select { label, .. }
            | Self::Number { label, .. }
            | Self::Media { label, .. } => label,
        }
    }

    pub fn visible_when(&self) -> Option<&VisibleWhen> {
        match self {
            Self::Text { visible_when, .. }
            | Self::Select { visible_when, .. }
            | Self::Number { visible_when, .. }
            | Self::Media { visible_when, .. } => visible_when.as_ref(),
        }
    }

    fn default_value(&self) -> VideoGenerationValue {
        match self {
            Self::Text { default, .. } => VideoGenerationValue::Text {
                value: default.clone(),
            },
            Self::Select { default, .. } => VideoGenerationValue::Select {
                value: default.clone(),
            },
            Self::Number { default, .. } => VideoGenerationValue::Number { value: *default },
            Self::Media { .. } => VideoGenerationValue::Media { items: Vec::new() },
        }
    }

    fn accepts(&self, value: &VideoGenerationValue) -> bool {
        match (self, value) {
            (Self::Text { .. }, VideoGenerationValue::Text { .. })
            | (Self::Number { .. }, VideoGenerationValue::Number { .. }) => true,
            (Self::Select { options, .. }, VideoGenerationValue::Select { value }) => {
                options.iter().any(|option| option.value == *value)
            }
            (
                Self::Media {
                    accepted,
                    maximum_items,
                    ..
                },
                VideoGenerationValue::Media { items },
            ) => {
                items.len() <= *maximum_items
                    && items.iter().all(|item| accepted.contains(&item.kind))
            }
            _ => false,
        }
    }
}

pub fn media_kind(path: &Path) -> Option<MediaKind> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" => Some(MediaKind::Image),
        "mp4" | "mov" | "mkv" | "webm" => Some(MediaKind::Video),
        "wav" | "mp3" | "flac" | "ogg" | "opus" | "m4a" | "aac" => Some(MediaKind::Audio),
        _ => None,
    }
}

pub fn sync_settings(settings: &mut VideoGenerationSettings, model: &VideoGenerationModel) {
    settings.model = Some(model.id.clone());
    settings.inputs.retain(|key, value| {
        model
            .inputs
            .iter()
            .find(|input| input.key() == key)
            .is_some_and(|input| input.accepts(value))
    });
    for input in &model.inputs {
        settings
            .inputs
            .entry(input.key().to_string())
            .or_insert_with(|| input.default_value());
    }
}

pub fn is_visible(
    input: &InputDefinition,
    values: &BTreeMap<String, VideoGenerationValue>,
) -> bool {
    let Some(condition) = input.visible_when() else {
        return true;
    };
    let Some(VideoGenerationValue::Select { value }) = values.get(&condition.input) else {
        return false;
    };
    condition.values.contains(value)
}
