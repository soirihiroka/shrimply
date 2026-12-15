use super::*;
use panko_core::fraction_from_integer;

fn sel(
    key: &str,
    label: &str,
    options: &[(&str, &str)],
    default: &str,
    visible_when: Option<VisibleWhen>,
) -> InputDefinition {
    InputDefinition::Select {
        key: key.into(),
        label: label.into(),
        options: options
            .iter()
            .map(|&(value, label)| SelectOption {
                value: value.into(),
                label: label.into(),
            })
            .collect(),
        default: default.into(),
        visible_when,
    }
}

fn vis(input: &str, value: &str) -> Option<VisibleWhen> {
    Some(VisibleWhen {
        input: input.into(),
        values: vec![value.into()],
    })
}

fn prompt_input() -> InputDefinition {
    InputDefinition::Text {
        key: "prompt".into(),
        label: "Prompt".into(),
        default: String::new(),
        required: true,
        multiline: true,
        max_length: 16_384,
        visible_when: None,
    }
}

fn video_inputs() -> Vec<InputDefinition> {
    vec![
        sel(
            "workflow",
            "Workflow",
            &[
                ("t2v", "Text to video"),
                ("i2v", "First/last frame to video"),
                ("ref2v", "Reference images to video"),
            ],
            "t2v",
            None,
        ),
        prompt_input(),
        sel(
            "aspect_ratio",
            "Aspect ratio",
            &[("16:9", "Landscape · 16:9"), ("9:16", "Portrait · 9:16")],
            "16:9",
            None,
        ),
        sel(
            "resolution",
            "Resolution",
            &[
                ("360p", "360p"),
                ("720p", "720p"),
                ("1080p", "1080p"),
                ("4k", "4K"),
            ],
            "720p",
            None,
        ),
        InputDefinition::Number {
            key: "duration".into(),
            label: "Duration (seconds)".into(),
            default: fraction_from_integer(10),
            minimum: fraction_from_integer(3),
            maximum: fraction_from_integer(15),
            step: fraction_from_integer(1),
            presentation: NumberPresentation::Number,
            visible_when: None,
        },
        InputDefinition::Media {
            key: "first_frame".into(),
            label: "First frame".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 0,
            maximum_items: 1,
            ordered: false,
            visible_when: vis("workflow", "i2v"),
        },
        InputDefinition::Media {
            key: "last_frame".into(),
            label: "Last frame".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 0,
            maximum_items: 1,
            ordered: false,
            visible_when: vis("workflow", "i2v"),
        },
        InputDefinition::Media {
            key: "references".into(),
            label: "Reference images".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 1,
            maximum_items: 6,
            ordered: false,
            visible_when: vis("workflow", "ref2v"),
        },
    ]
}

pub fn video_model(id: String, label: String) -> VideoGenerationModel {
    VideoGenerationModel {
        id,
        label,
        inputs: video_inputs(),
        output: ModelOutput {
            video: true,
            audio: true,
        },
    }
}

pub fn audio_model(id: String, label: String) -> VideoGenerationModel {
    VideoGenerationModel {
        id,
        label,
        inputs: vec![
            prompt_input(),
            InputDefinition::Media {
                key: "image".into(),
                label: "Reference image".into(),
                accepted: vec![MediaKind::Image],
                minimum_items: 0,
                maximum_items: 1,
                ordered: false,
                visible_when: None,
            },
        ],
        output: ModelOutput {
            video: false,
            audio: true,
        },
    }
}
