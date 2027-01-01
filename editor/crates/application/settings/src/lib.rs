use panko::Color;
use panko_core::{Fraction, Time};
use shrimply_i18n::{LANGUAGES, SYSTEM, language_index};
use shrimply_project_document::project::{DEFAULT_TEXT_FONT_FAMILY, FontFamily};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_recent_projects::settings_db_path;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_rpc::db::{self, DbConnection as Connection, params};
use std::cell::RefCell;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
#[cfg(target_arch = "wasm32")]
use web_sys::Storage as Connection;

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod cli;
mod editor_layout;
pub mod panel;
pub mod remote;
pub mod shortcuts;
pub use editor_layout::{EditorLayout, update_editor_layout};
pub use shrimply_compute_client::server_status as compute_server_status;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_paths::cache_directory;

const KEY_DEFAULT_TEXT_FONT_FAMILY: &str = "text_font_family";
pub(crate) const KEY_COMPUTE_SERVER_URLS: &str = "compute_server_urls";
const KEY_PROJECT_SERVER_URLS: &str = "project_server_urls";
const KEY_RECENT_COMPUTE_ITEMS: &str = "recent_compute_items";
const KEY_RECENT_COMPUTE_SERVERS: &str = "recent_compute_servers";
const MAX_RECENT_COMPUTE_ITEMS: usize = 64;
const MAX_RECENT_COMPUTE_SERVERS: usize = 32;
const KEY_PREVIEW_IMAGE_FOLDER: &str = "preview_image_folder";
pub const DEFAULT_COMPUTE_SERVER_PORT: u16 = 27487;

const MIN_CAPTION_FONT_SIZE: f32 = 8.0;
const MAX_CAPTION_FONT_SIZE: f32 = 240.0;
const MIN_TIMELINE_SNAP_RADIUS_PX: u32 = 1;
const MAX_TIMELINE_SNAP_RADIUS_PX: u32 = 50;
const MIN_TIMELINE_SCROLL_SPEED_PCT: u32 = 25;
const MAX_TIMELINE_SCROLL_SPEED_PCT: u32 = 400;
pub(crate) const AUDIO_TRANSITION_DURATION_SCALE: i64 = 100;
pub const DEFAULT_AUDIO_TRANSITION_DURATION: Time = Time {
    seconds: Fraction::new_raw(1, 10),
};
const MIN_AUDIO_TRANSITION_DURATION: Time = Time {
    seconds: Fraction::new_raw(1, 100),
};
const MAX_AUDIO_TRANSITION_DURATION: Time = Time {
    seconds: Fraction::new_raw(10, 1),
};
const MAX_PREVIEW_PADDING_PX: u32 = 200;
const MAX_PREVIEW_SHADOW_SIZE_PX: u32 = 200;
const MIN_TEMPORAL_DECODER_POOL_SIZE: u32 = 1;
const MAX_TEMPORAL_DECODER_POOL_SIZE: u32 = 256;
const GIB_BYTES: u64 = 1024 * 1024 * 1024;
pub(crate) const VISUAL_DURATION_SCALE: i64 = 10;
pub(crate) const GPU_MEMORY_SCALE: i64 = 4;

pub const DEFAULT_VISUAL_DURATION: Time = Time {
    seconds: Fraction::new_raw(3, 1),
};
const MIN_VISUAL_DURATION: Time = Time {
    seconds: Fraction::new_raw(1, 10),
};
const MAX_VISUAL_DURATION: Time = Time {
    seconds: Fraction::new_raw(3600, 1),
};

macro_rules! string_enum {
    ($name:ident { $($variant:ident => $key:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name { $($variant,)+ }
        impl $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)+];
            const fn key(self) -> &'static str {
                match self { $(Self::$variant => $key,)+ }
            }
            fn from_key(value: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.key() == value)
            }
            pub(crate) fn from_index(index: i64) -> Option<Self> {
                usize::try_from(index).ok().and_then(|i| Self::ALL.get(i).copied())
            }
        }
    };
}

string_enum!(PreviewUpsampleMethod { Nearest => "nearest", Bilinear => "bilinear" });
string_enum!(PreviewDownsampleMethod { Nearest => "nearest", Bilinear => "bilinear", Trilinear => "trilinear" });
string_enum!(ScrollDirection { Normal => "normal", Reversed => "reversed" });
string_enum!(TrackpadAxes { Native => "native", Swapped => "swapped" });
string_enum!(WheelAxis { Horizontal => "horizontal", Vertical => "vertical" });
string_enum!(PlayheadFollowMode { Edge => "edge", Page => "page", Center => "center", Off => "off" });
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoriAppearance {
    Style,
    ColorScheme,
    CodeTheme,
    Primary,
}

impl NoriAppearance {
    const fn key(self) -> &'static str {
        match self {
            Self::Style => "nori_style",
            Self::CodeTheme => "nori_code_theme",
            Self::ColorScheme => "nori_color_scheme",
            Self::Primary => "nori_primary",
        }
    }
}

