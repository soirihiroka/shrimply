//! Device-declared video input schemas, hardware control application, and live telemetry readback.
use crate::devices::{feature, screen_device_descriptor};
#[cfg(target_os = "linux")]
use crate::devices::{fps_choice_descriptor, resolution_choice_descriptor};
#[cfg(windows)]
use shrimply_project_types::DeviceFeatureDescriptor;
#[cfg(target_os = "linux")]
use shrimply_project_types::DeviceFeatureOption;
use shrimply_project_types::{
    DeviceFeatureKind, DeviceFeatureValue, LiveDeviceDescriptor, LiveMediaKind, LiveTelemetryMap,
};
use std::collections::BTreeSet;

#[cfg(target_os = "linux")]
mod v4l2 {
    use super::*;
    use std::ffi::CString;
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

    const V4L2_CID_EXPOSURE_AUTO: u32 = 0x009a_0901;
    const V4L2_CID_PRIVACY: u32 = 0x009a_0910;
    const V4L2_EXPOSURE_MANUAL: i32 = 1;

    const KNOWN_CIDS: &[(u32, &str, Option<&str>, Option<&str>)] = &[
        (0x009a_0901, "exposure_mode", None, None),
        (
            0x009a_0902,
            "exposure",
            Some("exposure_mode"),
            Some("100µs"),
        ),
        (0x009a_0918, "iso_mode", None, None),
        (0x009a_0917, "iso", Some("iso_mode"), Some("ISO")),
        (0x0098_0912, "auto_gain", None, None),
        (0x0098_0913, "gain", Some("auto_gain"), None),
        (0x009a_090c, "auto_focus", None, None),
        (0x009a_090a, "focus", Some("auto_focus"), None),
        (0x0098_090c, "auto_white_balance", None, None),
        (
            0x0098_091a,
            "white_balance_temperature",
            Some("auto_white_balance"),
            Some("K"),
        ),
        (0x0098_0900, "brightness", None, None),
        (0x0098_0901, "contrast", None, None),
        (0x0098_0902, "saturation", None, None),
        (0x0098_091b, "sharpness", None, None),
        (0x0098_0903, "hue", None, None),
        (0x0098_0910, "gamma", None, None),
        (0x0098_091c, "backlight_compensation", None, None),
        (0x0098_0918, "power_line_frequency", None, None),
        (0x009a_090d, "zoom", None, None),
        (0x009a_0908, "pan", None, None),
        (0x009a_0909, "tilt", None, None),
        (0x009a_0911, "iris", None, None),
    ];

