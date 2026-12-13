use panko::Color;
use panko_core::{Fraction, Time};
#[cfg(not(target_arch = "wasm32"))]
use rusqlite::{Connection, OptionalExtension, params};
use shrimply_project_document::project::DEFAULT_TEXT_FONT_FAMILY;
pub use shrimply_project_document::project::FontFamily;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_recent_projects::settings_db_path;
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
#[cfg(target_arch = "wasm32")]
use web_sys::Storage as Connection;

#[cfg(not(target_arch = "wasm32"))]
pub mod cli;
mod editor_layout;
pub mod remote;
pub mod shortcuts;
mod ui;
pub use editor_layout::{EditorLayout, update_editor_layout};
pub use ui::*;

const KEY_DEFAULT_TEXT_FONT_FAMILY: &str = "text_font_family";
const KEY_COMPUTE_SERVER_URLS: &str = "compute_server_urls";
const KEY_PROJECT_SERVER_URLS: &str = "project_server_urls";
const KEY_PREVIEW_IMAGE_FOLDER: &str = "preview_image_folder";
const KEY_ACCELERATION_DEVICE: &str = "acceleration_device";

const DEFAULT_COMPUTE_SERVER_URL: &str = "http://127.0.0.1:8787";
const MIN_CAPTION_FONT_SIZE: f32 = 8.0;
const MAX_CAPTION_FONT_SIZE: f32 = 240.0;
const MIN_TIMELINE_SNAP_RADIUS_PX: u32 = 1;
const MAX_TIMELINE_SNAP_RADIUS_PX: u32 = 50;
const MAX_PREVIEW_PADDING_PX: u32 = 200;
const MAX_PREVIEW_SHADOW_SIZE_PX: u32 = 200;
const MIN_TEMPORAL_DECODER_POOL_SIZE: u32 = 1;
const MAX_TEMPORAL_DECODER_POOL_SIZE: u32 = 256;
const GIB_BYTES: u64 = 1024 * 1024 * 1024;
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
            const fn key(self) -> &'static str {
                match self { $(Self::$variant => $key,)+ }
            }
            fn from_key(value: &str) -> Option<Self> {
                match value { $($key => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

string_enum!(PreviewUpsampleMethod { Nearest => "nearest", Bilinear => "bilinear" });
string_enum!(PreviewDownsampleMethod { Nearest => "nearest", Bilinear => "bilinear", Trilinear => "trilinear" });

macro_rules! define_preferences {
    (
        bools { $($b_field:ident => $b_key:literal = $b_def:expr, $b_set:ident;)* }
        u32s { $($u_field:ident => $u_key:literal = $u_def:expr, $u_min:expr => $u_max:expr, $u_set:ident;)* }
        colors { $($c_field:ident => $c_key:literal = $c_def:expr, $c_set:ident;)* }
        bool_strings { $($bs_field:ident => $bs_key:literal = $bs_def:literal, $bs_set:ident;)* }
        strings { $($s_field:ident => $s_key:literal = $s_def:expr, $s_set:ident;)* }
        custom {
            $(
                $field:ident : $ty:ty, |$conn:ident| $load:expr
                $(=> $key:expr, |$enc:ident| $encode:expr, $setter:ident($arg:ident: $arg_ty:ty) => $norm:expr)?;
            )*
        }
    ) => {
        #[derive(Clone)]
        pub struct PreferencesSnapshot {
            pub shortcuts: shortcuts::Keymap,
            pub editor_layout: EditorLayout,
            pub compute_server_urls: Vec<String>,
            pub project_server_urls: Vec<String>,
            $( pub $b_field: bool, )*
            $( pub $u_field: u32, )*
            $( pub $c_field: Color<u8>, )*
            $( pub $bs_field: String, )*
            $( pub $s_field: String, )*
            $( pub $field: $ty, )*
        }

        impl PreferencesSnapshot {
            fn load(conn: Option<&Connection>) -> Self {
                let mut snapshot = Self {
                    shortcuts: shortcuts::Keymap::load(conn),
                    editor_layout: editor_layout::load(conn),
                    compute_server_urls: Vec::new(),
                    project_server_urls: Vec::new(),
                    $( $b_field: read_bool(conn, $b_key, $b_def), )*
                    $( $u_field: read_u32(conn, $u_key, $u_def, $u_min, $u_max), )*
                    $( $c_field: read_color(conn, $c_key, $c_def), )*
                    $( $bs_field: read_str(conn, $bs_key, $bs_def, |v| matches!(v, "true" | "false")), )*
                    $( $s_field: read_str(conn, $s_key, $s_def, |_| true), )*
                    $( $field: { let $conn = conn; $load }, )*
                };
                snapshot.compute_server_urls =
                    read_urls(conn, KEY_COMPUTE_SERVER_URLS, &snapshot.compute_server_url);
                snapshot.project_server_urls = read_urls(conn, KEY_PROJECT_SERVER_URLS, "");
                if snapshot.compute_server_urls.is_empty() {
                    snapshot.compute_server_urls.push(
                        if snapshot.compute_server_url.is_empty() {
                            DEFAULT_COMPUTE_SERVER_URL.to_string()
                        } else {
                            snapshot.compute_server_url.clone()
                        },
                    );
                }
                if !snapshot.compute_server_urls.contains(&snapshot.compute_server_url) {
                    snapshot.compute_server_url.clone_from(&snapshot.compute_server_urls[0]);
                }
                snapshot
            }
        }

        $(
            pub fn $b_set(store: &SharedPreferences, value: bool) {
                update_pref(store, $b_key, value, |s| &mut s.$b_field, |&v| bool_str(v).to_owned());
            }
        )*
        $(
            pub fn $u_set(store: &SharedPreferences, value: u32) {
                let next = value.clamp($u_min, $u_max);
                update_pref(store, $u_key, next, |s| &mut s.$u_field, ToString::to_string);
            }
        )*
        $(
            pub fn $c_set(store: &SharedPreferences, color: Color<u8>) {
                update_pref(store, $c_key, color, |s| &mut s.$c_field, |c| c.to_rgba_u32().to_string());
            }
        )*
        $(
            pub fn $bs_set(store: &SharedPreferences, enabled: bool) {
                update_pref(store, $bs_key, bool_str(enabled).to_owned(), |s| &mut s.$bs_field, Clone::clone);
            }
        )*
        $(
            pub fn $s_set(store: &SharedPreferences, value: &str) {
                update_pref(store, $s_key, value.to_owned(), |s| &mut s.$s_field, Clone::clone);
            }
        )*
        $(
            $(
                pub fn $setter(store: &SharedPreferences, $arg: $arg_ty) {
                    if let Some(next) = $norm {
                        update_pref(store, $key, next, |s| &mut s.$field, |$enc| $encode);
                    }
                }
            )?
        )*
    };
}

define_preferences! {
    bools {
        preview_video_recording => "preview_video_recording" = true, set_preview_video_recording;
        preview_zoom_pan_enabled => "preview_zoom_pan_enabled" = true, set_preview_zoom_pan_enabled;
        preview_guides_visible => "preview_guides_visible" = false, set_preview_guides_visible;
        preview_controls_visible => "preview_controls_visible" = true, set_preview_controls_visible;
        preview_ocr_enabled => "preview_ocr_enabled" = true, set_preview_ocr_enabled;
    }
    u32s {
        timeline_snap_radius_px => "timeline_snap_radius_px" = 10, MIN_TIMELINE_SNAP_RADIUS_PX => MAX_TIMELINE_SNAP_RADIUS_PX, set_timeline_snap_radius_px;
        preview_padding_px => "preview_padding_px" = 20, 0 => MAX_PREVIEW_PADDING_PX, set_preview_padding_px;
        preview_shadow_size_px => "preview_shadow_size_px" = 20, 0 => MAX_PREVIEW_SHADOW_SIZE_PX, set_preview_shadow_size_px;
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
        last_stt_model => "last_stt_model" = "", set_last_stt_model;
        last_tts_model => "last_tts_model" = "", set_last_tts_model;
    }
    custom {
        caption_font_size: f32,
            |conn| read_f32(conn, "caption_font_size", 32.0, MIN_CAPTION_FONT_SIZE, MAX_CAPTION_FONT_SIZE)
            => "caption_font_size", |v| v.to_string(),
            set_caption_font_size(v: f32) => Some(v.clamp(MIN_CAPTION_FONT_SIZE, MAX_CAPTION_FONT_SIZE));
        timeline_cursor: String,
            |conn| read_str(conn, "timeline_cursor", "pointer", |v| matches!(v, "pointer" | "cut"))
            => "timeline_cursor", |v| v.clone(),
            set_timeline_cursor(cursor: &str) => matches!(cursor, "pointer" | "cut").then(|| cursor.to_owned());
        timeline_drag_collision_mode: String,
            |conn| read_str(conn, "timeline_drag_collision_mode", "overwrite", |v| matches!(v, "overwrite" | "block" | "new_track"))
            => "timeline_drag_collision_mode", |v| v.clone(),
            set_timeline_drag_collision_mode(mode: &str) => matches!(mode, "overwrite" | "block" | "new_track").then(|| mode.to_owned());
        default_visual_duration: Time,
            |conn| conn.map_or(DEFAULT_VISUAL_DURATION, |c| Time::from_seconds_f64(f64::from(read_f32(
                Some(c), "default_visual_duration_seconds",
                DEFAULT_VISUAL_DURATION.as_secs_f64() as f32,
                MIN_VISUAL_DURATION.as_secs_f64() as f32,
                MAX_VISUAL_DURATION.as_secs_f64() as f32,
            ))))
            => "default_visual_duration_seconds", |v| v.as_secs_f64().to_string(),
            set_default_visual_duration(duration: Time) => Some(duration.clamp(MIN_VISUAL_DURATION, MAX_VISUAL_DURATION));
        default_text_font_family: FontFamily,
            |conn| read_parsed(conn, KEY_DEFAULT_TEXT_FONT_FAMILY, default_text_font_family(), encode_font_family, decode_font_family)
            => KEY_DEFAULT_TEXT_FONT_FAMILY, |v| encode_font_family(v),
            set_default_text_font_family(family: FontFamily) => (!family.name().trim().is_empty()).then_some(family);
        compute_server_url: String,
            |conn| read_str(conn, "compute_server_url", DEFAULT_COMPUTE_SERVER_URL, |_| true)
            => "compute_server_url", |v| v.clone(),
            set_compute_server_url(url: &str) => Some(url.trim().to_owned());
        preview_upsample_method: PreviewUpsampleMethod,
            |conn| read_parsed(conn, "preview_upsample_method", PreviewUpsampleMethod::Bilinear, |v| v.key().into(), PreviewUpsampleMethod::from_key)
            => "preview_upsample_method", |v| v.key().to_owned(),
            set_preview_upsample_method(method: PreviewUpsampleMethod) => Some(method);
        preview_downsample_method: PreviewDownsampleMethod,
            |conn| read_parsed(conn, "preview_downsample_method", PreviewDownsampleMethod::Trilinear, |v| v.key().into(), PreviewDownsampleMethod::from_key)
            => "preview_downsample_method", |v| v.key().to_owned(),
            set_preview_downsample_method(method: PreviewDownsampleMethod) => Some(method);
        gpu_host_memory_gib: Fraction,
            |conn| {
                let max = physical_system_memory_gib();
                read_parsed(conn, "gpu_host_memory_gib", max / Fraction::from(2_u8), ToString::to_string, |s| {
                    Fraction::from_str(s).ok().filter(|&v| clamp_fraction(v, max) == v)
                })
            }
            => "gpu_host_memory_gib", |v| v.to_string(),
            set_gpu_host_memory_gib(size_gib: Fraction) => Some(clamp_fraction(size_gib, physical_system_memory_gib()));
        acceleration_device: String,
            |conn| read_str(conn, KEY_ACCELERATION_DEVICE, "", |_| true);
        blender_binary: Option<PathBuf>,
            |conn| {
                let default = if cfg!(target_os = "macos") { "/Applications/Blender.app/Contents/MacOS/Blender" } else { "" };
                let path = read_str(conn, "blender_binary", default, |_| true);
                (!path.is_empty()).then(|| PathBuf::from(path))
            }
            => "blender_binary", |v| v.as_deref().map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
            set_blender_binary(binary: Option<&Path>) => Some(binary.map(Path::to_path_buf));
    }
}

pub type SharedPreferences = Rc<RefCell<PreferencesStore>>;
type PreferenceListener = Rc<dyn Fn(&PreferencesSnapshot)>;

struct PreferenceListenerEntry {
    owner: Option<std::rc::Weak<dyn std::any::Any>>,
    listener: PreferenceListener,
}

impl PreferenceListenerEntry {
    fn alive(&self) -> bool {
        self.owner
            .as_ref()
            .is_none_or(|owner| owner.strong_count() != 0)
    }
}

pub struct PreferencesStore {
    snapshot: PreferencesSnapshot,
    conn: Option<Connection>,
    listeners: Vec<PreferenceListenerEntry>,
}

impl PreferencesStore {
    fn new_with_conn(conn: Option<Connection>) -> Self {
        Self {
            snapshot: PreferencesSnapshot::load(conn.as_ref()),
            conn,
            listeners: Vec::new(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open() -> SharedPreferences {
    let path = settings_db_path();
    let conn = match Connection::open(&path) {
        Ok(conn) => conn,
        Err(error) => {
            tracing::warn!("Could not open preferences DB at {}: {error}", path.display());
            return Rc::new(RefCell::new(PreferencesStore::new_with_conn(None)));
        }
    };
    if let Err(error) = conn.execute(
        "CREATE TABLE IF NOT EXISTS key_values (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
        [],
    ) {
        tracing::warn!("Could not initialize preferences DB: {error}");
        return Rc::new(RefCell::new(PreferencesStore::new_with_conn(None)));
    }
    // The old key stored Geomini even when no font had been chosen.
    if let Err(error) = conn.execute(
        "INSERT OR IGNORE INTO key_values (key, value)
         SELECT ?1, value FROM key_values WHERE key = ?2 AND value != ?3",
        params![KEY_DEFAULT_TEXT_FONT_FAMILY, "default_text_font_family", "google_fonts\tGeomini"],
    ) {
        tracing::warn!("Could not migrate the default text font preference: {error}");
    }
    Rc::new(RefCell::new(PreferencesStore::new_with_conn(Some(conn))))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_with_defaults() -> SharedPreferences {
    let path = settings_db_path();
    let directory = path
        .parent()
        .expect("settings database should have a parent directory");
    if let Err(error) = fs::create_dir_all(directory) {
        tracing::warn!("Could not create preferences dir {}: {error}", directory.display());
    }
    open()
}

#[cfg(target_arch = "wasm32")]
pub fn open_with_defaults() -> SharedPreferences {
    thread_local! {
        static STORE: SharedPreferences = {
            let storage = web_sys::window().and_then(|window| window.local_storage().ok().flatten());
            Rc::new(RefCell::new(PreferencesStore::new_with_conn(storage)))
        };
    }
    STORE.with(Clone::clone)
}

pub fn snapshot(store: &SharedPreferences) -> PreferencesSnapshot {
    store.borrow().snapshot.clone()
}

pub fn connect(store: &SharedPreferences, listener: impl Fn(PreferencesSnapshot) + 'static) {
    store.borrow_mut().listeners.push(PreferenceListenerEntry {
        owner: None,
        listener: Rc::new(move |snapshot| listener(snapshot.clone())),
    });
}

/// Listen for the lifetime of a mounted owner without retaining it or copying the snapshot.
pub fn connect_weak<T: 'static>(
    store: &SharedPreferences,
    owner: &Rc<T>,
    listener: impl Fn(&T, &PreferencesSnapshot) + 'static,
) {
    let weak = Rc::downgrade(owner);
    let mut store = store.borrow_mut();
    store.listeners.retain(PreferenceListenerEntry::alive);
    store.listeners.push(PreferenceListenerEntry {
        owner: Some(weak.clone()),
        listener: Rc::new(move |snapshot| {
            if let Some(owner) = weak.upgrade() {
                listener(&owner, snapshot);
            }
        }),
    });
}

fn update_pref<T: PartialEq>(
    store: &SharedPreferences,
    key: &str,
    next: T,
    field: impl Fn(&mut PreferencesSnapshot) -> &mut T,
    encode: impl FnOnce(&T) -> String,
) {
    let mut state = store.borrow_mut();
    if *field(&mut state.snapshot) == next {
        return;
    }
    if let Some(conn) = &state.conn
        && let Err(error) = write_string(conn, key, &encode(&next))
    {
        tracing::warn!(key, %error, "Could not write preference");
        return;
    }
    *field(&mut state.snapshot) = next;
    notify_listeners(state);
}

pub fn preview_downsample_method(store: &SharedPreferences) -> PreviewDownsampleMethod {
    store.borrow().snapshot.preview_downsample_method
}

pub fn timeline_snapping(store: &SharedPreferences) -> (bool, f64) {
    let state = store.borrow();
    (
        state.snapshot.timeline_magnet == "true",
        f64::from(state.snapshot.timeline_snap_radius_px),
    )
}

#[derive(Clone, Copy)]
pub enum NoriAppearance {
    Style,
    ColorScheme,
    Primary,
    MaterialSeed,
}

impl NoriAppearance {
    const fn key(self) -> &'static str {
        match self {
            Self::Style => "nori_style",
            Self::ColorScheme => "nori_color_scheme",
            Self::Primary => "nori_primary",
            Self::MaterialSeed => "nori_material_seed",
        }
    }
}

pub fn nori_appearance(store: &SharedPreferences, preference: NoriAppearance) -> Option<String> {
    let state = store.borrow();
    let conn = state.conn.as_ref()?;
    let value = read_string_or_default(conn, preference.key(), "", |_| true);
    (!value.is_empty()).then_some(value)
}

pub fn set_nori_appearance(
    store: &SharedPreferences,
    preference: NoriAppearance,
    value: &str,
) -> Result<(), String> {
    if let Some(conn) = &store.borrow().conn {
        write_string(conn, preference.key(), value).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn set_acceleration_device(store: &SharedPreferences, device: &str) -> Result<(), String> {
    let mut state = store.borrow_mut();
    if state.snapshot.acceleration_device == device {
        return Ok(());
    }
    let conn = state
        .conn
        .as_ref()
        .ok_or("Preferences database is unavailable")?;
    write_string(conn, KEY_ACCELERATION_DEVICE, device).map_err(|error| error.to_string())?;
    state.snapshot.acceleration_device = device.to_owned();
    notify_listeners(state);
    Ok(())
}

fn unique_server_urls<'a>(urls: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut normalized = Vec::new();
    for url in urls.into_iter().map(str::trim).filter(|url| !url.is_empty()) {
        if !normalized.iter().any(|saved| saved == url) {
            normalized.push(url.to_owned());
        }
    }
    normalized
}

fn read_urls(conn: Option<&Connection>, key: &str, default: &str) -> Vec<String> {
    conn.map_or_else(Vec::new, |conn| {
        unique_server_urls(read_string_or_default(conn, key, default, |_| true).lines())
    })
}

pub fn set_compute_server_urls(store: &SharedPreferences, urls: &[String]) {
    let mut normalized = unique_server_urls(urls.iter().map(String::as_str));
    let state = store.borrow_mut();
    if normalized.is_empty() {
        normalized.push(if state.snapshot.compute_server_url.is_empty() {
            DEFAULT_COMPUTE_SERVER_URL.to_string()
        } else {
            state.snapshot.compute_server_url.clone()
        });
    }
    if let Err(error) = persist_server_urls(state, KEY_COMPUTE_SERVER_URLS, normalized, |s| {
        &mut s.compute_server_urls
    }) {
        tracing::warn!("Could not write compute server list preference: {error}");
    }
}

fn persist_server_urls(
    mut state: std::cell::RefMut<'_, PreferencesStore>,
    key: &str,
    urls: Vec<String>,
    field: fn(&mut PreferencesSnapshot) -> &mut Vec<String>,
) -> Result<(), String> {
    if *field(&mut state.snapshot) == urls {
        return Ok(());
    }
    if let Some(conn) = &state.conn {
        write_string(conn, key, &urls.join("\n")).map_err(|error| error.to_string())?;
    }
    *field(&mut state.snapshot) = urls;
    notify_listeners(state);
    Ok(())
}

pub fn update_project_server(
    store: &SharedPreferences,
    previous: Option<&str>,
    value: Option<&str>,
) -> Result<(), String> {
    let state = store.borrow_mut();
    let mut urls = state.snapshot.project_server_urls.clone();
    let mut index = urls.len();
    if let Some(previous) = previous {
        index = urls
            .iter()
            .position(|url| url == previous)
            .ok_or("Project server selection is no longer available")?;
        urls.remove(index);
    }
    if let Some(value) = value {
        let url = normalize_project_server_url(value)?;
        if !urls.contains(&url) {
            urls.insert(index, url);
        }
    }
    persist_server_urls(state, KEY_PROJECT_SERVER_URLS, urls, |s| {
        &mut s.project_server_urls
    })
}

pub fn normalize_project_server_url(value: &str) -> Result<String, &'static str> {
    let url = normalize_server_url(value)?;
    if url.contains(['@', '?', '#']) {
        return Err("Enter a project server base URL without credentials, query, or fragment");
    }
    Ok(url)
}

pub fn normalize_server_url(value: &str) -> Result<String, &'static str> {
    let value = value.trim().trim_end_matches('/');
    let Some(rest) = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
    else {
        return Err("Use an http:// or https:// server URL");
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() {
        return Err("Server URL must include a host");
    }
    if host.starts_with(':') || value.chars().any(char::is_whitespace) {
        return Err("Enter a valid server URL");
    }
    Ok(value.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn validate_blender_binary(path: &Path) -> Result<PathBuf, String> {
    let path = shrimply_blender_core::canonical_binary(path)?;
    shrimply_blender_core::probe(&path)?;
    Ok(path)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_blender_binary(store: &SharedPreferences, path: Option<PathBuf>) {
    set_blender_binary(store, path.as_deref());
    shrimply_blender_core::set_binary(snapshot(store).blender_binary);
}

pub use shrimply_compute_client::{
    ServerStatus, server_status as compute_server_status,
    set_compute_device as select_compute_device,
};

#[cfg(not(target_arch = "wasm32"))]
pub fn preview_image_folder(store: &SharedPreferences) -> Option<PathBuf> {
    let state = store.borrow();
    let conn = state.conn.as_ref()?;
    conn.query_row(
        "SELECT CAST(value AS TEXT) FROM key_values WHERE key = ?1",
        [KEY_PREVIEW_IMAGE_FOLDER],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .map(PathBuf::from)
    .filter(|path| path.is_dir())
}

pub fn set_preview_image_folder(store: &SharedPreferences, path: &Path) {
    let state = store.borrow();
    if let Some(conn) = &state.conn
        && let Err(error) = write_string(conn, KEY_PREVIEW_IMAGE_FOLDER, &path.to_string_lossy())
    {
        tracing::warn!("Could not write preview image folder preference: {error}");
    }
}

fn notify_listeners(mut state: std::cell::RefMut<'_, PreferencesStore>) {
    state.listeners.retain(PreferenceListenerEntry::alive);
    let snapshot = state.snapshot.clone();
    let listeners = state
        .listeners
        .iter()
        .map(|entry| entry.listener.clone())
        .collect::<Vec<_>>();
    drop(state);
    for listener in listeners {
        listener(&snapshot);
    }
}

fn bool_str(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn default_text_font_family() -> FontFamily {
    FontFamily::GoogleFonts {
        name: DEFAULT_TEXT_FONT_FAMILY.to_string(),
    }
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
        "local" => Some(FontFamily::Local { name: name.to_string() }),
        "google_fonts" => Some(FontFamily::GoogleFonts { name: name.to_string() }),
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
    conn.map_or(default, |conn| {
        let default_str = encode(&default);
        let raw = read_string_or_default(conn, key, &default_str, |value| parse(value).is_some());
        parse(&raw).unwrap_or(default)
    })
}

fn read_str(conn: Option<&Connection>, key: &str, default: &str, valid: impl Fn(&str) -> bool) -> String {
    conn.map_or_else(|| default.to_owned(), |c| read_string_or_default(c, key, default, valid))
}

fn read_bool(conn: Option<&Connection>, key: &str, default: bool) -> bool {
    read_parsed(conn, key, default, |&v| bool_str(v).to_owned(), |s| match s {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    })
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
    read_parsed(conn, key, default, |c| c.to_rgba_u32().to_string(), |s| {
        parse_u32(s).map(Color::from)
    })
}

fn clamp_fraction(value: Fraction, maximum: Fraction) -> Fraction {
    let zero = Fraction::from(0_u8);
    if value < zero { zero } else if value > maximum { maximum } else { value }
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
        let value = value.parse::<f64>().ok()?;
        (value.is_finite() && value.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(&value))
            .then_some(value as u32)
    })
}

fn read_string_or_default(
    conn: &Connection,
    key: &str,
    default: &str,
    valid: impl Fn(&str) -> bool,
) -> String {
    #[cfg(target_arch = "wasm32")]
    let stored = conn
        .get_item(&format!("shrimply.{key}"))
        .map_err(|error| format!("{error:?}"));
    #[cfg(not(target_arch = "wasm32"))]
    let stored = conn
        .query_row(
            "SELECT CAST(value AS TEXT) FROM key_values WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional();
    match stored {
        Ok(Some(value)) if valid(&value) => value,
        Ok(_) => {
            if let Err(error) = write_string(conn, key, default) {
                tracing::warn!("Could not write default preference {key}: {error}");
            }
            default.to_string()
        }
        Err(error) => {
            tracing::warn!("Could not read preference {key}: {error}");
            if let Err(error) = write_string(conn, key, default) {
                tracing::warn!("Could not write default preference {key}: {error}");
            }
            default.to_string()
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn write_string(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.set_item(&format!("shrimply.{key}"), value)
        .map_err(|error| format!("{error:?}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn write_string(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO key_values (key, value) VALUES (?1, ?2)
        ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = CURRENT_TIMESTAMP",
        params![key, value],
    )
}