macro_rules! define_settings {
    (
        bools { $($b_vis:vis $b_field:ident => $b_key:literal = $b_def:expr, $b_set:ident;)* }
        u32s { $($u_field:ident => $u_key:literal = $u_def:expr, $u_min:expr => $u_max:expr, $u_set:ident;)* }
        colors { $($c_field:ident => $c_key:literal = $c_def:expr, $c_set:ident;)* }
        bool_strings { $($bs_field:ident => $bs_key:literal = $bs_def:literal, $bs_set:ident;)* }
        strings { $($s_vis:vis $s_field:ident => $s_key:literal = $s_def:expr, $s_set:ident;)* }
        enums { $($e_field:ident : $e_ty:ty => $e_key:literal = $e_def:expr, $e_set:ident;)* }
        custom {
            $(
                $c_vis:vis $field:ident : $ty:ty, |$conn:ident| $load:expr
                => $key:expr, |$enc:ident| $encode:expr, $setter:ident($arg:ident: $arg_ty:ty) => $norm:expr;
            )*
        }
    ) => {
        #[derive(Clone, PartialEq)]
        pub struct SettingsSnapshot {
            pub shortcuts: shortcuts::Shortcuts,
            pub editor_layout: EditorLayout,
            pub compute_server_urls: Vec<String>,
            pub project_server_urls: Vec<String>,
            pub recent_compute_items: Vec<String>,
            pub recent_compute_servers: Vec<String>,
            $( pub $b_field: bool, )*
            $( pub $u_field: u32, )*
            $( pub $c_field: Color<u8>, )*
            $( pub $bs_field: String, )*
            $( pub $s_field: String, )*
            $( pub $e_field: $e_ty, )*
            $( pub $field: $ty, )*
        }

        impl SettingsSnapshot {
            fn load(conn: Option<&Connection>) -> Self {
                let mut snapshot = Self {
                    shortcuts: shortcuts::Shortcuts::load(conn),
                    editor_layout: editor_layout::load(conn),
                    compute_server_urls: Vec::new(),
                    project_server_urls: Vec::new(),
                    recent_compute_items: Vec::new(),
                    recent_compute_servers: Vec::new(),
                    $( $b_field: read_bool(conn, $b_key, $b_def), )*
                    $( $u_field: read_u32(conn, $u_key, $u_def, $u_min, $u_max), )*
                    $( $c_field: read_color(conn, $c_key, $c_def), )*
                    $( $bs_field: read_str(conn, $bs_key, $bs_def, |v| matches!(v, "true" | "false")), )*
                    $( $s_field: read_str(conn, $s_key, $s_def, |_| true), )*
                    $( $e_field: read_parsed(conn, $e_key, $e_def, |v| v.key().into(), <$e_ty>::from_key), )*
                    $( $field: { let $conn = conn; $load }, )*
                };
                let legacy_compute_url =
                    read_str(conn, "compute_server_url", "", |_| true);
                snapshot.compute_server_urls =
                    read_urls(conn, KEY_COMPUTE_SERVER_URLS, &legacy_compute_url);
                snapshot.project_server_urls = read_urls(conn, KEY_PROJECT_SERVER_URLS, "");
                snapshot.recent_compute_items = read_urls(conn, KEY_RECENT_COMPUTE_ITEMS, "");
                snapshot.recent_compute_servers = read_urls(conn, KEY_RECENT_COMPUTE_SERVERS, "");
                snapshot
            }
        }

        $(
            $b_vis fn $b_set(store: &SharedSettings, value: bool) {
                update_pref(store, $b_key, value, |s| &mut s.$b_field, |&v| bool_str(v).to_owned());
            }
        )*
        $(
            pub(crate) fn $u_set(store: &SharedSettings, value: u32) {
                let next = value.clamp($u_min, $u_max);
                update_pref(store, $u_key, next, |s| &mut s.$u_field, ToString::to_string);
            }
        )*
        $(
            pub(crate) fn $c_set(store: &SharedSettings, color: Color<u8>) {
                update_pref(store, $c_key, color, |s| &mut s.$c_field, |c| c.to_rgba_u32().to_string());
            }
        )*
        $(
            pub fn $bs_set(store: &SharedSettings, enabled: bool) {
                update_pref(store, $bs_key, bool_str(enabled).to_owned(), |s| &mut s.$bs_field, Clone::clone);
            }
        )*
        $(
            $s_vis fn $s_set(store: &SharedSettings, value: &str) {
                update_pref(store, $s_key, value.to_owned(), |s| &mut s.$s_field, Clone::clone);
            }
        )*
        $(
            pub(crate) fn $e_set(store: &SharedSettings, value: $e_ty) {
                update_pref(store, $e_key, value, |s| &mut s.$e_field, |v| v.key().to_owned());
            }
        )*
        $(
            $c_vis fn $setter(store: &SharedSettings, $arg: $arg_ty) {
                if let Some(next) = $norm {
                    update_pref(store, $key, next, |s| &mut s.$field, |$enc| $encode);
                }
            }
        )*
    };
}