    const fn iowr(ty: u8, nr: u8, size: usize) -> libc::c_ulong {
        ((3_u32 << 30) | ((size as u32) << 16) | ((ty as u32) << 8) | (nr as u32)) as libc::c_ulong
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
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
    #[derive(Clone, Copy, Default)]
    struct V4l2QueryMenu {
        id: u32,
        index: u32,
        name_or_value: [u8; 32],
        reserved: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct V4l2Control {
        id: u32,
        value: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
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
    #[derive(Clone, Copy, Default)]
    struct V4l2FrmSizeEnum {
        index: u32,
        pixel_format: u32,
        size_type: u32,
        discrete_or_stepwise: [u32; 6],
        reserved: [u32; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct V4l2FrmIvalEnum {
        index: u32,
        pixel_format: u32,
        width: u32,
        height: u32,
        ival_type: u32,
        discrete_or_stepwise: [u32; 6],
        reserved: [u32; 2],
    }

    const VIDIOC_ENUM_FMT: libc::c_ulong = iowr(b'V', 2, size_of::<V4l2FmtDesc>());
    const VIDIOC_G_CTRL: libc::c_ulong = iowr(b'V', 27, size_of::<V4l2Control>());
    const VIDIOC_S_CTRL: libc::c_ulong = iowr(b'V', 28, size_of::<V4l2Control>());
    const VIDIOC_QUERYCTRL: libc::c_ulong = iowr(b'V', 36, size_of::<V4l2QueryCtrl>());
    const VIDIOC_QUERYMENU: libc::c_ulong = iowr(b'V', 37, size_of::<V4l2QueryMenu>());
    const VIDIOC_ENUM_FRAMESIZES: libc::c_ulong = iowr(b'V', 74, size_of::<V4l2FrmSizeEnum>());
    const VIDIOC_ENUM_FRAMEINTERVALS: libc::c_ulong = iowr(b'V', 75, size_of::<V4l2FrmIvalEnum>());

    fn ioctl<T>(fd: libc::c_int, req: libc::c_ulong, data: &mut T) -> bool {
        unsafe { libc::ioctl(fd, req as _, data) == 0 }
    }

    struct QueriedControl {
        query: V4l2QueryCtrl,
        id: String,
        auto_feature: Option<&'static str>,
        unit: Option<&'static str>,
        read_only: bool,
    }

    pub(super) struct Handle {
        fd: OwnedFd,
        controls: Vec<QueriedControl>,
    }

    impl Handle {
        pub(super) fn open(path: &str) -> Result<Self, String> {
            let cpath = CString::new(path).map_err(|error| error.to_string())?;
            let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK) };
            if fd < 0 {
                return Err(format!(
                    "Could not open camera {path}: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let fd = unsafe { OwnedFd::from_raw_fd(fd) };
            let controls = query_all_controls(fd.as_raw_fd());
            Ok(Self { fd, controls })
        }

        pub(super) fn control_links(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
            self.controls
                .iter()
                .map(|ctrl| (ctrl.id.as_str(), ctrl.auto_feature))
        }

        pub(super) fn read_features(&self) -> LiveTelemetryMap {
            let raw = self.fd.as_raw_fd();
            self.controls
                .iter()
                .filter_map(|ctrl| Some((ctrl.id.clone(), read_control_value(raw, ctrl)?)))
                .collect()
        }

        pub(super) fn apply(&self, updates: &[(String, DeviceFeatureValue)]) -> Result<(), String> {
            if updates.is_empty() {
                return Ok(());
            }
            let raw = self.fd.as_raw_fd();
            let explicit: BTreeSet<&str> = updates.iter().map(|(id, _)| id.as_str()).collect();
            for (id, _) in updates {
                if let Some(auto_id) = self
                    .controls
                    .iter()
                    .find(|c| c.id == *id)
                    .and_then(|c| c.auto_feature)
                    && !explicit.contains(auto_id)
                    && let Some(auto_ctrl) = self.controls.iter().find(|c| c.id == auto_id)
                {
                    let manual = if auto_ctrl.query.id == V4L2_CID_EXPOSURE_AUTO {
                        V4L2_EXPOSURE_MANUAL
                    } else {
                        0
                    };
                    set_raw(raw, &auto_ctrl.query, manual)?;
                }
            }
            let mut ordered: Vec<_> = updates.iter().collect();
            ordered.sort_by_key(|(id, _)| {
                usize::from(
                    !self
                        .controls
                        .iter()
                        .any(|c| c.auto_feature == Some(id.as_str())),
                )
            });
            for (id, value) in ordered {
                let Some(ctrl) = self.controls.iter().find(|c| c.id == *id && !c.read_only) else {
                    continue;
                };
                let raw_value = if ctrl.query.ctrl_type == V4L2_CTRL_TYPE_INTEGER_MENU {
                    (ctrl.query.minimum..=ctrl.query.maximum).find(|&index| {
                        menu_value(raw, ctrl.query.id, index, true)
                            .is_some_and(|option| Some(option.value.as_str()) == value.as_str())
                    })
                } else {
                    value.as_i64().and_then(|v| i32::try_from(v).ok())
                };
                if let Some(raw_value) = raw_value {
                    set_raw(raw, &ctrl.query, raw_value)?;
                }
            }
            Ok(())
        }
    }

    fn cid_metadata(id: u32, name: &str) -> (String, Option<&'static str>, Option<&'static str>) {
        if let Some(&(_, slug, auto, unit)) = KNOWN_CIDS.iter().find(|&&(cid, ..)| cid == id) {
            return (slug.into(), auto, unit);
        }
        let slug: String = name
            .to_ascii_lowercase()
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
            .collect();
        (format!("v4l2_{id:08x}_{slug}"), None, None)
    }

    fn cstr_name(bytes: &[u8; 32]) -> String {
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        std::str::from_utf8(&bytes[..len])
            .unwrap_or("")
            .trim()
            .to_owned()
    }

    fn query_all_controls(fd: libc::c_int) -> Vec<QueriedControl> {
        let mut results = Vec::new();
        let mut query = V4l2QueryCtrl {
            id: V4L2_CTRL_FLAG_NEXT_CTRL,
            ..Default::default()
        };
        while ioctl(fd, VIDIOC_QUERYCTRL, &mut query) {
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
                let (id, auto_feature, unit) = cid_metadata(cid, &cstr_name(&query.name));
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
        for i in 0..results.len() {
            if let Some(auto_id) = results[i].auto_feature
                && !results.iter().any(|c| c.id == auto_id)
            {
                results[i].auto_feature = None;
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
            ..Default::default()
        };
        if !ioctl(fd, VIDIOC_QUERYMENU, &mut menu) {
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
        if !ioctl(fd, VIDIOC_G_CTRL, &mut raw) {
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

    fn set_raw(fd: libc::c_int, query: &V4l2QueryCtrl, raw_val: i32) -> Result<(), String> {
        let mut ctrl = V4l2Control {
            id: query.id,
            value: raw_val.clamp(query.minimum, query.maximum),
        };
        if !ioctl(fd, VIDIOC_S_CTRL, &mut ctrl) {
            return Err(format!(
                "{}: {}",
                cstr_name(&query.name),
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    pub(super) fn probe_device(
        device_id: &str,
        name: &str,
    ) -> Result<LiveDeviceDescriptor, String> {
        let handle = Handle::open(device_id)?;
        let raw = handle.fd.as_raw_fd();
        let mut sizes = BTreeSet::new();
        let mut fps_set = BTreeSet::new();
        for fmt_index in 0.. {
            let mut fmt = V4l2FmtDesc {
                index: fmt_index,
                buf_type: V4L2_BUF_TYPE_VIDEO_CAPTURE,
                ..Default::default()
            };
            if !ioctl(raw, VIDIOC_ENUM_FMT, &mut fmt) {
                break;
            }
            for size_index in 0.. {
                let mut fsize = V4l2FrmSizeEnum {
                    index: size_index,
                    pixel_format: fmt.pixelformat,
                    ..Default::default()
                };
                if !ioctl(raw, VIDIOC_ENUM_FRAMESIZES, &mut fsize) {
                    break;
                }
                if fsize.size_type != V4L2_FRMSIZE_TYPE_DISCRETE {
                    continue;
                }
                let [width, height] =
                    [fsize.discrete_or_stepwise[0], fsize.discrete_or_stepwise[1]];
                sizes.insert((width, height));
                for ival_index in 0.. {
                    let mut fival = V4l2FrmIvalEnum {
                        index: ival_index,
                        pixel_format: fmt.pixelformat,
                        width,
                        height,
                        ..Default::default()
                    };
                    if !ioctl(raw, VIDIOC_ENUM_FRAMEINTERVALS, &mut fival) {
                        break;
                    }
                    if fival.ival_type == V4L2_FRMIVAL_TYPE_DISCRETE {
                        let (num, den) =
                            (fival.discrete_or_stepwise[1], fival.discrete_or_stepwise[0]);
                        if num > 0 && den > 0 {
                            fps_set.insert((num, den));
                        }
                    }
                }
            }
        }
        let mut sorted_sizes: Vec<_> = sizes.into_iter().collect();
        sorted_sizes.sort_by_key(|&(w, h)| std::cmp::Reverse(u64::from(w) * u64::from(h)));
        let mut all_fps: Vec<_> = fps_set.into_iter().collect();
        all_fps.sort_by(|a, b| (b.0 as u64 * a.1 as u64).cmp(&(a.0 as u64 * b.1 as u64)));

        let mut features = Vec::new();
        if !sorted_sizes.is_empty() {
            features.push(resolution_choice_descriptor(&sorted_sizes));
        }
        if !all_fps.is_empty() {
            features.push(fps_choice_descriptor(&all_fps));
        }

        for ctrl in handle.controls {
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
            let label = if label.is_empty() {
                format!("Control {:x}", ctrl.query.id)
            } else {
                label
            };
            let mut desc = feature(ctrl.id, label, kind, current);
            desc.keyframeable = keyframeable;
            desc.auto_feature_id = ctrl.auto_feature.map(str::to_owned);
            desc.read_only = ctrl.read_only;
            features.push(desc);
        }

        Ok(LiveDeviceDescriptor {
            id: device_id.to_owned(),
            name: name.to_owned(),
            media: LiveMediaKind::Video,
            device_type: "v4l2_camera".into(),
            features,
        })
    }
}

#[cfg(windows)]
pub(crate) mod dshow {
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
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, CreateBindCtx, IBindCtx, IMoniker,
                StructuredStorage::IPropertyBag,
            },
            Variant::VARIANT,
        },
    };
    use windows::core::{BSTR, Interface, Result as WinResult, w};

    struct ComGuard(bool);

    impl ComGuard {
        fn init() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if hr != RPC_E_CHANGED_MODE {
                hr.ok().map_err(|error| error.to_string())?;
            }
            Ok(Self(hr.is_ok()))
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn for_each_camera<T>(
        mut visit: impl FnMut(String, &IMoniker, &IBindCtx) -> Result<Option<T>, String>,
    ) -> Result<Option<T>, String> {
        let _com = ComGuard::init()?;
        unsafe {
            let devices: ICreateDevEnum =
                CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.to_string())?;
            let mut cameras = None;
            devices
                .CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut cameras, 0)
                .map_err(|e| e.to_string())?;
            let Some(cameras) = cameras else {
                return Ok(None);
            };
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
                if let Ok(name) = name
                    && let Some(found) = visit(name.replace(':', "_"), &camera, &context)?
                {
                    return Ok(Some(found));
                }
            }
            Ok(None)
        }
    }

    pub(crate) fn enumerate() -> Result<Vec<(String, String)>, String> {
        let mut rows = Vec::new();
        for_each_camera(|name, camera, context| {
            let label = unsafe {
                (|| {
                    let properties: IPropertyBag = camera.BindToStorage(context, None).ok()?;
                    let mut value = VARIANT::default();
                    properties.Read(w!("FriendlyName"), &mut value, None).ok()?;
                    Some(BSTR::try_from(&value).ok()?.display().to_string())
                })()
            }
            .unwrap_or_else(|| name.clone());
            rows.push((name, label));
            Ok(None::<()>)
        })?;
        Ok(rows)
    }

    type ControlSpec = (
        i32,
        &'static str,
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
    );

    const CAM_PROPS: &[ControlSpec] = &[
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

    const AMP_PROPS: &[ControlSpec] = &[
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

    trait ControlSet: Interface {
        const AUTO: i32;
        const MANUAL: i32;
        const PROPS: &'static [ControlSpec];
        unsafe fn get_range(&self, prop: i32) -> WinResult<(i32, i32, i32, i32, i32)>;
        unsafe fn get(&self, prop: i32) -> WinResult<(i32, i32)>;
        unsafe fn set(&self, prop: i32, val: i32, flags: i32) -> WinResult<()>;
    }

    macro_rules! impl_control_set {
        ($ty:ty, $auto:expr, $manual:expr, $props:expr) => {
            impl ControlSet for $ty {
                const AUTO: i32 = $auto;
                const MANUAL: i32 = $manual;
                const PROPS: &'static [ControlSpec] = $props;
                unsafe fn get_range(&self, prop: i32) -> WinResult<(i32, i32, i32, i32, i32)> {
                    let (mut min, mut max, mut step, mut default, mut caps) = (0, 0, 0, 0, 0);
                    unsafe {
                        self.GetRange(prop, &mut min, &mut max, &mut step, &mut default, &mut caps)?
                    };
                    Ok((min, max, step, default, caps))
                }
                unsafe fn get(&self, prop: i32) -> WinResult<(i32, i32)> {
                    let (mut val, mut flags) = (0, 0);
                    unsafe { self.Get(prop, &mut val, &mut flags)? };
                    Ok((val, flags))
                }
                unsafe fn set(&self, prop: i32, val: i32, flags: i32) -> WinResult<()> {
                    unsafe { self.Set(prop, val, flags) }
                }
            }
        };
    }

    impl_control_set!(
        IAMCameraControl,
        CameraControl_Flags_Auto.0,
        CameraControl_Flags_Manual.0,
        CAM_PROPS
    );
    impl_control_set!(
        IAMVideoProcAmp,
        VideoProcAmp_Flags_Auto.0,
        VideoProcAmp_Flags_Manual.0,
        AMP_PROPS
    );

    fn probe_set<C: ControlSet>(ctrl: Option<&C>, features: &mut Vec<DeviceFeatureDescriptor>) {
        let Some(ctrl) = ctrl else { return };
        for &(prop, id, label, auto_id, unit) in C::PROPS {
            let Ok((min, max, step, default, caps)) = (unsafe { ctrl.get_range(prop) }) else {
                continue;
            };
            let (val, flags) = unsafe { ctrl.get(prop) }.unwrap_or((default, 0));
            let has_auto = auto_id.is_some() && (caps & C::AUTO) != 0;
            if let Some(auto_id) = auto_id
                && has_auto
            {
                features.push(feature(
                    auto_id,
                    format!("Auto {label}"),
                    DeviceFeatureKind::Bool { default: true },
                    Some(DeviceFeatureValue::Bool((flags & C::AUTO) != 0)),
                ));
            }
            let mut desc = feature(
                id,
                label,
                DeviceFeatureKind::Int {
                    min: i64::from(min),
                    max: i64::from(max),
                    step: i64::from(step.max(1)),
                    default: i64::from(default),
                    unit: unit.map(str::to_owned),
                },
                Some(DeviceFeatureValue::Int(i64::from(val))),
            );
            desc.keyframeable = true;
            desc.auto_feature_id = has_auto.then(|| auto_id.unwrap().to_owned());
            features.push(desc);
        }
    }

    fn collect_links<C: ControlSet>(
        ctrl: Option<&C>,
        links: &mut Vec<(&'static str, Option<&'static str>)>,
    ) {
        let Some(ctrl) = ctrl else { return };
        for &(prop, id, _, auto_id, _) in C::PROPS {
            let Ok((_, _, _, _, caps)) = (unsafe { ctrl.get_range(prop) }) else {
                continue;
            };
            let auto = auto_id.filter(|_| (caps & C::AUTO) != 0);
            if let Some(auto_id) = auto {
                links.push((auto_id, None));
            }
            links.push((id, auto));
        }
    }

    fn read_set<C: ControlSet>(ctrl: Option<&C>, telemetry: &mut LiveTelemetryMap) {
        let Some(ctrl) = ctrl else { return };
        for &(prop, id, _, auto_id, _) in C::PROPS {
            if let Ok((val, flags)) = unsafe { ctrl.get(prop) } {
                telemetry.insert(id.into(), DeviceFeatureValue::Int(i64::from(val)));
                if let Some(auto_id) = auto_id {
                    telemetry.insert(
                        auto_id.into(),
                        DeviceFeatureValue::Bool((flags & C::AUTO) != 0),
                    );
                }
            }
        }
    }

    fn apply_set<C: ControlSet>(ctrl: Option<&C>, id: &str, int_val: i32) -> Result<(), String> {
        let Some(ctrl) = ctrl else { return Ok(()) };
        for &(prop, key, _, auto_id, _) in C::PROPS {
            if id == key {
                unsafe { ctrl.set(prop, int_val, C::MANUAL) }.map_err(|e| e.to_string())?;
            } else if auto_id == Some(id) {
                let flag = if int_val != 0 { C::AUTO } else { C::MANUAL };
                let (cur, _) = unsafe { ctrl.get(prop) }.map_err(|e| e.to_string())?;
                unsafe { ctrl.set(prop, cur, flag) }.map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub(super) struct Handle {
        // Released before `_com` drops and calls `CoUninitialize`.
        cam: Option<IAMCameraControl>,
        amp: Option<IAMVideoProcAmp>,
        links: Vec<(&'static str, Option<&'static str>)>,
        _com: ComGuard,
    }

    impl Handle {
        pub(super) fn open(device_id: &str) -> Result<Self, String> {
            let com = ComGuard::init()?;
            let (cam, amp) = for_each_camera(|name, camera, context| {
                if name != device_id {
                    return Ok(None);
                }
                let filter: IBaseFilter =
                    unsafe { camera.BindToObject(context, None) }.map_err(|e| e.to_string())?;
                Ok(Some((
                    filter.cast::<IAMCameraControl>().ok(),
                    filter.cast::<IAMVideoProcAmp>().ok(),
                )))
            })?
            .ok_or_else(|| format!("Camera {device_id} not found"))?;
            let mut links = Vec::new();
            collect_links(cam.as_ref(), &mut links);
            collect_links(amp.as_ref(), &mut links);
            Ok(Self {
                cam,
                amp,
                links,
                _com: com,
            })
        }

        pub(super) fn control_links(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
            self.links.iter().copied()
        }

        pub(super) fn read_features(&self) -> LiveTelemetryMap {
            let mut telemetry = LiveTelemetryMap::new();
            read_set(self.cam.as_ref(), &mut telemetry);
            read_set(self.amp.as_ref(), &mut telemetry);
            telemetry
        }

        pub(super) fn apply(&self, updates: &[(String, DeviceFeatureValue)]) -> Result<(), String> {
            if updates.is_empty() {
                return Ok(());
            }
            let mut ordered: Vec<_> = updates.iter().collect();
            ordered.sort_by_key(|(id, _)| {
                CAM_PROPS
                    .iter()
                    .chain(AMP_PROPS)
                    .any(|prop| prop.3 == Some(id.as_str()))
            });
            for (id, value) in ordered {
                if let Some(int_val) = value.as_i64().map(|v| v as i32) {
                    apply_set(self.cam.as_ref(), id, int_val)?;
                    apply_set(self.amp.as_ref(), id, int_val)?;
                }
            }
            Ok(())
        }
    }

    pub(super) fn probe_device(
        device_id: &str,
        name: &str,
    ) -> Result<LiveDeviceDescriptor, String> {
        let handle = Handle::open(device_id)?;
        let mut features = Vec::new();
        probe_set(handle.cam.as_ref(), &mut features);
        probe_set(handle.amp.as_ref(), &mut features);
        Ok(LiveDeviceDescriptor {
            id: device_id.to_owned(),
            name: name.to_owned(),
            media: LiveMediaKind::Video,
            device_type: "dshow_camera".into(),
            features,
        })
    }
}

#[cfg(windows)]
use dshow as platform;
#[cfg(target_os = "linux")]
use v4l2 as platform;

pub fn local_video_devices(previous: &[LiveDeviceDescriptor]) -> Vec<LiveDeviceDescriptor> {
    let mut devices = vec![screen_device_descriptor()];
    for (device_id, name) in crate::camera::devices() {
        match platform::probe_device(&device_id, &name) {
            Ok(descriptor) => devices.push(descriptor),
            Err(error) => {
                tracing::debug!(camera = %device_id, %error, "Could not probe camera features");
                let features = previous
                    .iter()
                    .find(|d| d.media == LiveMediaKind::Video && d.id == device_id)
                    .map(|d| d.features.clone())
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

pub(crate) struct CameraOverrides<'a> {
    device_id: &'a str,
    handle: Option<platform::Handle>,
    settings: LiveTelemetryMap,
    original: LiveTelemetryMap,
}

impl<'a> CameraOverrides<'a> {
    pub(crate) fn new(device_id: &'a str) -> Self {
        Self {
            device_id,
            handle: None,
            settings: LiveTelemetryMap::new(),
            original: LiveTelemetryMap::new(),
        }
    }

    fn ensure_handle(&mut self) -> Result<&platform::Handle, String> {
        if self.handle.is_none() {
            self.handle = Some(platform::Handle::open(self.device_id)?);
        }
        Ok(self.handle.as_ref().expect("camera handle opened"))
    }

    pub(crate) fn read_features(&mut self) -> Result<LiveTelemetryMap, String> {
        Ok(self.ensure_handle()?.read_features())
    }

    pub(crate) fn replace(&mut self, settings: LiveTelemetryMap) -> Result<(), String> {
        if settings == self.settings && (!settings.is_empty() || self.original.is_empty()) {
            return Ok(());
        }
        self.ensure_handle()?;
        let handle = self.handle.as_ref().expect("camera handle opened");
        let links: Vec<_> = handle.control_links().collect();
        let auto_of = |id: &str| {
            links
                .iter()
                .find(|&&(cid, _)| cid == id)
                .and_then(|&(_, auto)| auto)
        };
        let mut required = BTreeSet::new();
        for id in settings.keys() {
            if links.iter().any(|&&(cid, _)| cid == id.as_str()) {
                required.insert(id.as_str());
                required.extend(auto_of(id));
                required.extend(
                    links
                        .iter()
                        .filter(|&&(_, auto)| auto == Some(id.as_str()))
                        .map(|&(cid, _)| cid),
                );
            }
        }
        if required.iter().any(|id| !self.original.contains_key(*id)) {
            let snapshot = handle.read_features();
            for id in &required {
                if let Some(value) = snapshot.get(*id) {
                    self.original
                        .entry((*id).to_owned())
                        .or_insert_with(|| value.clone());
                }
            }
        }
        let mut updates: LiveTelemetryMap = self
            .original
            .iter()
            .filter(|(id, _)| {
                !required.contains(id.as_str())
                    || (self.settings.contains_key(*id)
                        && !settings.contains_key(*id)
                        && !links.iter().any(|&(cid, auto)| {
                            auto == Some(id.as_str()) && settings.contains_key(cid)
                        }))
            })
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect();
        for (id, value) in &settings {
            if self.original.contains_key(id)
                && auto_of(id).is_none_or(|mode| self.original.contains_key(mode))
            {
                updates.insert(id.clone(), value.clone());
            }
        }
        handle.apply(&updates.into_iter().collect::<Vec<_>>())?;
        self.original.retain(|id, _| required.contains(id.as_str()));
        self.settings = settings;
        Ok(())
    }
}

impl Drop for CameraOverrides<'_> {
    fn drop(&mut self) {
        if let Err(error) = self.replace(LiveTelemetryMap::new()) {
            tracing::warn!(%error, "Could not restore camera controls");
        }
    }
}
