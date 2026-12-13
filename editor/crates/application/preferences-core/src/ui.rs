use super::*;

pub const SETTINGS_TITLE: &str = "Settings";
pub const SETTINGS_WIDE_WIDTH: u32 = 780;
pub const SETTINGS_SIDEBAR_WIDTH: u32 = 200;

const VISUAL_DURATION_UNITS_PER_SECOND: i64 = 10;
const GPU_MEMORY_UNITS_PER_GIB: i64 = 4;
const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreferencePage {
    Appearance,
    Performance,
    Cache,
    Trust,
    Integrations,
    Servers,
}

impl PreferencePage {
    pub const ALL: [Self; 5 + (!cfg!(target_arch = "wasm32")) as usize] = [
        Self::Appearance,
        Self::Performance,
        Self::Cache,
        #[cfg(not(target_arch = "wasm32"))]
        Self::Trust,
        Self::Integrations,
        Self::Servers,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Performance => "performance",
            Self::Cache => "cache",
            Self::Trust => "trust",
            Self::Integrations => "integrations",
            Self::Servers => "servers",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Performance => "Performance",
            Self::Cache => "Cache",
            Self::Trust => "Trust",
            Self::Integrations => "Integrations",
            Self::Servers => "Servers",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Appearance => "appearance-symbolic",
            Self::Performance => "speedometer-symbolic",
            Self::Cache => "folder-download-symbolic",
            Self::Trust => "security-high-symbolic",
            Self::Integrations => "application-x-executable-symbolic",
            Self::Servers => "network-server-symbolic",
        }
    }

    pub fn color(self) -> &'static str {
        match self {
            Self::Appearance => "#7956BE",
            Self::Performance => "#B95728",
            Self::Cache => "#007184",
            Self::Trust => "#218051",
            Self::Integrations => "#7651A6",
            Self::Servers => "#336AC6",
        }
    }

    pub fn options(self, group: &str) -> impl Iterator<Item = PreferenceId> + '_ {
        PreferenceId::ALL.into_iter().filter(move |id| {
            let presentation = id.presentation();
            presentation.in_settings
                && presentation.available
                && presentation.category == self
                && presentation.group == group
        })
    }

    pub fn groups(self) -> &'static [&'static str] {
        match self {
            Self::Appearance => &["Captions", "Text", "Preview", "Timeline"],
            Self::Performance => &["Acceleration Device", "Decoding", "Memory"],
            Self::Cache => &[],
            Self::Trust => &["Trusted sources"],
            Self::Integrations => &["Command Line", "Blender"],
            Self::Servers => &["Project Servers", "Inference Servers"],
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeDevicePresentation {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComputeServerPresentation {
    pub summary: String,
    pub version: String,
    pub version_detail: Option<String>,
    pub protocol: String,
    pub torch: String,
    pub cuda: String,
    pub devices: Vec<ComputeDevicePresentation>,
    pub selected_device: Option<usize>,
    pub jobs: String,
    pub reservations: String,
    pub workers: String,
    pub features: String,
}

pub fn present_compute_server(status: &ServerStatus) -> ComputeServerPresentation {
    let version = if status.server.git_short_hash.is_empty() {
        status.server.version.clone()
    } else {
        format!(
            "{} ({})",
            status.server.version, status.server.git_short_hash
        )
    };
    let localized_version =
        shrimply_i18n::text_args("Version %{version}", &[("version", version.clone())]);
    let summary = if status.status.eq_ignore_ascii_case("ok") {
        localized_version
    } else {
        format!("{localized_version} · {}", status.status.to_uppercase())
    };
    let devices = status
        .torch
        .devices
        .iter()
        .map(|device| ComputeDevicePresentation {
            id: device.id.clone(),
            label: device.total_memory_bytes.map_or_else(
                || device.name.clone(),
                |bytes| {
                    format!(
                        "{} · {} ({:.1} GiB)",
                        device.id.to_uppercase().replace(':', " "),
                        device.name,
                        bytes as f64 / BYTES_PER_GIB
                    )
                },
            ),
        })
        .collect::<Vec<_>>();
    let selected_device = status
        .torch
        .devices
        .iter()
        .position(|device| device.id == status.torch.selected_device);
    let workers = status
        .compute
        .workers
        .iter()
        .map(|worker| {
            let configuration = worker
                .configuration
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{} · {}{} · {} ×{}",
                worker.service,
                worker.model,
                if configuration.is_empty() {
                    String::new()
                } else {
                    format!(" ({configuration})")
                },
                worker.state,
                worker.copies
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    ComputeServerPresentation {
        summary,
        version,
        version_detail: (!status.server.git_hash.is_empty())
            .then(|| status.server.git_hash.clone()),
        protocol: format!("{}.{}", status.protocol.major, status.protocol.minor),
        torch: status.torch.version.clone(),
        cuda: match (&status.torch.cuda_runtime, status.torch.cuda_available) {
            (Some(runtime), true) => {
                shrimply_i18n::text_args("%{runtime} · Available", &[("runtime", runtime.clone())])
            }
            (None, true) => shrimply_i18n::text("Available").into_owned(),
            (_, false) => shrimply_i18n::text("Unavailable").into_owned(),
        },
        devices,
        selected_device,
        jobs: shrimply_i18n::text_args(
            "%{queued} queued · %{active} active",
            &[
                ("queued", status.compute.queued_jobs.to_string()),
                ("active", status.compute.active_jobs.to_string()),
            ],
        ),
        reservations: format!(
            "RAM {:.1} GiB · VRAM {:.1} GiB",
            status.compute.reserved_ram_bytes as f64 / BYTES_PER_GIB,
            status.compute.reserved_vram_bytes as f64 / BYTES_PER_GIB
        ),
        workers: if workers.is_empty() {
            shrimply_i18n::text("None").into_owned()
        } else {
            workers
        },
        features: if status.capabilities.is_empty() {
            shrimply_i18n::text("None").into_owned()
        } else {
            status.capabilities.join(", ")
        },
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreferenceId {
    CaptionFontSize,
    CaptionBackgroundColor,
    DefaultTextFontFamily,
    DefaultVisualDuration,
    TimelineSnapRadius,
    PreviewZoomPan,
    PreviewControlsVisible,
    TextSelectionColor,
    PreviewPadding,
    PreviewShadowSize,
    PreviewUpsampleMethod,
    PreviewDownsampleMethod,
    PreviewVideoRecording,
    TemporalDecoderPoolSize,
    GpuHostMemory,
    BlenderBinary,
}

impl PreferenceId {
    pub const ALL: [Self; 16] = [
        Self::CaptionFontSize,
        Self::CaptionBackgroundColor,
        Self::DefaultTextFontFamily,
        Self::DefaultVisualDuration,
        Self::TimelineSnapRadius,
        Self::PreviewZoomPan,
        Self::PreviewControlsVisible,
        Self::TextSelectionColor,
        Self::PreviewPadding,
        Self::PreviewShadowSize,
        Self::PreviewUpsampleMethod,
        Self::PreviewDownsampleMethod,
        Self::PreviewVideoRecording,
        Self::TemporalDecoderPoolSize,
        Self::GpuHostMemory,
        Self::BlenderBinary,
    ];

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::CaptionFontSize => "caption-font-size",
            Self::CaptionBackgroundColor => "caption-background-color",
            Self::DefaultTextFontFamily => "default-text-font-family",
            Self::DefaultVisualDuration => "default-visual-duration",
            Self::TimelineSnapRadius => "timeline-snap-radius",
            Self::PreviewZoomPan => "preview-zoom-pan",
            Self::PreviewControlsVisible => "preview-controls-visible",
            Self::TextSelectionColor => "text-selection-color",
            Self::PreviewPadding => "preview-padding",
            Self::PreviewShadowSize => "preview-shadow-size",
            Self::PreviewUpsampleMethod => "preview-upsample-method",
            Self::PreviewDownsampleMethod => "preview-downsample-method",
            Self::PreviewVideoRecording => "preview-video-recording",
            Self::TemporalDecoderPoolSize => "temporal-decoder-pool-size",
            Self::GpuHostMemory => "gpu-host-memory",
            Self::BlenderBinary => "blender-binary",
        }
    }

    pub fn presentation(self) -> PreferencePresentation {
        let (category, label, subtitle, group, choices) = match self {
            Self::CaptionFontSize => (
                PreferencePage::Appearance,
                "Font Size",
                "",
                "Captions",
                &[][..],
            ),
            Self::CaptionBackgroundColor => (
                PreferencePage::Appearance,
                "Background Color",
                "",
                "Captions",
                &[][..],
            ),
            Self::DefaultTextFontFamily => (
                PreferencePage::Appearance,
                "Default Text Font",
                "",
                "Text",
                &[][..],
            ),
            Self::DefaultVisualDuration => (
                PreferencePage::Appearance,
                "Default Visual Duration",
                "",
                "Timeline",
                &[][..],
            ),
            Self::TimelineSnapRadius => (
                PreferencePage::Appearance,
                "Snap Attraction Radius",
                "Distance in pixels for timeline, beat, and preview snapping",
                "Timeline",
                &[][..],
            ),
            Self::PreviewControlsVisible => (
                PreferencePage::Appearance,
                "Show Preview Controls",
                "",
                "Preview",
                &[][..],
            ),
            Self::TextSelectionColor => (
                PreferencePage::Appearance,
                "Text Selection Color",
                "",
                "Preview",
                &[][..],
            ),
            Self::PreviewZoomPan => (
                PreferencePage::Appearance,
                "Preview zoom and pan",
                "Scroll to zoom; middle-drag to pan; middle-click to fit.",
                "Preview",
                &[][..],
            ),
            Self::PreviewPadding => (
                PreferencePage::Appearance,
                "Padding",
                "Space around the video frame in pixels",
                "Preview",
                &[][..],
            ),
            Self::PreviewShadowSize => (
                PreferencePage::Appearance,
                "Shadow Size",
                "Drop shadow extent around the video frame in pixels",
                "Preview",
                &[][..],
            ),
            Self::PreviewUpsampleMethod => (
                PreferencePage::Appearance,
                "Preview Upsample Method",
                "Filter used when the preview is larger than the video",
                "Preview",
                &["Nearest", "Bilinear"][..],
            ),
            Self::PreviewDownsampleMethod => (
                PreferencePage::Appearance,
                "Preview Downsample Method",
                "Filter used when the preview is smaller than the video",
                "Preview",
                &["Nearest", "Bilinear", "Trilinear"][..],
            ),
            Self::PreviewVideoRecording => (
                PreferencePage::Appearance,
                "Show Video Recording in Preview",
                "Composite active video recordings into the preview while recording",
                "Preview",
                &[][..],
            ),
            Self::TemporalDecoderPoolSize => (
                PreferencePage::Performance,
                "Temporal Decoder Pool Size",
                "Maximum number of active video decoder sessions",
                "Decoding",
                &[][..],
            ),
            Self::GpuHostMemory => (
                PreferencePage::Performance,
                "GPU Host Memory Budget",
                "Maximum system RAM available for CUDA spill and reconstructible GPU resources",
                "Memory",
                &[][..],
            ),
            Self::BlenderBinary => (
                PreferencePage::Integrations,
                "Blender Binary",
                "",
                "Blender",
                &[][..],
            ),
        };
        PreferencePresentation {
            label,
            subtitle,
            group,
            choices,
            category,
            in_settings: self != Self::PreviewControlsVisible,
            #[cfg(not(target_arch = "wasm32"))]
            available: self != Self::BlenderBinary || shrimply_blender_core::SUPPORTED,
            #[cfg(target_arch = "wasm32")]
            available: self != Self::BlenderBinary,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PreferencePresentation {
    pub label: &'static str,
    pub subtitle: &'static str,
    pub group: &'static str,
    pub choices: &'static [&'static str],
    pub category: PreferencePage,
    pub in_settings: bool,
    pub available: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PreferenceValue {
    Boolean(bool),
    Integer(i64),
    Text(String),
    Color(Color<u8>),
    FontFamily(FontFamily),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntegerRange {
    pub minimum: i64,
    pub maximum: i64,
    pub step: i64,
    pub scale: i64,
}

pub fn integer_range(id: PreferenceId) -> Option<IntegerRange> {
    let range = match id {
        PreferenceId::CaptionFontSize => IntegerRange {
            minimum: MIN_CAPTION_FONT_SIZE as i64,
            maximum: MAX_CAPTION_FONT_SIZE as i64,
            step: 1,
            scale: 1,
        },
        PreferenceId::DefaultVisualDuration => IntegerRange {
            minimum: panko_core::fraction_scaled_integer(
                MIN_VISUAL_DURATION.seconds,
                VISUAL_DURATION_UNITS_PER_SECOND,
            ),
            maximum: panko_core::fraction_scaled_integer(
                MAX_VISUAL_DURATION.seconds,
                VISUAL_DURATION_UNITS_PER_SECOND,
            ),
            step: 1,
            scale: VISUAL_DURATION_UNITS_PER_SECOND,
        },
        PreferenceId::TimelineSnapRadius => IntegerRange {
            minimum: i64::from(MIN_TIMELINE_SNAP_RADIUS_PX),
            maximum: i64::from(MAX_TIMELINE_SNAP_RADIUS_PX),
            step: 1,
            scale: 1,
        },
        PreferenceId::PreviewPadding => IntegerRange {
            minimum: 0,
            maximum: i64::from(MAX_PREVIEW_PADDING_PX),
            step: 1,
            scale: 1,
        },
        PreferenceId::PreviewShadowSize => IntegerRange {
            minimum: 0,
            maximum: i64::from(MAX_PREVIEW_SHADOW_SIZE_PX),
            step: 1,
            scale: 1,
        },
        PreferenceId::PreviewUpsampleMethod => IntegerRange {
            minimum: 0,
            maximum: 1,
            step: 1,
            scale: 1,
        },
        PreferenceId::PreviewDownsampleMethod => IntegerRange {
            minimum: 0,
            maximum: 2,
            step: 1,
            scale: 1,
        },
        PreferenceId::TemporalDecoderPoolSize => IntegerRange {
            minimum: i64::from(MIN_TEMPORAL_DECODER_POOL_SIZE),
            maximum: i64::from(MAX_TEMPORAL_DECODER_POOL_SIZE),
            step: 1,
            scale: 1,
        },
        PreferenceId::GpuHostMemory => IntegerRange {
            minimum: 0,
            maximum: panko_core::fraction_scaled_integer(
                physical_system_memory_gib(),
                GPU_MEMORY_UNITS_PER_GIB,
            ),
            step: 1,
            scale: GPU_MEMORY_UNITS_PER_GIB,
        },
        PreferenceId::PreviewControlsVisible
        | PreferenceId::PreviewZoomPan
        | PreferenceId::PreviewVideoRecording
        | PreferenceId::TextSelectionColor
        | PreferenceId::CaptionBackgroundColor
        | PreferenceId::DefaultTextFontFamily
        | PreferenceId::BlenderBinary => return None,
    };
    Some(range)
}

pub fn value(store: &SharedPreferences, id: PreferenceId) -> PreferenceValue {
    let snapshot = snapshot(store);
    match id {
        PreferenceId::CaptionFontSize => {
            PreferenceValue::Integer(snapshot.caption_font_size.round() as i64)
        }
        PreferenceId::CaptionBackgroundColor => {
            PreferenceValue::Color(snapshot.caption_background_color)
        }
        PreferenceId::TextSelectionColor => PreferenceValue::Color(snapshot.text_selection_color),
        PreferenceId::DefaultTextFontFamily => {
            PreferenceValue::FontFamily(snapshot.default_text_font_family)
        }
        PreferenceId::DefaultVisualDuration => PreferenceValue::Integer(
            panko_core::fraction_scaled_integer(snapshot.default_visual_duration.seconds, 10),
        ),
        PreferenceId::TimelineSnapRadius => {
            PreferenceValue::Integer(i64::from(snapshot.timeline_snap_radius_px))
        }
        PreferenceId::PreviewZoomPan => PreferenceValue::Boolean(snapshot.preview_zoom_pan_enabled),
        PreferenceId::PreviewControlsVisible => {
            PreferenceValue::Boolean(snapshot.preview_controls_visible)
        }
        PreferenceId::PreviewPadding => {
            PreferenceValue::Integer(i64::from(snapshot.preview_padding_px))
        }
        PreferenceId::PreviewShadowSize => {
            PreferenceValue::Integer(i64::from(snapshot.preview_shadow_size_px))
        }
        PreferenceId::PreviewUpsampleMethod => {
            PreferenceValue::Integer(match snapshot.preview_upsample_method {
                PreviewUpsampleMethod::Nearest => 0,
                PreviewUpsampleMethod::Bilinear => 1,
            })
        }
        PreferenceId::PreviewDownsampleMethod => {
            PreferenceValue::Integer(match snapshot.preview_downsample_method {
                PreviewDownsampleMethod::Nearest => 0,
                PreviewDownsampleMethod::Bilinear => 1,
                PreviewDownsampleMethod::Trilinear => 2,
            })
        }
        PreferenceId::PreviewVideoRecording => {
            PreferenceValue::Boolean(snapshot.preview_video_recording)
        }
        PreferenceId::TemporalDecoderPoolSize => {
            PreferenceValue::Integer(i64::from(snapshot.temporal_decoder_pool_size))
        }
        PreferenceId::GpuHostMemory => PreferenceValue::Integer(
            panko_core::fraction_scaled_integer(snapshot.gpu_host_memory_gib, 4),
        ),
        PreferenceId::BlenderBinary => PreferenceValue::Text(
            snapshot
                .blender_binary
                .map_or_else(String::new, |path| path.to_string_lossy().into_owned()),
        ),
    }
}

pub fn set_value(
    store: &SharedPreferences,
    id: PreferenceId,
    value: PreferenceValue,
) -> Result<(), &'static str> {
    match (id, value) {
        (PreferenceId::CaptionFontSize, PreferenceValue::Integer(value)) => {
            set_caption_font_size(store, value as f32)
        }
        (PreferenceId::CaptionBackgroundColor, PreferenceValue::Color(value)) => {
            set_caption_background_color(store, value)
        }
        (PreferenceId::TextSelectionColor, PreferenceValue::Color(value)) => {
            set_text_selection_color(store, value)
        }
        (PreferenceId::DefaultTextFontFamily, PreferenceValue::FontFamily(family)) => {
            set_default_text_font_family(store, family)
        }
        (PreferenceId::DefaultVisualDuration, PreferenceValue::Integer(tenths)) => {
            set_default_visual_duration(
                store,
                Time {
                    seconds: Fraction::new_raw(
                        tenths.max(1) as u64,
                        VISUAL_DURATION_UNITS_PER_SECOND as u64,
                    ),
                },
            )
        }
        (PreferenceId::TimelineSnapRadius, PreferenceValue::Integer(value)) => {
            set_timeline_snap_radius_px(store, value.max(0) as u32)
        }
        (PreferenceId::PreviewControlsVisible, PreferenceValue::Boolean(value)) => {
            set_preview_controls_visible(store, value)
        }
        (PreferenceId::PreviewZoomPan, PreferenceValue::Boolean(value)) => {
            set_preview_zoom_pan_enabled(store, value)
        }
        (PreferenceId::PreviewPadding, PreferenceValue::Integer(value)) => {
            set_preview_padding_px(store, value.max(0) as u32)
        }
        (PreferenceId::PreviewShadowSize, PreferenceValue::Integer(value)) => {
            set_preview_shadow_size_px(store, value.max(0) as u32)
        }
        (PreferenceId::PreviewUpsampleMethod, PreferenceValue::Integer(value)) => {
            let method = match value {
                0 => PreviewUpsampleMethod::Nearest,
                1 => PreviewUpsampleMethod::Bilinear,
                _ => return Err("Unknown preview upsample method"),
            };
            set_preview_upsample_method(store, method);
        }
        (PreferenceId::PreviewDownsampleMethod, PreferenceValue::Integer(value)) => {
            let method = match value {
                0 => PreviewDownsampleMethod::Nearest,
                1 => PreviewDownsampleMethod::Bilinear,
                2 => PreviewDownsampleMethod::Trilinear,
                _ => return Err("Unknown preview downsample method"),
            };
            set_preview_downsample_method(store, method);
        }
        (PreferenceId::PreviewVideoRecording, PreferenceValue::Boolean(enabled)) => {
            set_preview_video_recording(store, enabled);
        }
        (PreferenceId::TemporalDecoderPoolSize, PreferenceValue::Integer(value)) => {
            set_temporal_decoder_pool_size(store, value.max(0) as u32)
        }
        (PreferenceId::GpuHostMemory, PreferenceValue::Integer(quarters)) => {
            set_gpu_host_memory_gib(
                store,
                Fraction::new_raw(quarters.max(0) as u64, GPU_MEMORY_UNITS_PER_GIB as u64),
            )
        }
        (PreferenceId::BlenderBinary, PreferenceValue::Text(path)) => {
            set_blender_binary(store, (!path.is_empty()).then(|| Path::new(&path)))
        }
        _ => return Err("Preference value has the wrong type"),
    }
    Ok(())
}

pub fn compute_servers(store: &SharedPreferences) -> (Vec<String>, usize) {
    let snapshot = snapshot(store);
    let selected = snapshot
        .compute_server_urls
        .iter()
        .position(|url| url == &snapshot.compute_server_url)
        .unwrap_or_default();
    (snapshot.compute_server_urls, selected)
}

pub fn add_compute_server(store: &SharedPreferences, value: &str) -> Result<(), &'static str> {
    let url = normalize_server_url(value)?;
    let mut urls = snapshot(store).compute_server_urls;
    if !urls.contains(&url) {
        urls.push(url.clone());
        set_compute_server_urls(store, &urls);
    }
    set_compute_server_url(store, &url);
    Ok(())
}

pub fn edit_compute_server(
    store: &SharedPreferences,
    previous: &str,
    value: &str,
) -> Result<String, &'static str> {
    let url = normalize_server_url(value)?;
    let snapshot = snapshot(store);
    if !snapshot
        .compute_server_urls
        .iter()
        .any(|item| item == previous)
    {
        return Err("Server selection is no longer available");
    }
    let selected = snapshot.compute_server_url == previous;
    let mut urls = Vec::with_capacity(snapshot.compute_server_urls.len());
    for item in snapshot.compute_server_urls {
        let item = if item == previous { &url } else { &item };
        if !urls.contains(item) {
            urls.push(item.clone());
        }
    }
    set_compute_server_urls(store, &urls);
    if selected {
        set_compute_server_url(store, &url);
    }
    Ok(url)
}

pub fn remove_compute_server(store: &SharedPreferences, url: &str) {
    let snapshot = snapshot(store);
    if snapshot.compute_server_urls.len() <= 1
        || !snapshot.compute_server_urls.iter().any(|item| item == url)
    {
        return;
    }
    let mut urls = snapshot.compute_server_urls;
    urls.retain(|item| item != url);
    set_compute_server_urls(store, &urls);
    if snapshot.compute_server_url == url {
        set_compute_server_url(store, &urls[0]);
    }
}

pub fn select_compute_server(store: &SharedPreferences, url: &str) -> bool {
    if !snapshot(store)
        .compute_server_urls
        .iter()
        .any(|item| item == url)
    {
        return false;
    }
    set_compute_server_url(store, url);
    true
}