define_settings! {
    bools {
        pub(crate) preview_video_recording => "preview_video_recording" = true, set_preview_video_recording;
        pub(crate) preview_zoom_pan_enabled => "preview_zoom_pan_enabled" = true, set_preview_zoom_pan_enabled;
        pub preview_guides_visible => "preview_guides_visible" = false, set_preview_guides_visible;
        pub preview_controls_visible => "preview_controls_visible" = true, set_preview_controls_visible;
        pub preview_ocr_enabled => "preview_ocr_enabled" = true, set_preview_ocr_enabled;
        pub timeline_selection_follows_playhead => "timeline_selection_follows_playhead" = false, set_timeline_selection_follows_playhead;
        pub timeline_scrub_stops_playback => "timeline_scrub_stops_playback" = false, set_timeline_scrub_stops_playback;
    }
    u32s {
        timeline_snap_radius_px => "timeline_snap_radius_px" = 10, MIN_TIMELINE_SNAP_RADIUS_PX => MAX_TIMELINE_SNAP_RADIUS_PX, set_timeline_snap_radius_px;
        timeline_scroll_speed_pct => "timeline_scroll_speed_pct" = 100, MIN_TIMELINE_SCROLL_SPEED_PCT => MAX_TIMELINE_SCROLL_SPEED_PCT, set_timeline_scroll_speed_pct;
        preview_padding_px => "preview_padding_px" = 20, 0 => MAX_PREVIEW_PADDING_PX, set_preview_padding_px;
        preview_shadow_size_px => "preview_shadow_size_px" = 20, 0 => MAX_PREVIEW_SHADOW_SIZE_PX, set_preview_shadow_size_px;
        webgpu_power => "webgpu_power" = 0, 0 => 2, set_webgpu_power;
        temporal_decoder_pool_size => "temporal_decoder_pool_size" = 16, MIN_TEMPORAL_DECODER_POOL_SIZE => MAX_TEMPORAL_DECODER_POOL_SIZE, set_temporal_decoder_pool_size;
    }
    colors {
        caption_background_color => "caption_background_color" = Color::new(0, 0, 0, 204), set_caption_background_color;
        text_selection_color => "text_selection_color" = Color::from(Color::<f32>::YELLOW3.to_rgba_u32()), set_text_selection_color;
    }
    bool_strings {
        timeline_magnet => "timeline_magnet" = "true", set_timeline_magnet;
        timeline_beat_grid => "timeline_beat_grid" = "true", set_timeline_beat_grid;
    }
    strings {
        pub(crate) yt_dlp_binary => "yt_dlp_binary" = "", set_yt_dlp_binary;
        pub google_ai_api_key => "google_ai_api_key" = "", set_google_ai_api_key;
        pub last_stt_model => "last_stt_model" = "", set_last_stt_model;
        pub last_tts_model => "last_tts_model" = "", set_last_tts_model;
        pub effect_presets_json => "effect_presets" = "[]", set_effect_presets_json;
    }
    enums {
        preview_upsample_method: PreviewUpsampleMethod => "preview_upsample_method" = PreviewUpsampleMethod::Bilinear, set_preview_upsample_method;
        preview_downsample_method: PreviewDownsampleMethod => "preview_downsample_method" = PreviewDownsampleMethod::Trilinear, set_preview_downsample_method;
        timeline_wheel_direction: ScrollDirection => "timeline_wheel_direction" = ScrollDirection::Normal, set_timeline_wheel_direction;
        timeline_trackpad_direction: ScrollDirection => "timeline_trackpad_direction" = ScrollDirection::Normal, set_timeline_trackpad_direction;
        timeline_trackpad_axes: TrackpadAxes => "timeline_trackpad_axes" = TrackpadAxes::Native, set_timeline_trackpad_axes;
        timeline_wheel_axis: WheelAxis => "timeline_wheel_axis" = WheelAxis::Horizontal, set_timeline_wheel_axis;
        timeline_playhead_follow: PlayheadFollowMode => "timeline_playhead_follow" = PlayheadFollowMode::Edge, set_timeline_playhead_follow;
    }
    custom {
        pub(crate) language: &'static str,
            |conn| read_parsed(conn, "language", SYSTEM, |v| (*v).to_owned(), |key| language_index(key).map(|i| LANGUAGES[i].0))
            => "language", |v| (*v).to_owned(),
            set_language(index: usize) => LANGUAGES.get(index).map(|&(key, _)| key);
        pub(crate) caption_font_size: f32,
            |conn| read_f32(conn, "caption_font_size", 32.0, MIN_CAPTION_FONT_SIZE, MAX_CAPTION_FONT_SIZE)
            => "caption_font_size", |v| v.to_string(),
            set_caption_font_size(v: f32) => Some(v.clamp(MIN_CAPTION_FONT_SIZE, MAX_CAPTION_FONT_SIZE));
        pub timeline_cursor: String,
            |conn| read_str(conn, "timeline_cursor", "pointer", |v| matches!(v, "pointer" | "cut"))
            => "timeline_cursor", |v| v.clone(),
            set_timeline_cursor(cursor: &str) => matches!(cursor, "pointer" | "cut").then(|| cursor.to_owned());
        pub timeline_drag_collision_mode: String,
            |conn| read_str(conn, "timeline_drag_collision_mode", "overwrite", |v| matches!(v, "overwrite" | "block" | "new_track"))
            => "timeline_drag_collision_mode", |v| v.clone(),
            set_timeline_drag_collision_mode(mode: &str) => matches!(mode, "overwrite" | "block" | "new_track").then(|| mode.to_owned());
        pub(crate) default_visual_duration: Time,
            |conn| conn.map_or(DEFAULT_VISUAL_DURATION, |c| Time::from_seconds_f64(f64::from(read_f32(
                Some(c), "default_visual_duration_seconds",
                DEFAULT_VISUAL_DURATION.as_secs_f64() as f32,
                MIN_VISUAL_DURATION.as_secs_f64() as f32,
                MAX_VISUAL_DURATION.as_secs_f64() as f32,
            ))))
            => "default_visual_duration_seconds", |v| v.as_secs_f64().to_string(),
            set_default_visual_duration(duration: Time) => Some(duration.clamp(MIN_VISUAL_DURATION, MAX_VISUAL_DURATION));
        pub default_audio_transition_duration: Time,
            |conn| conn.map_or(DEFAULT_AUDIO_TRANSITION_DURATION, |c| Time::from_seconds_f64(f64::from(read_f32(
                Some(c), "default_audio_transition_duration_seconds",
                DEFAULT_AUDIO_TRANSITION_DURATION.as_secs_f64() as f32,
                MIN_AUDIO_TRANSITION_DURATION.as_secs_f64() as f32,
                MAX_AUDIO_TRANSITION_DURATION.as_secs_f64() as f32,
            ))))
            => "default_audio_transition_duration_seconds", |v| v.as_secs_f64().to_string(),
            set_default_audio_transition_duration(duration: Time) => Some(duration.clamp(MIN_AUDIO_TRANSITION_DURATION, MAX_AUDIO_TRANSITION_DURATION));
        pub(crate) default_text_font_family: FontFamily,
            |conn| read_parsed(conn, KEY_DEFAULT_TEXT_FONT_FAMILY, FontFamily::GoogleFonts { name: DEFAULT_TEXT_FONT_FAMILY.to_string() }, encode_font_family, decode_font_family)
            => KEY_DEFAULT_TEXT_FONT_FAMILY, |v| encode_font_family(v),
            set_default_text_font_family(family: FontFamily) => (!family.name().trim().is_empty()).then_some(family);
        pub(crate) gpu_host_memory_gib: Fraction,
            |conn| {
                let max = physical_system_memory_gib();
                read_parsed(conn, "gpu_host_memory_gib", Fraction::from(0_u8), ToString::to_string, |s| {
                    Fraction::from_str(s).ok().filter(|&v| v.clamp(Fraction::from(0_u8), max) == v)
                })
            }
            => "gpu_host_memory_gib", |v| v.to_string(),
            set_gpu_host_memory_gib(size_gib: Fraction) => Some(size_gib.clamp(Fraction::from(0_u8), physical_system_memory_gib()));
        pub(crate) blender_binary: Option<PathBuf>,
            |conn| {
                let default = if cfg!(target_os = "macos") { "/Applications/Blender.app/Contents/MacOS/Blender" } else { "" };
                let path = read_str(conn, "blender_binary", default, |_| true);
                (!path.is_empty()).then(|| PathBuf::from(path))
            }
            => "blender_binary", |v| v.as_deref().map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
            set_blender_binary(binary: Option<&Path>) => Some(binary.map(Path::to_path_buf));
        pub(crate) chrome_binary: Option<PathBuf>,
            |conn| {
                if let Some(saved) = conn.and_then(|c| read_raw(c, "chrome_binary").ok().flatten()) {
                    (!saved.is_empty()).then(|| PathBuf::from(saved))
                } else {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        shrimply_browser::default_binary()
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        None
                    }
                }
            }
            => "chrome_binary", |v| v.as_deref().map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
            set_chrome_binary(binary: Option<&Path>) => Some(binary.map(Path::to_path_buf));
    }
}

impl SettingsSnapshot {
    pub fn snap_radius_px(&self) -> Option<u32> {
        (self.timeline_magnet == "true").then_some(self.timeline_snap_radius_px)
    }

