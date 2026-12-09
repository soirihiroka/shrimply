use serde_json::{Value, json};
use shrimply_project_document::project::{
    AudioItem, AudioSource, AudioSpeedMethod, ItemAddress, RepeatStrategy, Time,
    default_playback_speed,
};

use shrimply_inspector_core::{
    ControlKind, InspectorControl, InspectorDetail, InspectorRuntime, InspectorSection,
    LayeredState, NumberSpec,
    video::playback::{repeat_control, speed_control},
};

use super::{
    BasicInspectorAction, CategoryIcon, InspectorCategory, InspectorItem, InspectorListItem,
    detail_item, text,
};

pub(super) fn categories(
    address: &ItemAddress,
    value: &Value,
    details: &[InspectorDetail],
    runtime: InspectorRuntime,
) -> Vec<InspectorCategory> {
    let audio: AudioItem =
        serde_json::from_value(value.clone()).expect("audio inspector value must be valid");
    let current_gain = audio
        .gain
        .decibels
        .value_at(runtime.local_time.unwrap_or(Time::ZERO));
    let mut output = InspectorSection::default();
    output.add(
        InspectorControl::new(ControlKind::Boolean, "/enabled", "Enabled")
            .value(audio.enabled.to_string()),
    );
    output.add(gain_control(&audio.gain.decibels, current_gain, runtime));
    let output = InspectorItem::new("output", "Output", output)
        .reset(BasicInspectorAction::ResetAudioOutput)
        .boxed();
    let mut items = vec![output];
    if let Some(card) = shrimply_inspector_core::live::audio_card(address, &audio, runtime) {
        items.insert(0, super::video::inspector_item(card).boxed());
    }
    if matches!(audio.source, AudioSource::Tts(_)) {
        let mut section = InspectorSection::default();
        section.add(InspectorControl::new(
            ControlKind::TtsEditor,
            "/source",
            "Text to Speech",
        ));
        items.push(
            InspectorItem::new("tts", "Text to Speech", section)
                .reset(BasicInspectorAction::Reset {
                    path: "/source".into(),
                    value: serde_json::to_value(AudioSource::Tts(Default::default()))
                        .expect("default TTS settings must serialize"),
                })
                .boxed(),
        );
    }
    if let AudioSource::Generator(generator) = &audio.source {
        items.push(super::audio_generator::item(generator, runtime).boxed());
    } else {
        items.push(playback_item(&audio, value));
    }
    items.extend(audio.modifiers.iter().enumerate().map(|(index, modifier)| {
        super::audio_modifiers::item(modifier, index, audio.modifiers.len(), runtime).boxed()
    }));
    items.push(super::modifiers::menu(
        ControlKind::AudioModifierMenu,
        shrimply_inspector_core::audio_modifier_catalog()
            .into_iter()
            .map(|c| (c.key, c.label.to_string(), c.search_text)),
    ));
    let mut info = Vec::new();
    if matches!(
        audio.source,
        AudioSource::Media | AudioSource::Tts(_) | AudioSource::Live(_)
    ) && !audio.file.as_os_str().is_empty()
    {
        let mut section = InspectorSection::default();
        section.add(
            InspectorControl::new(
                ControlKind::BeatDetection,
                "/beat_detection",
                "Beat Detection",
            )
            .target(audio.id)
            .subtitle("Analyze this clip for beat-grid snapping")
            .value(audio.beat_detection.to_string()),
        );
        info.push(InspectorListItem::Flat(section));
    }
    info.push(detail_item(details));
    vec![
        InspectorCategory::effect("audio", items),
        InspectorCategory {
            key: "info",
            label: "Info",
            icon: CategoryIcon::Info,
            items: info,
        },
    ]
}

fn gain_control(
    timeline: &shrimply_property_model::timeline_value::TimelineValue<f32>,
    current: f32,
    runtime: InspectorRuntime,
) -> InspectorControl {
    InspectorControl::new(ControlKind::LayeredNumber, "/gain/decibels", "Level")
        .value(current.to_string())
        .number(NumberSpec {
            minimum: -60.0,
            maximum: 36.0,
            drag_step: 0.01,
            digits: 2,
            unit: "dB",
        })
        .layered("/gain/decibels", LayeredState::from(timeline))
        .timeline(
            timeline.id,
            shrimply_inspector_core::keyframe_graph::scalar_graph(timeline, runtime, f64::from),
        )
        .live_commit("audio-gain")
}

fn playback_item(audio: &AudioItem, value: &Value) -> InspectorListItem {
    let mut section = InspectorSection::default();
    section.add(speed_control(audio.playback_speed));
    section.add(shrimply_inspector_core::selector::selector(
        "/speed_method",
        "Speed method",
        text(value, "/speed_method"),
        [
            ("naive".to_string(), "Naive".to_string()),
            ("preserve_pitch".to_string(), "Preserve pitch".to_string()),
        ],
    ));
    section.add(repeat_control(audio.repeat_strategy));
    InspectorItem::new("playback", "Playback", section)
        .reset(BasicInspectorAction::ResetFields {
            values: vec![
                (
                    "/playback_speed".into(),
                    panko_core::serialize_fraction(
                        &default_playback_speed(),
                        serde_json::value::Serializer,
                    )
                    .expect("default playback speed must serialize"),
                ),
                ("/speed_method".into(), json!(AudioSpeedMethod::default())),
                ("/repeat_strategy".into(), json!(RepeatStrategy::default())),
            ],
        })
        .boxed()
}
