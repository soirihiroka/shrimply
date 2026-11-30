//! Device-declared video input schemas, hardware control application, and live telemetry readback.
use shrimply_project_types::{DeviceFeatureValue, LiveDeviceDescriptor, LiveTelemetryMap};

pub use shrimply_project_types::SCREEN_DEVICE_ID;
#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureOption, LiveMediaKind,
};

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
fn screen_device_descriptor() -> LiveDeviceDescriptor {
    let device_type = if cfg!(target_os = "linux") {
        "pipewire_screen"
    } else if cfg!(windows) {
        "wgc_screen"
    } else {
        "screen"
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

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
fn fps_choice_descriptor(supported: &[(u32, u32)]) -> DeviceFeatureDescriptor {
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

#[cfg(all(feature = "capture", target_os = "linux"))]
fn resolution_choice_descriptor(sizes: &[(u32, u32)]) -> DeviceFeatureDescriptor {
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

#[cfg(all(feature = "capture", target_os = "linux"))]
mod v4l2 {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::{CStr, CString};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    const V4L2_CTRL_FLAG_NEXT_CTRL: u32 = 0x8000_0000;
    const V4L2_CTRL_FLAG_DISABLED: u32 = 0x0001;
    const V4L2_CTRL_FLAG_READ_ONLY: u32 = 0x0004;
    const V4L2_CTRL_FLAG_WRITE_ONLY: u32 = 0x0040;

    const V4L2_CTRL_TYPE_INTEGER: u32 = 1;
    const V4L2_CTRL_TYPE_BOOLEAN: u32 = 2;
    const V4L2_CTRL_TYPE_MENU: u32 = 3;
    const V4L2_CTRL_TYPE_INTEGER_MENU: u32 = 9;

    const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
    const V4L2_FRMSIZE_TYPE_DISCRETE: u32 = 1;
    const V4L2_FRMIVAL_TYPE_DISCRETE: u32 = 1;

    // Standard V4L2 control IDs (linux/v4l2-controls.h)
    const V4L2_CID_BRIGHTNESS: u32 = 0x0098_0900;
    const V4L2_CID_CONTRAST: u32 = 0x0098_0901;
    const V4L2_CID_SATURATION: u32 = 0x0098_0902;
    const V4L2_CID_HUE: u32 = 0x0098_0903;
    const V4L2_CID_AUTO_WHITE_BALANCE: u32 = 0x0098_090c;
    const V4L2_CID_GAMMA: u32 = 0x0098_0910;
    const V4L2_CID_AUTOGAIN: u32 = 0x0098_0912;
    const V4L2_CID_GAIN: u32 = 0x0098_0913;
    const V4L2_CID_POWER_LINE_FREQUENCY: u32 = 0x0098_0918;
    const V4L2_CID_WHITE_BALANCE_TEMPERATURE: u32 = 0x0098_091a;
    const V4L2_CID_SHARPNESS: u32 = 0x0098_091b;
    const V4L2_CID_BACKLIGHT_COMPENSATION: u32 = 0x0098_091c;

    const V4L2_CID_EXPOSURE_AUTO: u32 = 0x009a_0901;
    const V4L2_CID_EXPOSURE_ABSOLUTE: u32 = 0x009a_0902;
    const V4L2_CID_PAN_ABSOLUTE: u32 = 0x009a_0908;
    const V4L2_CID_TILT_ABSOLUTE: u32 = 0x009a_0909;
    const V4L2_CID_FOCUS_ABSOLUTE: u32 = 0x009a_090a;
    const V4L2_CID_FOCUS_AUTO: u32 = 0x009a_090c;
    const V4L2_CID_ZOOM_ABSOLUTE: u32 = 0x009a_090d;
    const V4L2_CID_PRIVACY: u32 = 0x009a_0910;
    const V4L2_CID_IRIS_ABSOLUTE: u32 = 0x009a_0911;
    const V4L2_CID_ISO_SENSITIVITY: u32 = 0x009a_0917;
    const V4L2_CID_ISO_SENSITIVITY_AUTO: u32 = 0x009a_0918;

    const V4L2_EXPOSURE_MANUAL: i32 = 1;

    const fn iowr(ty: u8, nr: u8, size: usize) -> libc::c_ulong {
        ((3_u32 << 30) | ((size as u32) << 16) | ((ty as u32) << 8) | (nr as u32)) as libc::c_ulong
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct V4l2QueryCtrl {
        id: u32,
        ctrl_type: u32,
        name: [u8; 32],
        minimum: i32,
        maximum: i32,
        step: i32,
        default_value: i32,
        flags: u32,
        reserved: [u32; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct V4l2QueryMenu {
        id: u32,
        index: u32,
        name_or_value: [u8; 32],
        reserved: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct V4l2Control {
        id: u32,
        value: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct V4l2FmtDesc {
        index: u32,
        buf_type: u32,
        flags: u32,
        description: [u8; 32],
        pixelformat: u32,
        mbus_code: u32,
        reserved: [u32; 3],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct V4l2FrmSizeEnum {
        index: u32,
        pixel_format: u32,
        size_type: u32,
        discrete_or_stepwise: [u32; 6],
        reserved: [u32; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct V4l2FrmIvalEnum {
        index: u32,
        pixel_format: u32,
        width: u32,
        height: u32,
        ival_type: u32,
        discrete_or_stepwise: [u32; 6],
        reserved: [u32; 2],
    }

    const VIDIOC_ENUM_FMT: libc::c_ulong = iowr(b'V', 2, std::mem::size_of::<V4l2FmtDesc>());
    const VIDIOC_G_CTRL: libc::c_ulong = iowr(b'V', 27, std::mem::size_of::<V4l2Control>());
    const VIDIOC_S_CTRL: libc::c_ulong = iowr(b'V', 28, std::mem::size_of::<V4l2Control>());
    const VIDIOC_QUERYCTRL: libc::c_ulong = iowr(b'V', 36, std::mem::size_of::<V4l2QueryCtrl>());
    const VIDIOC_QUERYMENU: libc::c_ulong = iowr(b'V', 37, std::mem::size_of::<V4l2QueryMenu>());
    const VIDIOC_ENUM_FRAMESIZES: libc::c_ulong =
        iowr(b'V', 74, std::mem::size_of::<V4l2FrmSizeEnum>());
    const VIDIOC_ENUM_FRAMEINTERVALS: libc::c_ulong =
        iowr(b'V', 75, std::mem::size_of::<V4l2FrmIvalEnum>());

    struct QueriedControl {
        query: V4l2QueryCtrl,
        id: String,
        auto_feature: Option<&'static str>,
        unit: Option<&'static str>,
        read_only: bool,
    }

    fn open_device(path: &str) -> Result<OwnedFd, String> {
        let cpath = CString::new(path).map_err(|error| error.to_string())?;
        let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK) };
        if fd < 0 {
            return Err(format!(
                "Could not open camera {path}: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    fn cid_metadata(id: u32, name: &str) -> (String, Option<&'static str>, Option<&'static str>) {
        match id {
            V4L2_CID_EXPOSURE_AUTO => ("exposure_mode".into(), None, None),
            V4L2_CID_EXPOSURE_ABSOLUTE => ("exposure".into(), Some("exposure_mode"), Some("100µs")),
            V4L2_CID_ISO_SENSITIVITY_AUTO => ("iso_mode".into(), None, None),
            V4L2_CID_ISO_SENSITIVITY => ("iso".into(), Some("iso_mode"), Some("ISO")),
            V4L2_CID_AUTOGAIN => ("auto_gain".into(), None, None),
            V4L2_CID_GAIN => ("gain".into(), Some("auto_gain"), None),
            V4L2_CID_FOCUS_AUTO => ("auto_focus".into(), None, None),
            V4L2_CID_FOCUS_ABSOLUTE => ("focus".into(), Some("auto_focus"), None),
            V4L2_CID_AUTO_WHITE_BALANCE => ("auto_white_balance".into(), None, None),
            V4L2_CID_WHITE_BALANCE_TEMPERATURE => (
                "white_balance_temperature".into(),
                Some("auto_white_balance"),
                Some("K"),
            ),
            V4L2_CID_BRIGHTNESS => ("brightness".into(), None, None),
            V4L2_CID_CONTRAST => ("contrast".into(), None, None),
            V4L2_CID_SATURATION => ("saturation".into(), None, None),
            V4L2_CID_SHARPNESS => ("sharpness".into(), None, None),
            V4L2_CID_HUE => ("hue".into(), None, None),
            V4L2_CID_GAMMA => ("gamma".into(), None, None),
            V4L2_CID_BACKLIGHT_COMPENSATION => ("backlight_compensation".into(), None, None),
            V4L2_CID_POWER_LINE_FREQUENCY => ("power_line_frequency".into(), None, None),
            V4L2_CID_ZOOM_ABSOLUTE => ("zoom".into(), None, None),
            V4L2_CID_PAN_ABSOLUTE => ("pan".into(), None, None),
            V4L2_CID_TILT_ABSOLUTE => ("tilt".into(), None, None),
            V4L2_CID_IRIS_ABSOLUTE => ("iris".into(), None, None),
            _ => {
                let slug: String = name
                    .to_ascii_lowercase()
                    .chars()
                    .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                    .collect();
                (format!("v4l2_{id:08x}_{slug}"), None, None)
            }
        }
    }

    fn cstr_name(bytes: &[u8; 32]) -> String {
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        CStr::from_bytes_until_nul(&bytes[..len.min(31) + usize::from(len < 32)])
            .ok()
            .and_then(|s| s.to_str().ok())
            .map(str::trim)
            .unwrap_or("")
            .to_owned()
    }

    fn query_all_controls(fd: libc::c_int) -> Vec<QueriedControl> {
        let mut results = Vec::new();
        let mut query = V4l2QueryCtrl {
            id: V4L2_CTRL_FLAG_NEXT_CTRL,
            ctrl_type: 0,
            name: [0; 32],
            minimum: 0,
            maximum: 0,
            step: 0,
            default_value: 0,
            flags: 0,
            reserved: [0; 2],
        };
        while unsafe { libc::ioctl(fd, VIDIOC_QUERYCTRL as _, &mut query) } == 0 {
            let cid = query.id;
            if query.flags & (V4L2_CTRL_FLAG_DISABLED | V4L2_CTRL_FLAG_WRITE_ONLY) == 0
                && matches!(
                    query.ctrl_type,
                    V4L2_CTRL_TYPE_INTEGER
                        | V4L2_CTRL_TYPE_BOOLEAN
                        | V4L2_CTRL_TYPE_MENU
                        | V4L2_CTRL_TYPE_INTEGER_MENU
                )
            {
                let name = cstr_name(&query.name);
                let (id, auto_feature, unit) = cid_metadata(cid, &name);
                results.push(QueriedControl {
                    query,
                    id,
                    auto_feature,
                    unit,
                    read_only: cid == V4L2_CID_PRIVACY
                        || query.flags & V4L2_CTRL_FLAG_READ_ONLY != 0,
                });
            }
            query.id = cid | V4L2_CTRL_FLAG_NEXT_CTRL;
        }
        // Only link auto_feature_id when the device actually exposes that auto control.
        let present: BTreeSet<String> = results.iter().map(|c| c.id.clone()).collect();
        for ctrl in &mut results {
            if let Some(auto_id) = ctrl.auto_feature
                && !present.contains(auto_id)
            {
                ctrl.auto_feature = None;
            }
        }
        results
    }

    fn menu_value(
        fd: libc::c_int,
        id: u32,
        index: i32,
        numeric: bool,
    ) -> Option<DeviceFeatureOption> {
        let mut menu = V4l2QueryMenu {
            id,
            index: u32::try_from(index).ok()?,
            name_or_value: [0; 32],
            reserved: 0,
        };
        if unsafe { libc::ioctl(fd, VIDIOC_QUERYMENU as _, &mut menu) } != 0 {
            return None;
        }
        Some(if numeric {
            let value = i64::from_ne_bytes(
                menu.name_or_value[..8]
                    .try_into()
                    .expect("kernel menu value"),
            )
            .to_string();
            DeviceFeatureOption::new(value.clone(), value)
        } else {
            DeviceFeatureOption::new(index.to_string(), cstr_name(&menu.name_or_value))
        })
    }

    fn read_control_value(fd: libc::c_int, ctrl: &QueriedControl) -> Option<DeviceFeatureValue> {
        let mut raw = V4l2Control {
            id: ctrl.query.id,
            value: ctrl.query.default_value,
        };
        if unsafe { libc::ioctl(fd, VIDIOC_G_CTRL as _, &mut raw) } != 0 {
            return None;
        }
        Some(match ctrl.query.ctrl_type {
            V4L2_CTRL_TYPE_BOOLEAN => DeviceFeatureValue::Bool(raw.value != 0),
            V4L2_CTRL_TYPE_MENU => DeviceFeatureValue::Choice(raw.value.to_string()),
            V4L2_CTRL_TYPE_INTEGER_MENU => {
                DeviceFeatureValue::Choice(menu_value(fd, raw.id, raw.value, true)?.value)
            }
            _ => DeviceFeatureValue::Int(i64::from(raw.value)),
        })
    }

    pub fn probe_device(device_id: &str, name: &str) -> Result<LiveDeviceDescriptor, String> {
        let fd = open_device(device_id)?;
        let raw = fd.as_raw_fd();

        // Enumerate discrete formats & frame rates
        let mut sizes: BTreeMap<(u32, u32), Vec<(u32, u32)>> = BTreeMap::new();
        let mut all_fps: Vec<(u32, u32)> = Vec::new();
        let mut fmt_index = 0_u32;
        loop {
            let mut fmt = V4l2FmtDesc {
                index: fmt_index,
                buf_type: V4L2_BUF_TYPE_VIDEO_CAPTURE,
                flags: 0,
                description: [0; 32],
                pixelformat: 0,
                mbus_code: 0,
                reserved: [0; 3],
            };
            if unsafe { libc::ioctl(raw, VIDIOC_ENUM_FMT as _, &mut fmt) } != 0 {
                break;
            }
            fmt_index += 1;

            let mut size_index = 0_u32;
            loop {
                let mut fsize = V4l2FrmSizeEnum {
                    index: size_index,
                    pixel_format: fmt.pixelformat,
                    size_type: 0,
                    discrete_or_stepwise: [0; 6],
                    reserved: [0; 2],
                };
                if unsafe { libc::ioctl(raw, VIDIOC_ENUM_FRAMESIZES as _, &mut fsize) } != 0 {
                    break;
                }
                size_index += 1;
                if fsize.size_type != V4L2_FRMSIZE_TYPE_DISCRETE {
                    continue;
                }
                let width = fsize.discrete_or_stepwise[0];
                let height = fsize.discrete_or_stepwise[1];
                let entry = sizes.entry((width, height)).or_default();

                let mut ival_index = 0_u32;
                loop {
                    let mut fival = V4l2FrmIvalEnum {
                        index: ival_index,
                        pixel_format: fmt.pixelformat,
                        width,
                        height,
                        ival_type: 0,
                        discrete_or_stepwise: [0; 6],
                        reserved: [0; 2],
                    };
                    if unsafe { libc::ioctl(raw, VIDIOC_ENUM_FRAMEINTERVALS as _, &mut fival) } != 0
                    {
                        break;
                    }
                    ival_index += 1;
                    if fival.ival_type == V4L2_FRMIVAL_TYPE_DISCRETE {
                        let num = fival.discrete_or_stepwise[1];
                        let den = fival.discrete_or_stepwise[0];
                        if num > 0 && den > 0 {
                            if !entry.contains(&(num, den)) {
                                entry.push((num, den));
                            }
                            if !all_fps.contains(&(num, den)) {
                                all_fps.push((num, den));
                            }
                        }
                    }
                }
            }
        }
        let mut sorted_sizes: Vec<(u32, u32)> = sizes.into_keys().collect();
        sorted_sizes.sort_by_key(|&(width, height)| {
            std::cmp::Reverse(u64::from(width) * u64::from(height))
        });
        all_fps.sort_by(|a, b| (b.0 as u64 * a.1 as u64).cmp(&(a.0 as u64 * b.1 as u64)));

        let mut features = Vec::new();
        if !sorted_sizes.is_empty() {
            features.push(resolution_choice_descriptor(&sorted_sizes));
        }
        if !all_fps.is_empty() {
            features.push(fps_choice_descriptor(&all_fps));
        }

        for ctrl in query_all_controls(raw) {
            let current = read_control_value(raw, &ctrl);
            let label = cstr_name(&ctrl.query.name);
            let (kind, keyframeable) = match ctrl.query.ctrl_type {
                V4L2_CTRL_TYPE_BOOLEAN => (
                    DeviceFeatureKind::Bool {
                        default: ctrl.query.default_value != 0,
                    },
                    false,
                ),
                V4L2_CTRL_TYPE_INTEGER => (
                    DeviceFeatureKind::Int {
                        min: i64::from(ctrl.query.minimum),
                        max: i64::from(ctrl.query.maximum),
                        step: i64::from(ctrl.query.step.max(1)),
                        default: i64::from(ctrl.query.default_value),
                        unit: ctrl.unit.map(str::to_owned),
                    },
                    true,
                ),
                V4L2_CTRL_TYPE_MENU | V4L2_CTRL_TYPE_INTEGER_MENU => {
                    let numeric = ctrl.query.ctrl_type == V4L2_CTRL_TYPE_INTEGER_MENU;
                    let options: Vec<_> = (ctrl.query.minimum..=ctrl.query.maximum)
                        .filter_map(|index| menu_value(raw, ctrl.query.id, index, numeric))
                        .collect();
                    let Some(default) =
                        menu_value(raw, ctrl.query.id, ctrl.query.default_value, numeric)
                            .or_else(|| options.first().cloned())
                    else {
                        continue;
                    };
                    (
                        DeviceFeatureKind::Choice {
                            options,
                            default: default.value,
                        },
                        numeric,
                    )
                }
                _ => continue,
            };
            features.push(DeviceFeatureDescriptor {
                id: ctrl.id,
                label: if label.is_empty() {
                    format!("Control {:x}", ctrl.query.id)
                } else {
                    label
                },
                kind,
                current,
                keyframeable,
                auto_feature_id: ctrl.auto_feature.map(str::to_owned),
                read_only: ctrl.read_only,
            });
        }

        Ok(LiveDeviceDescriptor {
            id: device_id.to_owned(),
            name: name.to_owned(),
            media: LiveMediaKind::Video,
            device_type: "v4l2_camera".into(),
            features,
        })
    }

    pub fn read_features(device_id: &str) -> Result<LiveTelemetryMap, String> {
        let fd = open_device(device_id)?;
        let raw = fd.as_raw_fd();
        let mut telemetry = LiveTelemetryMap::new();
        for ctrl in query_all_controls(raw) {
            if let Some(value) = read_control_value(raw, &ctrl) {
                telemetry.insert(ctrl.id, value);
            }
        }
        Ok(telemetry)
    }

    fn set_raw(fd: libc::c_int, query: &V4l2QueryCtrl, raw_val: i32) -> Result<(), String> {
        let mut ctrl = V4l2Control {
            id: query.id,
            value: raw_val.clamp(query.minimum, query.maximum),
        };
        if unsafe { libc::ioctl(fd, VIDIOC_S_CTRL as _, &mut ctrl) } != 0 {
            return Err(format!(
                "{}: {}",
                cstr_name(&query.name),
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    fn manual_mode_value(auto_ctrl: &QueriedControl) -> i32 {
        match auto_ctrl.query.id {
            V4L2_CID_EXPOSURE_AUTO => V4L2_EXPOSURE_MANUAL,
            V4L2_CID_ISO_SENSITIVITY_AUTO => 0,
            _ => 0,
        }
    }

    pub fn apply(device_id: &str, updates: &[(String, DeviceFeatureValue)]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        let fd = open_device(device_id)?;
        let raw = fd.as_raw_fd();
        let known = query_all_controls(raw);

        // If a manual control with an auto_feature_id is being driven, ensure its auto control is
        // switched to manual mode first unless explicitly included in `updates`.
        let explicit: BTreeSet<&str> = updates.iter().map(|(id, _)| id.as_str()).collect();
        for (id, _) in updates {
            if let Some(ctrl) = known.iter().find(|c| c.id == *id)
                && let Some(auto_id) = ctrl.auto_feature
                && !explicit.contains(auto_id)
                && let Some(auto_ctrl) = known.iter().find(|c| c.id == auto_id)
            {
                set_raw(raw, &auto_ctrl.query, manual_mode_value(auto_ctrl))?;
            }
        }

        // Apply auto/mode toggles before dependent manual controls.
        let mut ordered: Vec<&(String, DeviceFeatureValue)> = updates.iter().collect();
        ordered.sort_by_key(|(id, _)| {
            let is_auto = known.iter().any(|c| c.auto_feature == Some(id.as_str()));
            usize::from(!is_auto)
        });

        for (id, value) in ordered {
            let Some(ctrl) = known.iter().find(|c| c.id == *id) else {
                continue;
            };
            if ctrl.read_only {
                continue;
            }
            let raw_value = if ctrl.query.ctrl_type == V4L2_CTRL_TYPE_INTEGER_MENU {
                (ctrl.query.minimum..=ctrl.query.maximum).find(|&index| {
                    menu_value(raw, ctrl.query.id, index, true)
                        .is_some_and(|option| Some(option.value.as_str()) == value.as_str())
                })
            } else {
                value.as_i64().and_then(|value| i32::try_from(value).ok())
            };
            if let Some(raw_value) = raw_value {
                set_raw(raw, &ctrl.query, raw_value)?;
            }
        }
        Ok(())
    }
}

#[cfg(all(feature = "capture", windows))]
mod dshow {
    use super::*;
    use windows::Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Media::{
            DirectShow::{
                CameraControl_Exposure, CameraControl_Flags_Auto, CameraControl_Flags_Manual,
                CameraControl_Focus, CameraControl_Iris, CameraControl_Pan, CameraControl_Tilt,
                CameraControl_Zoom, IAMCameraControl, IAMVideoProcAmp, IBaseFilter, ICreateDevEnum,
                VideoProcAmp_BacklightCompensation, VideoProcAmp_Brightness, VideoProcAmp_Contrast,
                VideoProcAmp_Flags_Auto, VideoProcAmp_Flags_Manual, VideoProcAmp_Gain,
                VideoProcAmp_Gamma, VideoProcAmp_Hue, VideoProcAmp_Saturation,
                VideoProcAmp_Sharpness, VideoProcAmp_WhiteBalance,
            },
            MediaFoundation::{CLSID_SystemDeviceEnum, CLSID_VideoInputDeviceCategory},
        },
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, CreateBindCtx,
        },
    };
    use windows::core::Interface;

    fn with_camera_filter<T>(
        device_id: &str,
        work: impl FnOnce(&IBaseFilter) -> Result<T, String>,
    ) -> Result<T, String> {
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if initialized != RPC_E_CHANGED_MODE {
                initialized.ok().map_err(|error| error.to_string())?;
            }
            let result = (|| {
                let devices: ICreateDevEnum =
                    CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| e.to_string())?;
                let mut cameras = None;
                devices
                    .CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut cameras, 0)
                    .map_err(|e| e.to_string())?;
                let cameras = cameras.ok_or("No DirectShow cameras found")?;
                let context = CreateBindCtx(0).map_err(|e| e.to_string())?;
                loop {
                    let mut next = [None];
                    if cameras.Next(&mut next, None).is_err() {
                        break;
                    }
                    let [Some(camera)] = next else { break };
                    let Ok(display) = camera.GetDisplayName(&context, None) else {
                        continue;
                    };
                    let name = display.to_string();
                    CoTaskMemFree(Some(display.0.cast()));
                    if name.ok().map(|n| n.replace(':', "_")).as_deref() == Some(device_id) {
                        let filter: IBaseFilter = camera
                            .BindToObject(&context, None)
                            .map_err(|e| e.to_string())?;
                        return work(&filter);
                    }
                }
                Err(format!("Camera {device_id} not found"))
            })();
            if initialized.is_ok() {
                CoUninitialize();
            }
            result
        }
    }

    type ControlDescription = (
        i32,
        &'static str,
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
    );

    const CAM_PROPS: &[ControlDescription] = &[
        (
            CameraControl_Exposure.0,
            "exposure",
            "Exposure",
            Some("exposure_mode"),
            Some("EV"),
        ),
        (
            CameraControl_Focus.0,
            "focus",
            "Focus",
            Some("auto_focus"),
            None,
        ),
        (CameraControl_Zoom.0, "zoom", "Zoom", None, None),
        (CameraControl_Iris.0, "iris", "Iris", None, None),
        (CameraControl_Pan.0, "pan", "Pan", None, None),
        (CameraControl_Tilt.0, "tilt", "Tilt", None, None),
    ];

    const AMP_PROPS: &[ControlDescription] = &[
        (
            VideoProcAmp_Brightness.0,
            "brightness",
            "Brightness",
            None,
            None,
        ),
        (VideoProcAmp_Contrast.0, "contrast", "Contrast", None, None),
        (VideoProcAmp_Hue.0, "hue", "Hue", None, None),
        (
            VideoProcAmp_Saturation.0,
            "saturation",
            "Saturation",
            None,
            None,
        ),
        (
            VideoProcAmp_Sharpness.0,
            "sharpness",
            "Sharpness",
            None,
            None,
        ),
        (VideoProcAmp_Gamma.0, "gamma", "Gamma", None, None),
        (
            VideoProcAmp_WhiteBalance.0,
            "white_balance_temperature",
            "White Balance",
            Some("auto_white_balance"),
            Some("K"),
        ),
        (
            VideoProcAmp_BacklightCompensation.0,
            "backlight_compensation",
            "Backlight Compensation",
            None,
            None,
        ),
        (VideoProcAmp_Gain.0, "gain", "Gain", None, None),
    ];

    pub fn probe_device(device_id: &str, name: &str) -> Result<LiveDeviceDescriptor, String> {
        with_camera_filter(device_id, |filter| unsafe {
            let mut features = Vec::new();
            if let Ok(cam) = filter.cast::<IAMCameraControl>() {
                for &(prop, id, label, auto_id, unit) in CAM_PROPS {
                    let (mut min, mut max, mut step, mut default, mut caps) = (0, 0, 0, 0, 0);
                    if cam
                        .GetRange(prop, &mut min, &mut max, &mut step, &mut default, &mut caps)
                        .is_ok()
                    {
                        let (mut val, mut flags) = (default, 0);
                        let _ = cam.Get(prop, &mut val, &mut flags);
                        let has_auto =
                            auto_id.is_some() && (caps & CameraControl_Flags_Auto.0) != 0;
                        if let Some(auto_id) = auto_id
                            && has_auto
                        {
                            features.push(DeviceFeatureDescriptor {
                                id: auto_id.into(),
                                label: format!("Auto {label}"),
                                kind: DeviceFeatureKind::Bool { default: true },
                                current: Some(DeviceFeatureValue::Bool(
                                    (flags & CameraControl_Flags_Auto.0) != 0,
                                )),
                                keyframeable: false,
                                auto_feature_id: None,
                                read_only: false,
                            });
                        }
                        features.push(DeviceFeatureDescriptor {
                            id: id.into(),
                            label: label.into(),
                            kind: DeviceFeatureKind::Int {
                                min: i64::from(min),
                                max: i64::from(max),
                                step: i64::from(step.max(1)),
                                default: i64::from(default),
                                unit: unit.map(str::to_owned),
                            },
                            current: Some(DeviceFeatureValue::Int(i64::from(val))),
                            keyframeable: true,
                            auto_feature_id: has_auto.then(|| auto_id.unwrap().to_owned()),
                            read_only: false,
                        });
                    }
                }
            }
            if let Ok(amp) = filter.cast::<IAMVideoProcAmp>() {
                for &(prop, id, label, auto_id, unit) in AMP_PROPS {
                    let (mut min, mut max, mut step, mut default, mut caps) = (0, 0, 0, 0, 0);
                    if amp
                        .GetRange(prop, &mut min, &mut max, &mut step, &mut default, &mut caps)
                        .is_ok()
                    {
                        let (mut val, mut flags) = (default, 0);
                        let _ = amp.Get(prop, &mut val, &mut flags);
                        let has_auto = auto_id.is_some() && (caps & VideoProcAmp_Flags_Auto.0) != 0;
                        if let Some(auto_id) = auto_id
                            && has_auto
                        {
                            features.push(DeviceFeatureDescriptor {
                                id: auto_id.into(),
                                label: format!("Auto {label}"),
                                kind: DeviceFeatureKind::Bool { default: true },
                                current: Some(DeviceFeatureValue::Bool(
                                    (flags & VideoProcAmp_Flags_Auto.0) != 0,
                                )),
                                keyframeable: false,
                                auto_feature_id: None,
                                read_only: false,
                            });
                        }
                        features.push(DeviceFeatureDescriptor {
                            id: id.into(),
                            label: label.into(),
                            kind: DeviceFeatureKind::Int {
                                min: i64::from(min),
                                max: i64::from(max),
                                step: i64::from(step.max(1)),
                                default: i64::from(default),
                                unit: unit.map(str::to_owned),
                            },
                            current: Some(DeviceFeatureValue::Int(i64::from(val))),
                            keyframeable: true,
                            auto_feature_id: has_auto.then(|| auto_id.unwrap().to_owned()),
                            read_only: false,
                        });
                    }
                }
            }
            Ok(LiveDeviceDescriptor {
                id: device_id.to_owned(),
                name: name.to_owned(),
                media: LiveMediaKind::Video,
                device_type: "dshow_camera".into(),
                features,
            })
        })
    }

    pub fn read_features(device_id: &str) -> Result<LiveTelemetryMap, String> {
        with_camera_filter(device_id, |filter| unsafe {
            let mut telemetry = LiveTelemetryMap::new();
            if let Ok(cam) = filter.cast::<IAMCameraControl>() {
                for &(prop, id, _, auto_id, _) in CAM_PROPS {
                    let (mut val, mut flags) = (0, 0);
                    if cam.Get(prop, &mut val, &mut flags).is_ok() {
                        telemetry.insert(id.into(), DeviceFeatureValue::Int(i64::from(val)));
                        if let Some(auto_id) = auto_id {
                            telemetry.insert(
                                auto_id.into(),
                                DeviceFeatureValue::Bool((flags & CameraControl_Flags_Auto.0) != 0),
                            );
                        }
                    }
                }
            }
            if let Ok(amp) = filter.cast::<IAMVideoProcAmp>() {
                for &(prop, id, _, auto_id, _) in AMP_PROPS {
                    let (mut val, mut flags) = (0, 0);
                    if amp.Get(prop, &mut val, &mut flags).is_ok() {
                        telemetry.insert(id.into(), DeviceFeatureValue::Int(i64::from(val)));
                        if let Some(auto_id) = auto_id {
                            telemetry.insert(
                                auto_id.into(),
                                DeviceFeatureValue::Bool((flags & VideoProcAmp_Flags_Auto.0) != 0),
                            );
                        }
                    }
                }
            }
            Ok(telemetry)
        })
    }

    pub fn apply(device_id: &str, updates: &[(String, DeviceFeatureValue)]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        with_camera_filter(device_id, |filter| unsafe {
            let cam = filter.cast::<IAMCameraControl>().ok();
            let amp = filter.cast::<IAMVideoProcAmp>().ok();
            let mut ordered = updates.iter().collect::<Vec<_>>();
            ordered.sort_by_key(|(id, _)| {
                CAM_PROPS
                    .iter()
                    .chain(AMP_PROPS)
                    .any(|prop| prop.3 == Some(id.as_str()))
            });
            for (id, value) in ordered {
                let Some(int_val) = value.as_i64().map(|v| v as i32) else {
                    continue;
                };
                if let Some(cam) = &cam {
                    for &(prop, key, _, auto_id, _) in CAM_PROPS {
                        if id == key {
                            cam.Set(prop, int_val, CameraControl_Flags_Manual.0)
                                .map_err(|error| error.to_string())?;
                        } else if auto_id == Some(id.as_str()) {
                            let flag = if int_val != 0 {
                                CameraControl_Flags_Auto.0
                            } else {
                                CameraControl_Flags_Manual.0
                            };
                            let (mut cur, mut _f) = (0, 0);
                            cam.Get(prop, &mut cur, &mut _f)
                                .map_err(|error| error.to_string())?;
                            cam.Set(prop, cur, flag)
                                .map_err(|error| error.to_string())?;
                        }
                    }
                }
                if let Some(amp) = &amp {
                    for &(prop, key, _, auto_id, _) in AMP_PROPS {
                        if id == key {
                            amp.Set(prop, int_val, VideoProcAmp_Flags_Manual.0)
                                .map_err(|error| error.to_string())?;
                        } else if auto_id == Some(id.as_str()) {
                            let flag = if int_val != 0 {
                                VideoProcAmp_Flags_Auto.0
                            } else {
                                VideoProcAmp_Flags_Manual.0
                            };
                            let (mut cur, mut _f) = (0, 0);
                            amp.Get(prop, &mut cur, &mut _f)
                                .map_err(|error| error.to_string())?;
                            amp.Set(prop, cur, flag)
                                .map_err(|error| error.to_string())?;
                        }
                    }
                }
            }
            Ok(())
        })
    }
}

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
pub fn local_video_devices(previous: &[LiveDeviceDescriptor]) -> Vec<LiveDeviceDescriptor> {
    let mut devices = vec![screen_device_descriptor()];
    for (device_id, name) in crate::camera_devices() {
        match probe_camera_device(&device_id, &name) {
            Ok(descriptor) => devices.push(descriptor),
            Err(error) => {
                tracing::debug!(camera = %device_id, %error, "Could not probe camera features");
                let features = previous
                    .iter()
                    .find(|descriptor| {
                        descriptor.media == LiveMediaKind::Video && descriptor.id == device_id
                    })
                    .map(|descriptor| descriptor.features.clone())
                    .unwrap_or_default();
                devices.push(LiveDeviceDescriptor {
                    id: device_id,
                    name,
                    media: LiveMediaKind::Video,
                    device_type: if cfg!(windows) {
                        "dshow_camera"
                    } else {
                        "v4l2_camera"
                    }
                    .into(),
                    features,
                });
            }
        }
    }
    devices
}

pub(crate) fn probe_camera_device(
    device_id: &str,
    name: &str,
) -> Result<LiveDeviceDescriptor, String> {
    #[cfg(windows)]
    use dshow as platform;
    #[cfg(target_os = "linux")]
    use v4l2 as platform;
    platform::probe_device(device_id, name)
}

pub(crate) fn read_camera_features(device_id: &str) -> Result<LiveTelemetryMap, String> {
    #[cfg(windows)]
    use dshow as platform;
    #[cfg(target_os = "linux")]
    use v4l2 as platform;
    platform::read_features(device_id)
}

pub(crate) fn apply_camera_features(
    device_id: &str,
    updates: &[(String, DeviceFeatureValue)],
) -> Result<(), String> {
    #[cfg(windows)]
    use dshow as platform;
    #[cfg(target_os = "linux")]
    use v4l2 as platform;
    platform::apply(device_id, updates)
}

pub(crate) struct CameraOverrides<'a> {
    device_id: &'a str,
    schema: Option<LiveDeviceDescriptor>,
    settings: LiveTelemetryMap,
    original: LiveTelemetryMap,
}

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
impl<'a> CameraOverrides<'a> {
    pub(crate) fn new(device_id: &'a str) -> Self {
        Self {
            device_id,
            schema: None,
            settings: LiveTelemetryMap::new(),
            original: LiveTelemetryMap::new(),
        }
    }

    pub(crate) fn replace(&mut self, settings: LiveTelemetryMap) -> Result<(), String> {
        if settings == self.settings && (!settings.is_empty() || self.original.is_empty()) {
            return Ok(());
        }
        if self.schema.is_none() {
            self.schema = Some(probe_camera_device(self.device_id, self.device_id)?);
        }
        let schema = self.schema.as_ref().expect("camera schema was loaded");
        let mut required = std::collections::BTreeSet::new();
        for id in settings.keys() {
            if let Some(feature) = schema.feature(id) {
                required.insert(id.as_str());
                required.extend(feature.auto_feature_id.as_deref());
                required.extend(
                    schema
                        .features
                        .iter()
                        .filter(|other| other.auto_feature_id.as_deref() == Some(id.as_str()))
                        .map(|other| other.id.as_str()),
                );
            }
        }
        if required.iter().any(|id| !self.original.contains_key(*id)) {
            let snapshot = read_camera_features(self.device_id)?;
            for id in &required {
                if let Some(value) = snapshot.get(*id) {
                    self.original
                        .entry((*id).to_owned())
                        .or_insert_with(|| value.clone());
                }
            }
        }
        let previous = |id: &str| self.original.get(id).cloned();
        let mut updates: LiveTelemetryMap = self
            .original
            .iter()
            .filter(|(id, _)| {
                !required.contains(id.as_str())
                    || (self.settings.contains_key(*id)
                        && !settings.contains_key(*id)
                        && !schema.features.iter().any(|feature| {
                            feature.auto_feature_id.as_deref() == Some(id.as_str())
                                && settings.contains_key(&feature.id)
                        }))
            })
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect();
        // Capture format choices are consumed by the capture session. Only readable hardware
        // controls can be temporarily overridden and restored.
        for (id, value) in &settings {
            if previous(id).is_some()
                && schema.feature(id).is_some_and(|feature| {
                    feature
                        .auto_feature_id
                        .as_deref()
                        .is_none_or(|mode| previous(mode).is_some())
                })
            {
                updates.insert(id.clone(), value.clone());
            }
        }
        apply_camera_features(self.device_id, &updates.into_iter().collect::<Vec<_>>())?;
        self.original.retain(|id, _| required.contains(id.as_str()));
        self.settings = settings;
        Ok(())
    }
}

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
impl Drop for CameraOverrides<'_> {
    fn drop(&mut self) {
        if let Err(error) = self.replace(LiveTelemetryMap::new()) {
            tracing::warn!(%error, "Could not restore camera controls");
        }
    }
}