    pub fn effective_google_ai_api_key(&self) -> Option<String> {
        let trimmed = self.google_ai_api_key.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(value) = std::env::var("GEMINI_API_KEY") {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
        None
    }

    pub fn google_ai_from_env(&self) -> bool {
        self.google_ai_api_key.trim().is_empty() && self.effective_google_ai_api_key().is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingPage {
    Appearance,
    Performance,
    Cache,
    Trust,
    Integrations,
    Servers,
}

impl SettingPage {
    pub const ALL: [Self; 4 + 2 * (!cfg!(target_arch = "wasm32")) as usize] = [
        Self::Appearance,
        Self::Performance,
        Self::Cache,
        #[cfg(not(target_arch = "wasm32"))]
        Self::Trust,
        #[cfg(not(target_arch = "wasm32"))]
        Self::Integrations,
        Self::Servers,
    ];

    const fn meta(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        Color,
        &'static [&'static str],
    ) {
        match self {
            Self::Appearance => (
                "appearance",
                "Appearance",
                "appearance-symbolic",
                Color::ACCENT_PURPLE,
                &["General", "Captions", "Text", "Preview", "Timeline"],
            ),
            Self::Performance => (
                "performance",
                "Performance",
                "speedometer-symbolic",
                Color::ACCENT_ORANGE,
                &["Acceleration Device", "Decoding", "Memory"],
            ),
            Self::Cache => (
                "cache",
                "Cache",
                "folder-download-symbolic",
                Color::ACCENT_TEAL,
                &[],
            ),
            Self::Trust => (
                "trust",
                "Trust",
                "security-high-symbolic",
                Color::ACCENT_GREEN,
                &["Trusted sources"],
            ),
            Self::Integrations => (
                "integrations",
                "Integrations",
                "application-x-executable-symbolic",
                Color::ACCENT_PURPLE,
                &["Command Line", "Blender", "Browser", "yt-dlp", "Google AI"],
            ),
            Self::Servers => (
                "servers",
                "Servers",
                "network-server-symbolic",
                Color::ACCENT_BLUE,
                &["Project Servers", "Inference Servers"],
            ),
        }
    }

    pub fn id(self) -> &'static str {
        self.meta().0
    }
    pub fn title(self) -> &'static str {
        self.meta().1
    }
    pub fn icon(self) -> &'static str {
        self.meta().2
    }
    pub fn color(self) -> Color {
        self.meta().3
    }
    pub(crate) fn groups(self) -> &'static [&'static str] {
        self.meta().4
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SettingPresentation {
    pub label: &'static str,
    pub subtitle: &'static str,
    pub group: &'static str,
    pub choices: &'static [&'static str],
    pub category: SettingPage,
    pub in_settings: bool,
    pub available: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntegerRange {
    pub minimum: i64,
    pub maximum: i64,
    pub step: i64,
    pub scale: i64,
}

impl IntegerRange {
    const fn unit(minimum: i64, maximum: i64) -> Self {
        Self {
            minimum,
            maximum,
            step: 1,
            scale: 1,
        }
    }
    const fn scaled(minimum: i64, maximum: i64, scale: i64) -> Self {
        Self {
            minimum,
            maximum,
            step: 1,
            scale,
        }
    }
}

macro_rules! define_setting_ids {
    ($( $variant:ident => ($key:literal, $page:ident, $group:literal, $label:literal, $subtitle:literal, [$($choice:literal),*]) ),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum SettingId { $( $variant, )* }

        impl SettingId {
            pub(crate) const ALL: &'static [Self] = &[ $( Self::$variant, )* ];

            pub fn key(self) -> &'static str {
                match self { $( Self::$variant => $key, )* }
            }

            pub fn presentation(self) -> SettingPresentation {
                let (category, group, label, subtitle, choices): (
                    SettingPage, &'static str, &'static str, &'static str, &'static [&'static str],
                ) = match self {
                    $( Self::$variant => (SettingPage::$page, $group, $label, $subtitle, &[$($choice),*]), )*
                };
                SettingPresentation {
                    label,
                    subtitle,
                    group,
                    choices,
                    category,
                    in_settings: match self {
                        Self::PreviewControlsVisible => false,
                        Self::PreviewVideoRecording => !cfg!(target_arch = "wasm32"),
                        Self::WebGpuPower => cfg!(target_arch = "wasm32"),
                        Self::YtDlpBinary => !cfg!(any(target_arch = "wasm32", target_os = "android")),
                        _ => true,
                    },
                    #[cfg(not(target_arch = "wasm32"))]
                    available: self != Self::WebGpuPower
                        && (self != Self::YtDlpBinary || !cfg!(target_os = "android"))
                        && (self != Self::BlenderBinary || shrimply_blender::SUPPORTED)
                        && (self != Self::ChromeBinary || shrimply_browser::SUPPORTED),
                    #[cfg(target_arch = "wasm32")]
                    available: !matches!(self, Self::BlenderBinary | Self::ChromeBinary | Self::YtDlpBinary),
                }
            }
        }
    };
}

define_setting_ids! {
    Language => ("language", Appearance, "General", "Language", "", []),
    CaptionFontSize => ("caption-font-size", Appearance, "Captions", "Font Size", "", []),
    CaptionBackgroundColor => ("caption-background-color", Appearance, "Captions", "Background Color", "", []),
    DefaultTextFontFamily => ("default-text-font-family", Appearance, "Text", "Default Text Font", "", []),
    DefaultVisualDuration => ("default-visual-duration", Appearance, "Timeline", "Default Visual Duration", "", []),
    TimelineSnapRadius => ("timeline-snap-radius", Appearance, "Timeline", "Snap Attraction Radius", "Distance in pixels for timeline, beat, and preview snapping", []),
    TimelineSelectionFollowsPlayhead => ("timeline-selection-follows-playhead", Appearance, "Timeline", "Selection Follows Playhead", "Automatically select clips under the playhead when scrubbing or stepping", []),
    TimelineScrubStopsPlayback => ("timeline-scrub-stops-playback", Appearance, "Timeline", "Stop Playback on Scrub", "Pause playback when dragging the playhead", []),
    TimelinePlayheadFollow => ("timeline-playhead-follow", Appearance, "Timeline", "Playhead Auto-Scroll", "How the timeline follows the playhead during playback", ["Edge", "Page", "Center", "Off"]),
    TimelineWheelDirection => ("timeline-wheel-direction", Appearance, "Timeline", "Mouse Wheel Direction", "Also applies to trackpads reported as mice", ["Normal", "Reversed"]),
    TimelineWheelAxis => ("timeline-wheel-axis", Appearance, "Timeline", "Mouse Wheel Axis", "Hold Shift to switch axes", ["Horizontal", "Vertical"]),
    TimelineTrackpadDirection => ("timeline-trackpad-direction", Appearance, "Timeline", "Trackpad Direction", "Normal follows the system scroll direction", ["Normal", "Reversed"]),
    TimelineTrackpadAxes => ("timeline-trackpad-axes", Appearance, "Timeline", "Trackpad Axes", "Swap horizontal and vertical swipes", ["Native", "Swapped"]),
    TimelineScrollSpeed => ("timeline-scroll-speed", Appearance, "Timeline", "Horizontal Scroll Speed (%)", "Scale horizontal wheel scrolling speed on the timeline", []),
    DefaultAudioTransitionDuration => ("default-audio-transition-duration", Appearance, "Timeline", "Default Audio Crossfade (s)", "Duration in seconds used when applying default audio crossfades", []),
    PreviewZoomPan => ("preview-zoom-pan", Appearance, "Preview", "Preview zoom and pan", "Scroll to zoom; middle-drag to pan; middle-click to fit.", []),
    PreviewControlsVisible => ("preview-controls-visible", Appearance, "Preview", "Show Preview Controls", "", []),
    TextSelectionColor => ("text-selection-color", Appearance, "Preview", "Text Selection Color", "", []),
    PreviewPadding => ("preview-padding", Appearance, "Preview", "Padding", "Space around the video frame in pixels", []),
    PreviewShadowSize => ("preview-shadow-size", Appearance, "Preview", "Shadow Size", "Drop shadow extent around the video frame in pixels", []),
    PreviewUpsampleMethod => ("preview-upsample-method", Appearance, "Preview", "Preview Upsample Method", "Filter used when the preview is larger than the video", ["Nearest", "Bilinear"]),
    PreviewDownsampleMethod => ("preview-downsample-method", Appearance, "Preview", "Preview Downsample Method", "Filter used when the preview is smaller than the video", ["Nearest", "Bilinear", "Trilinear"]),
    PreviewVideoRecording => ("preview-video-recording", Appearance, "Preview", "Show Video Recording in Preview", "Composite active video recordings into the preview while recording", []),
    WebGpuPower => ("webgpu-power", Performance, "Acceleration Device", "GPU preference", "Reload to apply. The browser chooses the device.", ["High performance", "Browser default", "Low power"]),
    TemporalDecoderPoolSize => ("temporal-decoder-pool-size", Performance, "Decoding", "Temporal Decoder Pool Size", "Maximum number of active video decoder sessions", []),
    GpuHostMemory => ("gpu-host-memory", Performance, "Memory", "GPU Memory Budget", "Maximum memory for GPU buffers and caches in GiB (0 uses automatic GPU limits)", []),
    BlenderBinary => ("blender-binary", Integrations, "Blender", "Blender Binary", "", []),
    YtDlpBinary => ("yt-dlp-binary", Integrations, "yt-dlp", "yt-dlp Binary", "Leave blank to use yt-dlp on PATH.", []),
    ChromeBinary => ("browser-binary", Integrations, "Browser", "Browser Binary", "", []),
}

impl SettingId {
    pub(crate) fn integer_range(self) -> Option<IntegerRange> {
        let s = panko_core::fraction_scaled_integer;
        Some(match self {
            Self::CaptionFontSize => {
                IntegerRange::unit(MIN_CAPTION_FONT_SIZE as i64, MAX_CAPTION_FONT_SIZE as i64)
            }
            Self::DefaultVisualDuration => IntegerRange::scaled(
                s(MIN_VISUAL_DURATION.seconds, VISUAL_DURATION_SCALE),
                s(MAX_VISUAL_DURATION.seconds, VISUAL_DURATION_SCALE),
                VISUAL_DURATION_SCALE,
            ),
            Self::TimelineSnapRadius => IntegerRange::unit(
                i64::from(MIN_TIMELINE_SNAP_RADIUS_PX),
                i64::from(MAX_TIMELINE_SNAP_RADIUS_PX),
            ),
            Self::TimelineScrollSpeed => IntegerRange::unit(
                i64::from(MIN_TIMELINE_SCROLL_SPEED_PCT),
                i64::from(MAX_TIMELINE_SCROLL_SPEED_PCT),
            ),
            Self::Language => IntegerRange::unit(0, LANGUAGES.len() as i64 - 1),
            Self::TimelineWheelAxis => IntegerRange::unit(0, WheelAxis::ALL.len() as i64 - 1),
            Self::TimelineWheelDirection | Self::TimelineTrackpadDirection => {
                IntegerRange::unit(0, ScrollDirection::ALL.len() as i64 - 1)
            }
            Self::TimelineTrackpadAxes => IntegerRange::unit(0, TrackpadAxes::ALL.len() as i64 - 1),
            Self::TimelinePlayheadFollow => {
                IntegerRange::unit(0, PlayheadFollowMode::ALL.len() as i64 - 1)
            }
            Self::DefaultAudioTransitionDuration => IntegerRange::scaled(
                s(
                    MIN_AUDIO_TRANSITION_DURATION.seconds,
                    AUDIO_TRANSITION_DURATION_SCALE,
                ),
                s(
                    MAX_AUDIO_TRANSITION_DURATION.seconds,
                    AUDIO_TRANSITION_DURATION_SCALE,
                ),
                AUDIO_TRANSITION_DURATION_SCALE,
            ),
            Self::PreviewPadding => IntegerRange::unit(0, i64::from(MAX_PREVIEW_PADDING_PX)),
            Self::PreviewShadowSize => IntegerRange::unit(0, i64::from(MAX_PREVIEW_SHADOW_SIZE_PX)),
            Self::PreviewUpsampleMethod => {
                IntegerRange::unit(0, PreviewUpsampleMethod::ALL.len() as i64 - 1)
            }
            Self::PreviewDownsampleMethod => {
                IntegerRange::unit(0, PreviewDownsampleMethod::ALL.len() as i64 - 1)
            }
            Self::WebGpuPower => IntegerRange::unit(0, 2),
            Self::TemporalDecoderPoolSize => IntegerRange::unit(
                i64::from(MIN_TEMPORAL_DECODER_POOL_SIZE),
                i64::from(MAX_TEMPORAL_DECODER_POOL_SIZE),
            ),
            Self::GpuHostMemory => IntegerRange::scaled(
                0,
                s(physical_system_memory_gib(), GPU_MEMORY_SCALE),
                GPU_MEMORY_SCALE,
            ),
            _ => return None,
        })
    }
}

pub type SharedSettings = Rc<RefCell<SettingsStore>>;
type SettingsListener = Rc<dyn Fn(&SettingsSnapshot)>;

struct SettingsListenerEntry {
    owner: Option<std::rc::Weak<dyn std::any::Any>>,
    listener: SettingsListener,
}

impl SettingsListenerEntry {
    fn alive(&self) -> bool {
        self.owner
            .as_ref()
            .is_none_or(|owner| owner.strong_count() != 0)
    }
}

pub struct SettingsStore {
    snapshot: SettingsSnapshot,
    conn: Option<Connection>,
    revision: u64,
    #[cfg(not(target_arch = "wasm32"))]
    raw_rows: Option<Vec<(String, String)>>,
    listeners: Vec<SettingsListenerEntry>,
}

impl SettingsStore {
    fn new_with_conn(conn: Option<Connection>) -> Self {
        let snapshot = SettingsSnapshot::load(conn.as_ref());
        #[cfg(not(target_arch = "wasm32"))]
        let raw_rows = conn.as_ref().and_then(|c| read_all_raw(c).ok());
        Self {
            snapshot,
            conn,
            revision: 0,
            #[cfg(not(target_arch = "wasm32"))]
            raw_rows,
            listeners: Vec::new(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn open_db() -> Option<Connection> {
    open_db_at(&settings_db_path())
        .inspect_err(|error| tracing::warn!("{error}"))
        .ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn open_db_at(path: &Path) -> Result<Connection, String> {
    db::run(async {
        let conn = db::open(path)
            .await
            .map_err(|e| format!("Could not open settings DB at {}: {e}", path.display()))?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS key_values (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
            (),
        )
        .await
        .map_err(|e| format!("Could not initialize settings DB: {e}"))?;
        // The old key stored Geomini even when no font had been chosen.
        if let Err(error) = conn
            .execute(
                "INSERT OR IGNORE INTO key_values (key, value)
                 SELECT ?1, value FROM key_values WHERE key = ?2 AND value != ?3",
                params![
                    KEY_DEFAULT_TEXT_FONT_FAMILY,
                    "default_text_font_family",
                    "google_fonts\tGeomini"
                ],
            )
            .await
        {
            tracing::warn!("Could not migrate the default text font setting: {error}");
        }
        Ok(conn)
    })
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[test]
fn settings_database_reopens_with_saved_values() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("settings.sqlite");
    let conn = open_db_at(&path)?;
    write_string(&conn, KEY_PREVIEW_IMAGE_FOLDER, "previews")?;
    drop(conn);

    let reopened = open_db_at(&path)?;
    assert_eq!(
        read_raw(&reopened, KEY_PREVIEW_IMAGE_FOLDER)?.as_deref(),
        Some("previews")
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_with_defaults() -> SharedSettings {
    Rc::new(RefCell::new(SettingsStore::new_with_conn(open_db())))
}

#[cfg(target_arch = "wasm32")]
pub fn open_with_defaults() -> SharedSettings {
    thread_local! {
        static STORE: SharedSettings = {
            let storage = web_sys::window().and_then(|window| window.local_storage().ok().flatten());
            Rc::new(RefCell::new(SettingsStore::new_with_conn(storage)))
        };
    }
    STORE.with(Clone::clone)
}

pub fn snapshot(store: &SharedSettings) -> SettingsSnapshot {
    store.borrow().snapshot.clone()
}

pub fn revision(store: &SharedSettings) -> u64 {
    store.borrow().revision
}

pub fn refresh(store: &SharedSettings) -> bool {
    let mut state = store.borrow_mut();
    if !sync_from_db(&mut state) {
        return false;
    }
    notify_listeners(state);
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn read_all_raw(conn: &Connection) -> Result<Vec<(String, String)>, String> {
    db::run(db::query_all(
        conn,
        "SELECT key, CAST(value AS TEXT) FROM key_values ORDER BY key",
        (),
        |row| {
            let key = row.get::<String>(0).map_err(|e| e.to_string())?;
            let value = row.get::<String>(1).map_err(|e| e.to_string())?;
            Ok((key, value))
        },
    ))
}

fn ensure_conn(state: &mut SettingsStore) {
    #[cfg(not(target_arch = "wasm32"))]
    if state.conn.is_none() {
        state.conn = open_db();
        state.raw_rows = None;
    }
    #[cfg(target_arch = "wasm32")]
    let _ = state;
}

fn record_raw_row(state: &mut SettingsStore, key: &str, value: String) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(rows) = &mut state.raw_rows {
        match rows.binary_search_by(|(k, _)| k.as_str().cmp(key)) {
            Ok(index) => rows[index].1 = value,
            Err(index) => rows.insert(index, (key.to_owned(), value)),
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (state, key, value);
}

fn sync_from_db(state: &mut SettingsStore) -> bool {
    ensure_conn(state);
    let Some(conn) = state.conn.as_ref() else {
        return false;
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Ok(rows) = read_all_raw(conn) else {
            return false;
        };
        if state.raw_rows.as_ref() == Some(&rows) {
            return false;
        }
        let next = SettingsSnapshot::load(Some(conn));
        state.raw_rows = read_all_raw(conn).ok().or(Some(rows));
        if next != state.snapshot {
            state.snapshot = next;
            return true;
        }
        false
    }
    #[cfg(target_arch = "wasm32")]
    {
        let next = SettingsSnapshot::load(Some(conn));
        if next != state.snapshot {
            state.snapshot = next;
            return true;
        }
        false
    }
}

pub fn connect(store: &SharedSettings, listener: impl Fn(SettingsSnapshot) + 'static) {
    store.borrow_mut().listeners.push(SettingsListenerEntry {
        owner: None,
        listener: Rc::new(move |snapshot| listener(snapshot.clone())),
    });
}

/// Listen for the lifetime of a mounted owner without retaining it or copying the snapshot.
pub fn connect_weak<T: 'static>(
    store: &SharedSettings,
    owner: &Rc<T>,
    listener: impl Fn(&T, &SettingsSnapshot) + 'static,
) {
    let weak = Rc::downgrade(owner);
    let mut store = store.borrow_mut();
    store.listeners.retain(SettingsListenerEntry::alive);
    store.listeners.push(SettingsListenerEntry {
        owner: Some(weak.clone()),
        listener: Rc::new(move |snapshot| {
            if let Some(owner) = weak.upgrade() {
                listener(&owner, snapshot);
            }
        }),
    });
}

fn update_pref<T: PartialEq>(
    store: &SharedSettings,
    key: &str,
    next: T,
    field: impl Fn(&mut SettingsSnapshot) -> &mut T,
    encode: impl FnOnce(&T) -> String,
) {
    let mut state = store.borrow_mut();
    let synced = sync_from_db(&mut state);
    if *field(&mut state.snapshot) == next {
        if synced {
            notify_listeners(state);
        }
        return;
    }
    let encoded = encode(&next);
    if let Some(conn) = &state.conn
        && let Err(error) = write_string(conn, key, &encoded)
    {
        tracing::warn!(key, %error, "Could not write setting");
        if synced {
            notify_listeners(state);
        }
        return;
    }
    record_raw_row(&mut state, key, encoded);
    *field(&mut state.snapshot) = next;
    notify_listeners(state);
}

pub fn preview_downsample_method(store: &SharedSettings) -> PreviewDownsampleMethod {
    store.borrow().snapshot.preview_downsample_method
}

pub fn nori_appearance(store: &SharedSettings, setting: NoriAppearance) -> Option<String> {
    let value = read_string_or_default(store.borrow().conn.as_ref()?, setting.key(), "", |_| true);
    (!value.is_empty()).then_some(value)
}

pub fn set_nori_appearance(
    store: &SharedSettings,
    setting: NoriAppearance,
    value: &str,
) -> Result<(), String> {
    let mut state = store.borrow_mut();
    ensure_conn(&mut state);
    let wrote = if let Some(conn) = &state.conn {
        write_string(conn, setting.key(), value).map_err(|e| e.to_string())?;
        true
    } else {
        false
    };
    if wrote {
        record_raw_row(&mut state, setting.key(), value.to_owned());
    }
    Ok(())
}

fn unique_server_urls<'a>(urls: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out = Vec::new();
    for url in urls.into_iter().map(str::trim).filter(|u| !u.is_empty()) {
        if !out.iter().any(|saved| saved == url) {
            out.push(url.to_owned());
        }
    }
    out
}

fn read_urls(conn: Option<&Connection>, key: &str, default: &str) -> Vec<String> {
    conn.map_or_else(Vec::new, |c| {
        unique_server_urls(read_string_or_default(c, key, default, |_| true).lines())
    })
}

pub(crate) fn update_server_urls(
    store: &SharedSettings,
    key: &str,
    field: fn(&mut SettingsSnapshot) -> &mut Vec<String>,
    previous: Option<&str>,
    value: Option<String>,
) -> Result<(), String> {
    let mut state = store.borrow_mut();
    let synced = sync_from_db(&mut state);
    let mut urls = field(&mut state.snapshot).clone();
    let mut index = urls.len();
    if let Some(previous) = previous {
        let Some(pos) = urls.iter().position(|url| url == previous) else {
            if synced {
                notify_listeners(state);
            }
            return Err("Server selection is no longer available".into());
        };
        index = pos;
        urls.remove(index);
    }
    if let Some(url) = value
        && !urls.contains(&url)
    {
        urls.insert(index, url);
    }
    if *field(&mut state.snapshot) == urls {
        if synced {
            notify_listeners(state);
        }
        return Ok(());
    }
    let encoded = urls.join("\n");
    if let Some(conn) = &state.conn {
        write_string(conn, key, &encoded).map_err(|e| e.to_string())?;
    }
    record_raw_row(&mut state, key, encoded);
    *field(&mut state.snapshot) = urls;
    notify_listeners(state);
    Ok(())
}

pub fn update_project_server(
    store: &SharedSettings,
    previous: Option<&str>,
    value: Option<&str>,
) -> Result<(), String> {
    let value = value.map(normalize_project_server_url).transpose()?;
    update_server_urls(
        store,
        KEY_PROJECT_SERVER_URLS,
        |s| &mut s.project_server_urls,
        previous,
        value,
    )
}

fn validate_http_url(value: &str) -> Result<String, &'static str> {
    let value = value.trim().trim_end_matches('/');
    let rest = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
        .ok_or("Use an http:// or https:// server URL")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() {
        return Err("Server URL must include a host");
    }
    if host.starts_with(':') || value.chars().any(char::is_whitespace) {
        return Err("Enter a valid server URL");
    }
    Ok(value.to_string())
}

fn split_authority(rest: &str) -> (&str, &str) {
    match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    }
}

fn split_host_port(authority: &str) -> Result<(&str, Option<u16>), &'static str> {
    let parse_port = |port_str: &str| {
        port_str
            .parse::<u16>()
            .ok()
            .filter(|&p| p != 0)
            .ok_or("Enter a valid server URL")
    };
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').ok_or("Enter a valid server URL")?;
        if host.is_empty() {
            return Err("Server URL must include a host");
        }
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("Enter a valid server URL");
        }
        let bracketed = &authority[..host.len() + 2];
        if tail.is_empty() {
            return Ok((bracketed, None));
        }
        let port_str = tail.strip_prefix(':').ok_or("Enter a valid server URL")?;
        return Ok((bracketed, Some(parse_port(port_str)?)));
    }
    if let Some((host, port_str)) = authority.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return Err("Enter a valid server URL");
        }
        return Ok((host, Some(parse_port(port_str)?)));
    }
    if authority.contains(['[', ']']) {
        return Err("Enter a valid server URL");
    }
    Ok((authority, None))
}

pub fn normalize_project_server_url(value: &str) -> Result<String, &'static str> {
    let url = validate_http_url(value)?;
    if url.contains(['@', '?', '#']) {
        return Err("Enter a project server base URL without credentials, query, or fragment");
    }
    Ok(url)
}

