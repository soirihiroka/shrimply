use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureOption, LiveMediaKind,
};
use shrimply_project_types::{DeviceFeatureValue, LiveDeviceDescriptor, SCREEN_DEVICE_ID};

pub(crate) fn screen_device_descriptor() -> LiveDeviceDescriptor {
    let device_type = if cfg!(target_os = "linux") {
        "pipewire_screen"
    } else if cfg!(windows) {
        "wgc_screen"
    } else {
        "screencapturekit"
    };
    let mut features = vec![
        DeviceFeatureDescriptor {
            id: "pick_screen".into(),
            label: "Source".into(),
            kind: DeviceFeatureKind::Action {
                label: "Pick Screen / Window...".into(),
            },
            current: None,
            keyframeable: false,
            auto_feature_id: None,
            read_only: false,
        },
        DeviceFeatureDescriptor {
            id: "show_cursor".into(),
            label: "Show Cursor".into(),
            kind: DeviceFeatureKind::Bool { default: true },
            current: Some(DeviceFeatureValue::Bool(true)),
            keyframeable: false,
            auto_feature_id: None,
            read_only: false,
        },
    ];
    if cfg!(windows) {
        features.push(DeviceFeatureDescriptor {
            id: "capture_alpha".into(),
            label: "Capture Alpha".into(),
            kind: DeviceFeatureKind::Bool { default: false },
            current: Some(DeviceFeatureValue::Bool(false)),
            keyframeable: false,
            auto_feature_id: None,
            read_only: false,
        });
    }
    features.push(fps_choice_descriptor(&[]));
    LiveDeviceDescriptor {
        id: SCREEN_DEVICE_ID.into(),
        name: "Screen Capture".into(),
        media: LiveMediaKind::Video,
        device_type: device_type.into(),
        features,
    }
}

pub(crate) fn fps_choice_descriptor(supported: &[(u32, u32)]) -> DeviceFeatureDescriptor {
    let mut options = vec![DeviceFeatureOption::new("", "Project FPS")];
    if supported.is_empty() {
        for &(value, label) in &[("24", "24 FPS"), ("30", "30 FPS"), ("60", "60 FPS")] {
            options.push(DeviceFeatureOption::new(value, label));
        }
    } else {
        for &(num, den) in supported {
            if num == 0 || den == 0 {
                continue;
            }
            let value = if den == 1 {
                format!("{num}")
            } else {
                format!("{num}/{den}")
            };
            if options.iter().any(|opt| opt.value == value) {
                continue;
            }
            let label = if den == 1 {
                format!("{num} FPS")
            } else {
                format!("{:.2} FPS", f64::from(num) / f64::from(den))
            };
            options.push(DeviceFeatureOption::new(value, label));
        }
    }
    DeviceFeatureDescriptor {
        id: "fps".into(),
        label: "Frame Rate".into(),
        kind: DeviceFeatureKind::Choice {
            options,
            default: String::new(),
        },
        current: Some(DeviceFeatureValue::Choice(String::new())),
        keyframeable: false,
        auto_feature_id: None,
        read_only: false,
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn resolution_choice_descriptor(sizes: &[(u32, u32)]) -> DeviceFeatureDescriptor {
    let mut options = vec![DeviceFeatureOption::new("", "Auto")];
    for &(w, h) in sizes {
        let value = format!("{w}x{h}");
        if !options.iter().any(|opt| opt.value == value) {
            options.push(DeviceFeatureOption::new(value.clone(), value));
        }
    }
    DeviceFeatureDescriptor {
        id: "resolution".into(),
        label: "Resolution".into(),
        kind: DeviceFeatureKind::Choice {
            options,
            default: String::new(),
        },
        current: Some(DeviceFeatureValue::Choice(String::new())),
        keyframeable: false,
        auto_feature_id: None,
        read_only: false,
    }
}
