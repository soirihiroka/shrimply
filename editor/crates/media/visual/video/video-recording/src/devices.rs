use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureOption, DeviceFeatureValue,
    LiveDeviceDescriptor, LiveMediaKind, SCREEN_DEVICE_ID,
};

pub(crate) fn feature(
    id: impl Into<String>,
    label: impl Into<String>,
    kind: DeviceFeatureKind,
    current: Option<DeviceFeatureValue>,
) -> DeviceFeatureDescriptor {
    DeviceFeatureDescriptor {
        id: id.into(),
        label: label.into(),
        kind,
        current,
        keyframeable: false,
        auto_feature_id: None,
        read_only: false,
    }
}

fn choice_descriptor(
    id: &str,
    label: &str,
    default_label: &str,
    choices: impl IntoIterator<Item = (String, String)>,
) -> DeviceFeatureDescriptor {
    let mut options = vec![DeviceFeatureOption::new("", default_label)];
    for (value, option_label) in choices {
        if !options.iter().any(|opt| opt.value == value) {
            options.push(DeviceFeatureOption::new(value, option_label));
        }
    }
    feature(
        id,
        label,
        DeviceFeatureKind::Choice {
            options,
            default: String::new(),
        },
        Some(DeviceFeatureValue::Choice(String::new())),
    )
}

pub(crate) fn camera_device_descriptor(
    id: impl Into<String>,
    name: impl Into<String>,
    features: Vec<DeviceFeatureDescriptor>,
) -> LiveDeviceDescriptor {
    let device_type = if cfg!(target_os = "linux") {
        "v4l2_camera"
    } else if cfg!(windows) {
        "dshow_camera"
    } else {
        "avfoundation_camera"
    };
    LiveDeviceDescriptor {
        id: id.into(),
        name: name.into(),
        media: LiveMediaKind::Video,
        device_type: device_type.into(),
        features,
    }
}

pub(crate) fn screen_device_descriptor() -> LiveDeviceDescriptor {
    let device_type = if cfg!(target_os = "linux") {
        "pipewire_screen"
    } else if cfg!(windows) {
        "wgc_screen"
    } else {
        "screencapturekit"
    };
    LiveDeviceDescriptor {
        id: SCREEN_DEVICE_ID.into(),
        name: "Screen Capture".into(),
        media: LiveMediaKind::Video,
        device_type: device_type.into(),
        features: vec![
            feature(
                "pick_screen",
                "Source",
                DeviceFeatureKind::Action {
                    label: "Pick Screen / Window...".into(),
                },
                None,
            ),
            feature(
                "show_cursor",
                "Show Cursor",
                DeviceFeatureKind::Bool { default: true },
                Some(DeviceFeatureValue::Bool(true)),
            ),
            feature(
                "capture_alpha",
                "Capture Alpha",
                DeviceFeatureKind::Bool { default: true },
                None,
            ),
            fps_choice_descriptor(&[]),
        ],
    }
}

pub(crate) fn fps_choice_descriptor(supported: &[(u32, u32)]) -> DeviceFeatureDescriptor {
    let rates = if supported.is_empty() {
        &[(24, 1), (30, 1), (60, 1)][..]
    } else {
        supported
    };
    choice_descriptor(
        "fps",
        "Frame Rate",
        "Project FPS",
        rates
            .iter()
            .filter(|&&(n, d)| n > 0 && d > 0)
            .map(|&(n, d)| {
                if d == 1 {
                    (format!("{n}"), format!("{n} FPS"))
                } else {
                    (
                        format!("{n}/{d}"),
                        format!("{:.2} FPS", f64::from(n) / f64::from(d)),
                    )
                }
            }),
    )
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn resolution_choice_descriptor(
    sizes: impl IntoIterator<Item = (u32, u32)>,
) -> DeviceFeatureDescriptor {
    let mut sizes: Vec<_> = sizes
        .into_iter()
        .filter(|&(width, height)| width > 0 && height > 0)
        .collect();
    sizes.sort_unstable_by_key(|&(width, height)| {
        (
            std::cmp::Reverse(u64::from(width) * u64::from(height)),
            width,
            height,
        )
    });
    sizes.dedup();
    choice_descriptor(
        "resolution",
        "Resolution",
        "Auto",
        sizes.into_iter().map(|(w, h)| {
            let value = format!("{w}x{h}");
            (value.clone(), value)
        }),
    )
}