pub(crate) fn normalize_server_url(value: &str) -> Result<String, &'static str> {
    let value = value.trim().trim_end_matches('/');
    if value.is_empty() {
        return Err("Server URL must include a host");
    }
    if value.chars().any(char::is_whitespace) {
        return Err("Enter a valid server URL");
    }
    if value.contains("://") {
        let url = validate_http_url(value)?;
        let (http, rest) = match url.strip_prefix("http://") {
            Some(rest) => (true, rest),
            None => (false, url.strip_prefix("https://").unwrap_or_default()),
        };
        let (authority, suffix) = split_authority(rest);
        if !authority.contains('@') {
            let (_, port) = split_host_port(authority)?;
            if http && port.is_none() && suffix.is_empty() {
                return Ok(format!("http://{authority}:{DEFAULT_COMPUTE_SERVER_PORT}"));
            }
        }
        return Ok(url);
    }
    if let Ok(std::net::IpAddr::V6(ip)) = value.parse::<std::net::IpAddr>() {
        return Ok(format!("http://[{ip}]:{DEFAULT_COMPUTE_SERVER_PORT}"));
    }
    let (authority, suffix) = split_authority(value);
    if authority.is_empty() {
        return Err("Server URL must include a host");
    }
    if authority.contains(['\\', '@']) {
        return Err("Enter a valid server URL");
    }
    let (host, port) = split_host_port(authority)?;
    let port = port.unwrap_or(DEFAULT_COMPUTE_SERVER_PORT);
    validate_http_url(&format!("http://{host}:{port}{suffix}"))
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub(crate) fn validate_blender_binary(path: &Path) -> Result<PathBuf, String> {
    let path = shrimply_blender::canonical_binary(path)?;
    shrimply_blender::probe(&path)?;
    Ok(path)
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub(crate) fn apply_blender_binary(store: &SharedSettings, path: Option<PathBuf>) {
    set_blender_binary(store, path.as_deref());
    shrimply_blender::set_binary(snapshot(store).blender_binary);
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub(crate) fn validate_chrome_binary(path: &Path) -> Result<PathBuf, String> {
    let path = shrimply_browser::canonical_binary(path)?;
    shrimply_browser::probe(&path)?;
    Ok(path)
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub(crate) fn apply_chrome_binary(store: &SharedSettings, path: Option<PathBuf>) {
    set_chrome_binary(store, path.as_deref());
    shrimply_browser::set_binary(snapshot(store).chrome_binary);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn preview_image_folder(store: &SharedSettings) -> Option<PathBuf> {
    read_raw(store.borrow().conn.as_ref()?, KEY_PREVIEW_IMAGE_FOLDER)
        .ok()
        .flatten()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
}

pub fn set_preview_image_folder(store: &SharedSettings, path: &Path) {
    let mut state = store.borrow_mut();
    ensure_conn(&mut state);
    let encoded = path.to_string_lossy().into_owned();
    let wrote = if let Some(conn) = &state.conn {
        if let Err(error) = write_string(conn, KEY_PREVIEW_IMAGE_FOLDER, &encoded) {
            tracing::warn!("Could not write preview image folder setting: {error}");
            false
        } else {
            true
        }
    } else {
        false
    };
    if wrote {
        record_raw_row(&mut state, KEY_PREVIEW_IMAGE_FOLDER, encoded);
    }
}

fn notify_listeners(mut state: std::cell::RefMut<'_, SettingsStore>) {
    state.revision = state.revision.wrapping_add(1);
    state.listeners.retain(SettingsListenerEntry::alive);
    let snapshot = state.snapshot.clone();
    let listeners: Vec<_> = state.listeners.iter().map(|e| e.listener.clone()).collect();
    drop(state);
    for listener in listeners {
        listener(&snapshot);
    }
}

fn bool_str(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn encode_font_family(family: &FontFamily) -> String {
    match family {
        FontFamily::Local { name } => format!("local\t{name}"),
        FontFamily::GoogleFonts { name } => format!("google_fonts\t{name}"),
    }
}

fn decode_font_family(value: &str) -> Option<FontFamily> {
    let (source, name) = value.split_once('\t')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    match source {
        "local" => Some(FontFamily::Local {
            name: name.to_string(),
        }),
        "google_fonts" => Some(FontFamily::GoogleFonts {
            name: name.to_string(),
        }),
        _ => None,
    }
}

fn read_parsed<T>(
    conn: Option<&Connection>,
    key: &str,
    default: T,
    encode: impl FnOnce(&T) -> String,
    parse: impl Fn(&str) -> Option<T>,
) -> T {
    let Some(conn) = conn else { return default };
    let default_str = encode(&default);
    let raw = read_string_or_default(conn, key, &default_str, |v| parse(v).is_some());
    parse(&raw).unwrap_or(default)
}

fn read_str(
    conn: Option<&Connection>,
    key: &str,
    default: &str,
    valid: impl Fn(&str) -> bool,
) -> String {
    conn.map_or_else(
        || default.to_owned(),
        |c| read_string_or_default(c, key, default, valid),
    )
}

fn read_bool(conn: Option<&Connection>, key: &str, default: bool) -> bool {
    read_parsed(
        conn,
        key,
        default,
        |&v| bool_str(v).to_owned(),
        |s| match s {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
    )
}

fn read_f32(conn: Option<&Connection>, key: &str, default: f32, min: f32, max: f32) -> f32 {
    read_parsed(conn, key, default, ToString::to_string, |s| {
        s.parse::<f32>().ok().filter(|v| (min..=max).contains(v))
    })
}

fn read_u32(conn: Option<&Connection>, key: &str, default: u32, min: u32, max: u32) -> u32 {
    read_parsed(conn, key, default, ToString::to_string, |s| {
        parse_u32(s).filter(|v| (min..=max).contains(v))
    })
}

fn read_color(conn: Option<&Connection>, key: &str, default: Color<u8>) -> Color<u8> {
    read_parsed(
        conn,
        key,
        default,
        |c| c.to_rgba_u32().to_string(),
        |s| parse_u32(s).map(Color::from),
    )
}

pub fn physical_system_memory_gib() -> Fraction {
    #[cfg(unix)]
    let bytes = {
        let pages = u64::try_from(unsafe { libc::sysconf(libc::_SC_PHYS_PAGES) })
            .expect("detect physical system RAM: sysconf(_SC_PHYS_PAGES) failed");
        let page_bytes = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) })
            .expect("detect physical system RAM: sysconf(_SC_PAGESIZE) failed");
        pages
            .checked_mul(page_bytes)
            .expect("detect physical system RAM: byte count overflowed")
    };
    #[cfg(windows)]
    let bytes = {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut memory = MEMORYSTATUSEX {
            dwLength: u32::try_from(std::mem::size_of::<MEMORYSTATUSEX>())
                .expect("memory status structure size fits u32"),
            ..Default::default()
        };
        unsafe { GlobalMemoryStatusEx(&mut memory) }.expect("detect physical system RAM");
        memory.ullTotalPhys
    };
    #[cfg(target_arch = "wasm32")]
    let bytes = u64::from(u32::MAX);
    Fraction::new_raw(bytes, GIB_BYTES)
}

fn parse_u32(value: &str) -> Option<u32> {
    value.parse().ok().or_else(|| {
        let v = value.parse::<f64>().ok()?;
        (v.is_finite() && v.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(&v))
            .then_some(v as u32)
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn read_raw_async(
    conn: &db::Connection,
    key: &str,
) -> Result<Option<String>, String> {
    db::query_optional(
        conn,
        "SELECT CAST(value AS TEXT) FROM key_values WHERE key = ?1",
        params![key],
    )
    .await
    .map_err(|e| e.to_string())?
    .map(|row| row.get::<String>(0).map_err(|e| e.to_string()))
    .transpose()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn write_string_async(
    conn: &db::Connection,
    key: &str,
    value: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO key_values (key, value) VALUES (?1, ?2)
        ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = CURRENT_TIMESTAMP",
        params![key, value],
    )
    .await
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn read_raw(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        conn.get_item(&format!("shrimply.{key}"))
            .map_err(|e| format!("{e:?}"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        db::run(read_raw_async(conn, key))
    }
}

fn read_string_or_default(
    conn: &Connection,
    key: &str,
    default: &str,
    valid: impl Fn(&str) -> bool,
) -> String {
    match read_raw(conn, key) {
        Ok(Some(value)) if valid(&value) => value,
        Err(error) => {
            tracing::warn!("Could not read setting {key}: {error}");
            default.to_string()
        }
        Ok(_) => {
            if let Err(error) = write_string(conn, key, default) {
                tracing::warn!("Could not write default setting {key}: {error}");
            }
            default.to_string()
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn write_string(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.set_item(&format!("shrimply.{key}"), value)
        .map_err(|e| format!("{e:?}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn write_string(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    db::run(write_string_async(conn, key, value))
}

fn record_mru_key(
    state: &mut SettingsStore,
    key: &str,
    entry: &str,
    max_len: usize,
    list: fn(&mut SettingsSnapshot) -> &mut Vec<String>,
) -> bool {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return false;
    }
    let items = list(&mut state.snapshot);
    if items.first().map(String::as_str) == Some(trimmed) {
        return false;
    }
    items.retain(|item| item != trimmed);
    items.insert(0, trimmed.to_owned());
    items.truncate(max_len);
    let encoded = items.join("\n");
    if let Some(conn) = &state.conn
        && let Err(error) = write_string(conn, key, &encoded)
    {
        tracing::warn!(key, %error, "Could not write MRU setting");
    } else {
        record_raw_row(state, key, encoded);
    }
    true
}

pub fn record_compute_usage(store: &SharedSettings, qualified_id: &str) {
    let item = qualified_id.trim();
    if item.is_empty() {
        return;
    }
    let server = shrimply_compute_client::provider_key(item);
    let mut state = store.borrow_mut();
    let synced = sync_from_db(&mut state);
    let mut changed = record_mru_key(
        &mut state,
        KEY_RECENT_COMPUTE_ITEMS,
        item,
        MAX_RECENT_COMPUTE_ITEMS,
        |s| &mut s.recent_compute_items,
    );
    if !server.is_empty() {
        changed |= record_mru_key(
            &mut state,
            KEY_RECENT_COMPUTE_SERVERS,
            server,
            MAX_RECENT_COMPUTE_SERVERS,
            |s| &mut s.recent_compute_servers,
        );
    }
    if changed || synced {
        notify_listeners(state);
    }
}
