use panko_core::{deserialize_fraction, fraction_is_finite, serialize_fraction};
use shrimply_compute_client::AudioUpload;
pub use shrimply_compute_client::CancellationToken;

use super::*;

#[derive(Serialize)]
pub struct SpeechRequest {
    model: String,
    inputs: BTreeMap<String, InputValue>,
    #[serde(skip)]
    pub filename: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum InputValue {
    Text {
        value: String,
    },
    Select {
        value: String,
    },
    Audio {
        value: AudioUpload,
    },
    Toggle {
        value: bool,
    },
    Number {
        #[serde(serialize_with = "serialize_fraction")]
        value: Fraction,
    },
    Table {
        rows: Vec<BTreeMap<String, String>>,
    },
}

#[derive(Deserialize)]
pub struct Speech {
    #[serde(with = "serde_bytes")]
    pub wav: Vec<u8>,
    #[serde(deserialize_with = "deserialize_fraction")]
    pub speed_factor: Fraction,
}

#[derive(Deserialize)]
struct ModelsResponse {
    models: Vec<TtsModel>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SpeechEvent {
    Queued { position: usize },
    Progress { message: String },
    Result { result: Speech },
    Error { message: String },
}

pub async fn speech_request(
    model: &TtsModel,
    settings: &TtsSettings,
) -> Result<SpeechRequest, String> {
    tracing::info!(model = %model.id, "Preparing text-to-speech request");
    let raw_model_id = shrimply_compute_client::raw_model_id(&model.id);
    if !settings
        .model
        .as_deref()
        .is_some_and(|saved| shrimply_compute_client::matches_model_id(&model.id, saved))
    {
        return Err("Text-to-speech settings do not match the selected model".into());
    }
    let mut remaining = shrimply_compute_client::MAXIMUM_AUDIO_INPUT_BYTES;
    let mut inputs = BTreeMap::new();
    let mut text = "";
    for definition in model
        .inputs
        .iter()
        .filter(|input| is_visible(input, &settings.inputs))
    {
        let Some(value) = settings.inputs.get(definition.key()) else {
            if matches!(
                definition,
                InputDefinition::Audio {
                    required: false,
                    ..
                }
            ) {
                continue;
            }
            return Err(format!("{} is required", definition.label()));
        };
        if definition.purpose() == Some(InputPurpose::Text)
            && let TtsValue::Text { value } = value
        {
            text = value;
        }
        inputs.insert(
            definition.key().to_string(),
            encode_value(definition, value, &mut remaining).await?,
        );
    }
    tracing::info!(model = %model.id, inputs = inputs.len(), "Prepared text-to-speech request");
    Ok(SpeechRequest {
        model: raw_model_id.to_string(),
        inputs,
        filename: speech_filename(&model.label, text),
    })
}

fn speech_filename(model: &str, text: &str) -> String {
    fn filename_part(value: &str, max_bytes: usize) -> String {
        let mut out = String::new();
        for word in value
            .split(|ch: char| ch.is_control() || ch.is_whitespace() || "<>:\"/\\|?*".contains(ch))
        {
            if word.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
        if out.len() > max_bytes {
            let end = out.floor_char_boundary(max_bytes);
            format!("{}…", out[..end].trim_end())
        } else {
            out
        }
    }

    let model = filename_part(model, 80);
    let model = if model.is_empty() { "TTS" } else { &model };
    let text = filename_part(text, 128);
    if text.is_empty() {
        format!("[{model}].opus")
    } else {
        format!("[{model}] {text}.opus")
    }
}

async fn encode_value(
    definition: &InputDefinition,
    value: &TtsValue,
    remaining: &mut usize,
) -> Result<InputValue, String> {
    let label = definition.label();
    match (definition, value) {
        (
            InputDefinition::Text {
                required,
                max_length,
                ..
            },
            TtsValue::Text { value },
        ) => {
            if *required && value.trim().is_empty() {
                return Err(format!("{label} is required"));
            }
            if value.chars().count() > *max_length {
                return Err(format!("{label} is too long"));
            }
            Ok(InputValue::Text {
                value: value.clone(),
            })
        }
        (InputDefinition::Select { options, .. }, TtsValue::Select { value }) => {
            if !options.iter().any(|option| option.value == *value) {
                return Err(format!("{label} has an invalid value"));
            }
            Ok(InputValue::Select {
                value: value.clone(),
            })
        }
        (InputDefinition::Audio { .. }, TtsValue::Audio { value }) => {
            let data = value.read_bounded_async(*remaining).await?;
            *remaining -= data.len();
            tracing::info!(input = definition.key(), path = %value.path().display(), audio_bytes = data.len(), "Read text-to-speech reference audio");
            Ok(InputValue::Audio {
                value: AudioUpload::Encoded { data },
            })
        }
        (InputDefinition::Toggle { .. }, TtsValue::Toggle { value }) => {
            Ok(InputValue::Toggle { value: *value })
        }
        (
            InputDefinition::Number {
                minimum, maximum, ..
            },
            TtsValue::Number { value },
        ) => {
            if !fraction_is_finite(*value) {
                return Err(format!("{label} has an invalid denominator"));
            }
            if value < minimum || value > maximum {
                return Err(format!("{label} is outside its allowed range"));
            }
            Ok(InputValue::Number { value: *value })
        }
        (InputDefinition::Table { columns, .. }, TtsValue::Table { rows }) => {
            let mut encoded = Vec::with_capacity(rows.len());
            for row in rows {
                if row
                    .keys()
                    .any(|key| columns.iter().all(|column| column.key != *key))
                {
                    return Err(format!("{label} contains unknown columns"));
                }
                let non_empty = row.values().any(|cell| !cell.trim().is_empty());
                for column in columns {
                    let cell = row.get(&column.key).map_or("", String::as_str);
                    if cell.chars().count() > column.max_length {
                        return Err(format!("{} in {label} is too long", column.label));
                    }
                    if non_empty && column.required && cell.trim().is_empty() {
                        return Err(format!("{} is required in {label}", column.label));
                    }
                }
                if non_empty {
                    encoded.push(row.clone());
                }
            }
            Ok(InputValue::Table { rows: encoded })
        }
        _ => Err(format!("{label} has the wrong value type")),
    }
}

pub async fn models(server_url: &str) -> Result<Vec<TtsModel>, String> {
    tracing::info!(server_url, "Requesting text-to-speech models");
    shrimply_compute_client::get_msgpack::<ModelsResponse>(server_url, "/tts/models")
        .await
        .map(|response| response.models)
}

pub async fn synthesize(
    server_url: &str,
    cancellation: &CancellationToken,
    request: &SpeechRequest,
    mut on_progress: impl FnMut(&str) -> bool,
) -> Result<Speech, String> {
    tracing::info!(server_url, "Sending text-to-speech request");
    let (mut stream, _job) = shrimply_compute_client::stream_msgpack(
        server_url,
        "/speech",
        request,
        cancellation,
        shrimply_compute_client::MAXIMUM_COMPUTE_EVENT_BYTES,
    )
    .await?;
    loop {
        let progress = match stream.next::<SpeechEvent>(cancellation).await? {
            SpeechEvent::Queued { position } => shrimply_compute_client::queued_status(position),
            SpeechEvent::Progress { message } => message,
            SpeechEvent::Result { result } => {
                if cancellation.is_cancelled() {
                    return Err("Speech generation cancelled".into());
                }
                return Ok(result);
            }
            SpeechEvent::Error { message } => return Err(message),
        };
        if !on_progress(&progress) {
            cancellation.cancel();
            return Err("Speech generation cancelled".into());
        }
    }
}
