use super::*;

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

fn veo_inputs(supports_references: bool) -> Vec<InputDefinition> {
    let workflows: &[(&str, &str)] = if supports_references {
        &[
            ("t2v", "Text to video"),
            ("i2v", "First/last frame to video"),
            ("ref2v", "Reference images to video"),
        ]
    } else {
        &[
            ("t2v", "Text to video"),
            ("i2v", "First/last frame to video"),
        ]
    };
    let mut inputs = vec![
        sel("workflow", "Workflow", workflows, "t2v", None),
        prompt_input(),
        InputDefinition::Text {
            key: "negative_prompt".into(),
            label: "Negative prompt".into(),
            default: String::new(),
            required: false,
            multiline: true,
            max_length: 16_384,
            visible_when: None,
        },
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
            &[("720p", "720p"), ("1080p", "1080p"), ("4k", "4K")],
            "720p",
            None,
        ),
        sel(
            "duration",
            "Duration",
            &[
                ("4", "4 seconds"),
                ("6", "6 seconds"),
                ("8", "8 seconds"),
            ],
            "8",
            None,
        ),
        sel(
            "generate_audio",
            "Audio",
            &[("true", "Enabled"), ("false", "Disabled")],
            "true",
            None,
        ),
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
    ];
    if supports_references {
        inputs.push(InputDefinition::Media {
            key: "references".into(),
            label: "Reference images".into(),
            accepted: vec![MediaKind::Image],
            minimum_items: 1,
            maximum_items: 3,
            ordered: false,
            visible_when: vis("workflow", "ref2v"),
        });
    }
    inputs
}

pub fn video_models() -> Vec<VideoGenerationModel> {
    [
        ("veo-3.1-generate-preview", "Veo 3.1", true),
        ("veo-3.1-fast-generate-preview", "Veo 3.1 Fast", true),
        ("veo-3.1-lite-generate-preview", "Veo 3.1 Lite", false),
    ]
    .into_iter()
    .map(|(id, label, refs)| VideoGenerationModel {
        id: id.into(),
        label: label.into(),
        inputs: veo_inputs(refs),
        output: ModelOutput {
            video: true,
            audio: true,
        },
    })
    .collect()
}

pub fn audio_models() -> Vec<VideoGenerationModel> {
    [
        ("lyria-3.5", "Lyria 3.5"),
        ("lyria-3-clip-preview", "Lyria 3 Clip"),
    ]
    .into_iter()
    .map(|(id, label)| VideoGenerationModel {
        id: id.into(),
        label: label.into(),
        inputs: vec![prompt_input()],
        output: ModelOutput {
            video: false,
            audio: true,
        },
    })
    .collect()
}
