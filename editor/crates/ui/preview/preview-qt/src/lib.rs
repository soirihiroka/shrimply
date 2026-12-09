mod preview;
mod renderer;
pub mod shortcuts;
mod system_cursor;
mod timeline_bridge;

pub use preview::ToolkitPreview;

use shrimply_audio_engine::{AudioPlayer, SharedAudioLevels};
use shrimply_components_nori::canvas::{UVec2, vec2};
use shrimply_editor_state::player_state::{self, SharedPlayerState};
use shrimply_playback_performance as playback_performance;
use shrimply_preview_runtime::Frame as CompositedVideoFrame;
use shrimply_preview_runtime::PreviewMedia;
use shrimply_preview_runtime::VideoEvent;
use shrimply_preview_runtime::captions::CaptionAppearance;
use shrimply_preview_runtime::preferences::store as preferences_store;
use shrimply_preview_runtime::renderer::{Appearance, VideoRenderer};
use shrimply_preview_runtime::scopes::{Mode as ScopeMode, Viewport as ScopeViewport};
use shrimply_preview_runtime::toolbar;
use shrimply_project_document::project::Project;
use shrimply_surface_gl::GlAudioMeter;
use std::cell::RefCell;
use std::rc::Rc;

use panko::Color;
use shrimply_cross_ui_core::editor::EditorSession;
use shrimply_timeline_qt::{
    ClipSpeedAdjustment, ContextMenuControl, ContextMenuRequest, ExternalDrop, RenderedVideoFrame,
    TIMELINE_CLIPBOARD_MARKER, ToolkitPointerButton, ToolkitTimeline, TrackFileImport,
};
#[cfg(target_os = "linux")]
use std::ffi::c_void;
use std::path::PathBuf;
use timeline_bridge::ffi::{ClipSpeedDialogValues, TimelineActionResult, TimelineMenuText};

struct Surfaces {
    preferences: preferences_store::SharedPreferences,
    timeline: ToolkitTimeline,
    timeline_menu: shrimply_timeline_qt::MenuModel,
    timeline_context: Option<(panko::Vec2, bool)>,
    track_add_menu: shrimply_timeline_qt::TrackAddMenuModel,
    track_add_kind: shrimply_timeline_edit::TrackKind,
    track_add_x: f32,
    track_add_y: f32,
    track_add_pending: bool,
    track_add_bottom_sheet: bool,
    timeline_error_pending: bool,
    context_frame: Option<RenderedVideoFrame>,
    context_open_path: String,
    context_delete_clip_count: usize,
    clip_speed_adjustment: Option<ClipSpeedAdjustment>,
    context_action_error: String,
    preview: ToolkitPreview,
    audio_meter: GlAudioMeter,
    audio_levels: SharedAudioLevels,
}

thread_local! {
    static SURFACES: RefCell<Option<Surfaces>> = const { RefCell::new(None) };
}

pub fn install(session: &EditorSession) -> Result<(), String> {
    let timeline = ToolkitTimeline::new(
        session.project.clone(),
        session.player_state.clone(),
        session.playback_performance.clone(),
        session.selection_state.clone(),
        session.preferences.clone(),
        session.property_clipboard.clone(),
    );
    let preview = ToolkitPreview::new(
        session.project.clone(),
        session.player_state.clone(),
        session.selection_state.clone(),
        session.preview_focus.clone(),
        session.playback_performance.clone(),
        session.preferences.clone(),
        session.audio_player.clone(),
    )?;
    let audio_meter = GlAudioMeter::default();
    SURFACES.with_borrow_mut(|surfaces| {
        assert!(
            surfaces.is_none(),
            "Qt editor surfaces are already installed"
        );
        *surfaces = Some(Surfaces {
            preferences: session.preferences.clone(),
            timeline,
            timeline_menu: shrimply_timeline_qt::MenuModel::default(),
            timeline_context: None,
            track_add_menu: shrimply_timeline_qt::TrackAddMenuModel::default(),
            track_add_kind: shrimply_timeline_edit::TrackKind::Video,
            track_add_x: 0.0,
            track_add_y: 0.0,
            track_add_pending: false,
            track_add_bottom_sheet: false,
            timeline_error_pending: false,
            context_frame: None,
            context_open_path: String::new(),
            context_delete_clip_count: 0,
            clip_speed_adjustment: None,
            context_action_error: String::new(),
            preview,
            audio_meter,
            audio_levels: session.audio_levels.clone(),
        });
    });
    tracing::info!(thread = ?std::thread::current().id(), "installed Qt GPU surfaces");
    Ok(())
}

fn missing(surface: &str) -> bool {
    tracing::error!(
        surface,
        thread = ?std::thread::current().id(),
        "Qt GPU surface render requested before the shared editor lifecycle installed it"
    );
    false
}

fn render(result: Result<(), String>, surface: &str) -> bool {
    if let Err(error) = result {
        tracing::error!(%error, surface, "Qt GPU surface render failed");
        false
    } else {
        true
    }
}

#[repr(C)]
struct PlatformColor {
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
}

#[repr(C)]
struct PlatformPalette {
    window_bg: PlatformColor,
    window_fg: PlatformColor,
    view_bg: PlatformColor,
    view_fg: PlatformColor,
    alternate_bg: PlatformColor,
    button_bg: PlatformColor,
    button_fg: PlatformColor,
    border: PlatformColor,
    accent_bg: PlatformColor,
    accent_fg: PlatformColor,
}

const PLATFORM_PALETTE_COLOR_COUNT: usize = 10;
const _: () = assert!(
    std::mem::size_of::<PlatformPalette>()
        == std::mem::size_of::<PlatformColor>() * PLATFORM_PALETTE_COLOR_COUNT
);

impl PlatformColor {
    fn color(&self) -> Color {
        Color::new(self.red, self.green, self.blue, self.alpha)
    }
}

#[cfg(any(target_os = "linux", windows))]
#[unsafe(no_mangle)]
unsafe extern "C" fn shrimply_qt_set_platform_palette(palette: *const PlatformPalette) {
    let palette = unsafe {
        palette
            .as_ref()
            .expect("Qt must provide its platform palette")
    };
    shrimply_cross_ui_theme::set_platform_palette(Some(shrimply_cross_ui_theme::PlatformPalette {
        window_bg: palette.window_bg.color(),
        window_fg: palette.window_fg.color(),
        view_bg: palette.view_bg.color(),
        view_fg: palette.view_fg.color(),
        alternate_bg: palette.alternate_bg.color(),
        button_bg: palette.button_bg.color(),
        button_fg: palette.button_fg.color(),
        border: palette.border.color(),
        accent_bg: palette.accent_bg.color(),
        accent_fg: palette.accent_fg.color(),
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_render_timeline(
    width: u32,
    height: u32,
    scale: f32,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
    dark: bool,
    native_window: usize,
    force_redraw: bool,
) -> bool {
    shrimply_cross_ui_theme::set_dark(dark);
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return missing("timeline");
        };
        let result = surfaces.timeline.render(
            width,
            height,
            scale,
            Color::new(red, green, blue, alpha),
            native_window,
            force_redraw,
        );
        if result.is_ok()
            && let Some(presentation) = surfaces.timeline.take_track_add_menu()
        {
            surfaces.track_add_menu =
                shrimply_timeline_qt::TrackAddMenuModel::new(presentation.kind);
            surfaces.track_add_kind = presentation.kind;
            surfaces.track_add_x = presentation.x;
            surfaces.track_add_y = presentation.y;
            surfaces.track_add_bottom_sheet = presentation.bottom_sheet;
            surfaces.track_add_pending = true;
        }
        if let Some(point) = surfaces.timeline.take_context_menu() {
            surfaces.timeline_menu =
                shrimply_timeline_qt::MenuModel::new(surfaces.timeline.context_menu());
            surfaces.timeline_context = Some(point);
        }
        if let Some(error) = surfaces.timeline.take_error() {
            surfaces.context_action_error = error;
            surfaces.timeline_error_pending = true;
        }
        render(result, "timeline")
    })
}

/// # Safety
/// `output` must point to three writable floats: coordinates and sheet presentation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shrimply_qt_timeline_take_context_menu(output: *mut f32) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some((point, touch)) = surfaces
            .as_mut()
            .and_then(|surfaces| surfaces.timeline_context.take())
        else {
            return false;
        };
        unsafe {
            output.write(point.x);
            output.add(1).write(point.y);
            output.add(2).write(
                if shrimply_components_core::layout::menu_uses_bottom_sheet(if touch {
                    "touch"
                } else {
                    "pointer"
                }) {
                    1.0
                } else {
                    0.0
                },
            );
        }
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_take_error() -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return false;
        };
        std::mem::take(&mut surfaces.timeline_error_pending)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_take_track_add_menu() -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return false;
        };
        std::mem::take(&mut surfaces.track_add_pending)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_track_add_menu_bottom_sheet() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.track_add_bottom_sheet)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_track_add_menu_x() -> f32 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0.0, |surfaces| surfaces.track_add_x)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_track_add_menu_y() -> f32 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0.0, |surfaces| surfaces.track_add_y)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_track_add_menu_count() -> usize {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0, |surfaces| surfaces.track_add_menu.entries().len())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_track_add_menu_kind(index: usize) -> u8 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.track_add_menu.entries().get(index))
            .map_or(0, |entry| match entry {
                shrimply_timeline_qt::TrackAddMenuEntry::Action(_) => 1,
                shrimply_timeline_qt::TrackAddMenuEntry::Separator => 2,
            })
    })
}

fn write_track_add_text(index: usize, output: *mut u8, capacity: usize, icon: bool) -> usize {
    let text = SURFACES.with_borrow(|surfaces| {
        let Some(surfaces) = surfaces.as_ref() else {
            return "";
        };
        match surfaces.track_add_menu.entries().get(index) {
            Some(shrimply_timeline_qt::TrackAddMenuEntry::Action(action)) if icon => action.icon(),
            Some(shrimply_timeline_qt::TrackAddMenuEntry::Action(action)) => {
                action.label(surfaces.track_add_kind)
            }
            Some(shrimply_timeline_qt::TrackAddMenuEntry::Separator) | None => "",
        }
    });
    let bytes = text.as_bytes();
    if capacity > 0 {
        let length = bytes.len().min(capacity - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
            output.add(length).write(0);
        }
    }
    bytes.len()
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `capacity` is nonzero, `output` must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_track_add_menu_label(
    index: usize,
    output: *mut u8,
    capacity: usize,
) -> usize {
    write_track_add_text(index, output, capacity, false)
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `capacity` is nonzero, `output` must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_track_add_menu_icon(
    index: usize,
    output: *mut u8,
    capacity: usize,
) -> usize {
    write_track_add_text(index, output, capacity, true)
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_activate_track_add_menu_item(index: usize) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return false;
        };
        let Some(action) = surfaces.track_add_menu.action(index) else {
            return false;
        };
        match surfaces.timeline.activate_track_add_action(action) {
            Ok(changed) => changed && action == shrimply_timeline_qt::TrackAddAction::Import,
            Err(error) => {
                surfaces.context_action_error = error;
                surfaces.timeline_error_pending = true;
                false
            }
        }
    })
}

#[unsafe(no_mangle)]
/// # Safety
///
/// `path` must point to `length` readable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_import_track_file(
    path: *const u8,
    length: usize,
) -> u8 {
    let path = unsafe { std::slice::from_raw_parts(path, length) };
    let path = String::from_utf8_lossy(path);
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return 0;
        };
        let result = surfaces
            .timeline
            .import_track_file(PathBuf::from(path.as_ref()));
        file_import_result(result, &mut surfaces.context_action_error)
    })
}

fn file_import_result(result: Result<TrackFileImport, String>, error: &mut String) -> u8 {
    match result {
        Ok(result) => result as u8,
        Err(message) => {
            *error = message;
            0
        }
    }
}

#[unsafe(no_mangle)]
/// # Safety
///
/// `payload` must point to `length` readable bytes when `length` is nonzero.
pub unsafe extern "C" fn shrimply_qt_timeline_external_drop(
    kind: u8,
    payload: *const u8,
    length: usize,
    x: f32,
    y: f32,
    commit: bool,
) -> u8 {
    let payload = if length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(payload, length) }
    };
    let text = || std::str::from_utf8(payload).ok();
    let content = match kind {
        1 => text().map(|payload| ExternalDrop::ProjectFile(payload.to_owned())),
        2 => {
            text().map(|paths| ExternalDrop::Files(paths.split('\0').map(PathBuf::from).collect()))
        }
        3 => text().map(|text| ExternalDrop::plain_text(text.to_owned())),
        4 if commit => Some(ExternalDrop::ImageBytes(payload.to_vec())),
        4 => Some(ExternalDrop::NativeImage),
        5 => text().map(|payload| ExternalDrop::Mask(payload.to_owned())),
        _ => None,
    };
    let point = vec2(x, y);
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return 0;
        };
        if !commit {
            return u8::from(surfaces.timeline.preview_external_drop(content, point));
        }
        let result = match content {
            Some(content) => surfaces.timeline.drop_external(content, point),
            None => {
                surfaces.timeline.preview_external_drop(None, point);
                Err("The timeline drop could not be read".into())
            }
        };
        file_import_result(result, &mut surfaces.context_action_error)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_confirm_track_remux(remux: bool) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return false;
        };
        match surfaces.timeline.confirm_track_remux(remux) {
            Ok(()) => true,
            Err(error) => {
                surfaces.context_action_error = error;
                false
            }
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_take_source_deletion() -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces
            .as_mut()
            .is_some_and(|surfaces| surfaces.timeline.take_source_deletion())
    })
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `output` is non-null and `capacity` is nonzero, it must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_source_deletion_path(
    output: *mut u8,
    capacity: usize,
) -> usize {
    SURFACES.with_borrow(|surfaces| {
        let path = surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline.source_deletion_path())
            .map(|path| path.to_string_lossy())
            .unwrap_or_default();
        let bytes = path.as_bytes();
        if !output.is_null() && capacity > 0 {
            let length = bytes.len().min(capacity - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
                output.add(length).write(0);
            }
        }
        bytes.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_confirm_source_deletion(delete: bool) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return false;
        };
        match surfaces.timeline.confirm_source_deletion(delete) {
            Ok(()) => true,
            Err(error) => {
                surfaces.context_action_error = error;
                false
            }
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_render_preview(
    width: u32,
    height: u32,
    scale: f32,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
    dark: bool,
    fullscreen: bool,
    scopes_visible: bool,
) -> bool {
    shrimply_cross_ui_theme::set_dark(dark);
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return missing("preview");
        };
        render(
            surfaces.preview.render(
                width,
                height,
                scale,
                Color::new(red, green, blue, alpha),
                fullscreen,
                scopes_visible,
            ),
            "preview",
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_scope_needs_render() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.preview.scope_needs_render())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_render_scope(
    width: u32,
    height: u32,
    scale: f32,
    dark: bool,
) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return missing("scopes");
        };
        render(
            surfaces.preview.render_scope(ScopeViewport {
                size: [width, height],
                scale,
                dark,
            }),
            "scopes",
        )
    })
}

fn scope_menu() -> Vec<timeline_bridge::ffi::ScopeMenuItem> {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return Vec::new();
        };
        let (context, active) = surfaces.preview.scope_menu();
        ScopeMode::ALL
            .into_iter()
            .filter_map(|mode| {
                Some(timeline_bridge::ffi::ScopeMenuItem {
                    label: mode.menu_label(context)?.into_owned(),
                    tag: mode as i32,
                    checked: mode == active,
                })
            })
            .collect()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_select_scope(tag: i32) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let (Some(surfaces), Some(mode)) = (surfaces.as_mut(), ScopeMode::from_tag(tag)) {
            surfaces.preview.select_scope(mode);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_scope_hover(offset: f32, height: f32, inside: bool) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces.as_mut().is_some_and(|surfaces| {
            surfaces
                .preview
                .scope_hover(inside.then_some(offset), height)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_scope_input(
    offset: f32,
    height: f32,
    click: bool,
    lines: bool,
) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let offset = if lines {
            offset * shrimply_components_nori::tree::ROW_HEIGHT
        } else {
            offset
        };
        surfaces
            .as_mut()
            .is_some_and(|surfaces| surfaces.preview.scope_input(offset, height, click))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_render_audio_meter(
    width: u32,
    height: u32,
    scale: f32,
    dark: bool,
) -> bool {
    shrimply_cross_ui_theme::set_dark(dark);
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return missing("audio meter");
        };
        render(
            surfaces.audio_meter.render(
                surfaces.audio_levels.take_peaks(),
                UVec2::new(width, height),
                scale,
            ),
            "audio meter",
        )
    })
}

pub fn poll_timeline_imports() -> Option<String> {
    SURFACES.with_borrow_mut(|surfaces| surfaces.as_mut()?.timeline.poll_external_imports())
}

pub fn preview_toolbar() -> toolbar::Presentation {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or_else(toolbar::Presentation::default, |surfaces| {
                surfaces.preview.toolbar()
            })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_pointer_move(x: f32, y: f32, control: bool, shift: bool) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.timeline.pointer_move(x, y, control, shift);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_pointer_cursor() -> u8 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0, |surfaces| surfaces.timeline.pointer_cursor() as u8)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_pointer_leave() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.timeline.pointer_leave();
        }
    });
}

/// Native Qt contact data in logical coordinates. Gesture recognition is shared.
#[repr(C)]
pub struct NativeTouchPoint {
    id: i32,
    x: f32,
    y: f32,
    phase: u32,
}

/// # Safety
/// `points` must reference `count` initialized native contact records for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shrimply_qt_timeline_touch(points: *const NativeTouchPoint, count: usize) {
    use shrimply_components_nori::input::{TouchChange, TouchPhase};
    assert!(!points.is_null() || count == 0);
    let changes = if count == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(points, count) }
            .iter()
            .map(|point| TouchChange {
                id: point.id as u64,
                point: vec2(point.x, point.y),
                phase: match point.phase {
                    0 => TouchPhase::Begin,
                    1 => TouchPhase::Move,
                    2 => TouchPhase::End,
                    _ => panic!("invalid Qt contact phase"),
                },
            })
            .collect()
    };
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            if changes
                .iter()
                .any(|change| change.phase == TouchPhase::Begin)
            {
                surfaces.preview.clear_text_selection();
            }
            surfaces.timeline.touch(changes);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_cancel_input() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.timeline.cancel_input();
        }
    });
}

fn pointer_button(button: u8) -> ToolkitPointerButton {
    match button {
        0 => ToolkitPointerButton::Primary,
        1 => ToolkitPointerButton::Middle,
        _ => panic!("unsupported Qt timeline pointer button {button}"),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_pointer_press(
    button: u8,
    x: f32,
    y: f32,
    control: bool,
    shift: bool,
) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.clear_text_selection();
            surfaces
                .timeline
                .pointer_press(pointer_button(button), x, y, control, shift);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_pointer_release(
    button: u8,
    x: f32,
    y: f32,
    control: bool,
    shift: bool,
) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces
                .timeline
                .pointer_release(pointer_button(button), x, y, control, shift);
        }
    });
}

/// # Safety
///
/// The pointers must be valid Wayland display, surface, and seat handles for the duration of the
/// call.
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shrimply_qt_timeline_begin_pointer_lock(
    display: *mut c_void,
    surface: *mut c_void,
    seat: *mut c_void,
) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return false;
        };
        unsafe {
            surfaces
                .timeline
                .begin_pointer_lock(display, surface, seat, system_cursor::grabbing())
        }
    })
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_begin_pointer_lock(scale: f32) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces.as_mut().is_some_and(|surfaces| {
            surfaces
                .timeline
                .begin_pointer_lock(system_cursor::grabbing(scale))
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_relative_motion(x: f32, y: f32) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.timeline.relative_motion(x, y);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_end_pointer_lock(control: bool, shift: bool) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.timeline.end_pointer_lock(control, shift);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_scroll(dx: f32, dy: f32, control: bool, shift: bool) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.timeline.scroll(dx, dy, control, shift);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_prepare_context_menu(x: f32, y: f32) -> usize {
    let entries = SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return Vec::new();
        };
        surfaces.preview.clear_text_selection();
        surfaces.timeline.prepare_context_menu(x, y);
        surfaces.timeline_menu =
            shrimply_timeline_qt::MenuModel::new(surfaces.timeline.context_menu());
        surfaces.timeline_menu.entries().to_vec()
    });
    tracing::debug!(
        x,
        y,
        count = entries.len(),
        ?entries,
        "prepared Qt timeline context menu"
    );
    entries.len()
}

fn timeline_context_menu_text(index: usize) -> TimelineMenuText {
    use shrimply_timeline_qt::MenuEntry;
    SURFACES.with_borrow(|surfaces| {
        let Some(surfaces) = surfaces.as_ref() else {
            return TimelineMenuText::default();
        };
        match surfaces.timeline_menu.entries().get(index) {
            Some(MenuEntry::Action(item)) => TimelineMenuText {
                label: surfaces.timeline.context_menu().label(*item).into_owned(),
                icon: item.action.icon().unwrap_or_default().into(),
            },
            Some(MenuEntry::Control(control)) => TimelineMenuText {
                label: control.label().into_owned(),
                icon: String::new(),
            },
            Some(MenuEntry::Separator) | None => TimelineMenuText::default(),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_count() -> usize {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0, |surfaces| surfaces.timeline_menu.entries().len())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_kind(index: usize) -> u8 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.entries().get(index))
            .map_or(0, |entry| match entry {
                shrimply_timeline_qt::MenuEntry::Action(_) => 1,
                shrimply_timeline_qt::MenuEntry::Separator => 2,
                shrimply_timeline_qt::MenuEntry::Control(_) => 3,
            })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_enabled(index: usize) -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.entries().get(index))
            .is_some_and(|entry| match entry {
                shrimply_timeline_qt::MenuEntry::Action(item) => item.enabled,
                _ => true,
            })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_checked(index: usize) -> i8 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.entries().get(index))
            .and_then(|entry| match entry {
                shrimply_timeline_qt::MenuEntry::Action(item) => item.checked,
                _ => None,
            })
            .map_or(-1, i8::from)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_tools_progress() -> f64 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(1.0, |surfaces| surfaces.timeline.tools_progress())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_audio_monitor_progress() -> f64 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(1.0, |surfaces| surfaces.timeline.audio_monitor_progress())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_value(index: usize) -> f64 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.control(index))
            .map_or(0.0, ContextMenuControl::value)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_minimum(index: usize) -> f64 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.control(index))
            .map_or(0.0, ContextMenuControl::minimum)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_maximum(index: usize) -> f64 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.control(index))
            .map_or(0.0, ContextMenuControl::maximum)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_menu_step(index: usize) -> f64 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.timeline_menu.control(index))
            .map_or(0.0, ContextMenuControl::step)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_set_context_menu_control(index: usize, value: f64) {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return;
        };
        if let Some(control) = surfaces.timeline_menu.control(index)
            && let Err(error) = surfaces.timeline.set_context_menu_control(control, value)
        {
            surfaces.context_action_error = error;
            surfaces.timeline_error_pending = true;
        }
    });
}

fn activate_timeline_context_menu_item(index: usize) -> TimelineActionResult {
    tracing::debug!(index, "activating Qt timeline context menu item");
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return TimelineActionResult::Completed;
        };
        surfaces.context_frame = None;
        surfaces.context_open_path.clear();
        surfaces.context_delete_clip_count = 0;
        surfaces.context_action_error.clear();
        let Some(action) = surfaces.timeline_menu.action(index) else {
            return TimelineActionResult::Completed;
        };
        let request = match surfaces.timeline.activate_context_menu_action(action) {
            Ok(request) => request,
            Err(error) => {
                surfaces.context_action_error = error;
                return TimelineActionResult::Error;
            }
        };
        surfaces.timeline_menu = shrimply_timeline_qt::MenuModel::default();
        timeline_action_result(surfaces, request)
    })
}

fn timeline_key(key: u32, flags: u32, cancel: bool) -> TimelineActionResult {
    use preferences_store::shortcuts::{self as bindings, Platform, Scope};
    use shrimply_timeline_qt::KeyAction;
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return TimelineActionResult::Unhandled;
        };
        let action = if cancel {
            KeyAction::Cancel
        } else if let Some(command) = shortcuts::chord(key, flags).and_then(|chord| {
            bindings::resolve(&surfaces.preferences, Scope::Timeline, Platform::Qt, chord)
        }) {
            KeyAction::from_shortcut(command)
        } else {
            return TimelineActionResult::Unhandled;
        };
        match surfaces.timeline.key_action(action) {
            Ok(request) => timeline_action_result(surfaces, request),
            Err(error) => {
                surfaces.context_action_error = error;
                TimelineActionResult::Error
            }
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_copy_shortcut(key: u32, flags: u32) -> bool {
    use preferences_store::shortcuts::{self as bindings, Command, Platform, Scope};
    SURFACES.with_borrow(|surfaces| {
        surfaces.as_ref().is_some_and(|surfaces| {
            shortcuts::chord(key, flags).is_some_and(|chord| {
                bindings::resolve(&surfaces.preferences, Scope::Preview, Platform::Qt, chord)
                    == Some(Command::CopyPreviewText)
            })
        })
    })
}

fn timeline_action_result(
    surfaces: &mut Surfaces,
    request: Option<ContextMenuRequest>,
) -> TimelineActionResult {
    use TimelineActionResult as Result;
    let (selection, result) = match request {
        None => return Result::Completed,
        Some(ContextMenuRequest::CopyFrame(selection)) => (selection, Result::CopyFrame),
        Some(ContextMenuRequest::SaveFrame(selection)) => (selection, Result::SaveFrame),
        Some(ContextMenuRequest::ShowInFolder) => {
            let Some(path) = surfaces.timeline.context_file_path() else {
                surfaces.context_action_error = "The selected item has no file.".to_string();
                return Result::Error;
            };
            match shrimply_cross_ui_core::desktop_open::prepare(&path, None) {
                Ok(
                    shrimply_cross_ui_core::desktop_open::Action::Open(path)
                    | shrimply_cross_ui_core::desktop_open::Action::FocusRevealed(path),
                ) => {
                    surfaces.context_open_path = path.to_string_lossy().into_owned();
                    return Result::ShowInFolder;
                }
                Err(error) => {
                    surfaces.context_action_error = error;
                    return Result::Error;
                }
            }
        }
        Some(
            ContextMenuRequest::DeleteFoldedTrack { clip_count }
            | ContextMenuRequest::DeleteTracks { clip_count },
        ) => {
            surfaces.context_delete_clip_count = clip_count;
            return Result::ConfirmDeleteTrack;
        }
        Some(ContextMenuRequest::SetTimelineClipboardMarker) => return Result::SetClipboardMarker,
        Some(ContextMenuRequest::PasteFromClipboard) => return Result::PasteClipboard,
        Some(ContextMenuRequest::AdjustClipSpeed) => {
            return match surfaces.timeline.clip_speed_adjustment() {
                Ok(adjustment) => {
                    surfaces.clip_speed_adjustment = Some(adjustment);
                    Result::AdjustClipSpeed
                }
                Err(error) => {
                    surfaces.context_action_error = error;
                    Result::Error
                }
            };
        }
        Some(request) => {
            surfaces.context_action_error =
                format!("{request:?} is not implemented by the Qt timeline adapter");
            return Result::Error;
        }
    };
    match surfaces.timeline.render_context_video_frame(selection) {
        Ok(frame) => {
            surfaces.context_frame = Some(frame);
            result
        }
        Err(error) => {
            surfaces.context_action_error = error;
            Result::Error
        }
    }
}

fn clip_speed_dialog_values() -> ClipSpeedDialogValues {
    SURFACES.with_borrow(|surfaces| {
        let adjustment = surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.clip_speed_adjustment.as_ref())
            .expect("Speed dialog requires an adjustment");
        ClipSpeedDialogValues {
            title: shrimply_timeline_qt::ContextMenuAction::AdjustClipSpeed
                .text()
                .into_owned(),
            percentage: adjustment.percentage,
            minimum: ClipSpeedAdjustment::MINIMUM,
            maximum: ClipSpeedAdjustment::MAXIMUM,
            step: ClipSpeedAdjustment::STEP,
        }
    })
}

fn finish_clip_speed_dialog(apply: bool, percentage: f64) {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces.as_mut() else {
            return;
        };
        if let Some(adjustment) = surfaces.clip_speed_adjustment.take()
            && apply
            && let Err(error) = surfaces.timeline.apply_clip_speed(&adjustment, percentage)
        {
            surfaces.context_action_error = error;
            surfaces.timeline_error_pending = true;
        }
    });
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `output` is non-null and `capacity` is nonzero, it must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_clipboard_marker(
    output: *mut u8,
    capacity: usize,
) -> usize {
    let bytes = TIMELINE_CLIPBOARD_MARKER.as_bytes();
    if !output.is_null() && capacity > 0 {
        let length = bytes.len().min(capacity - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
            output.add(length).write(0);
        }
    }
    bytes.len()
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `text` is non-null, it must point to `length` readable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_paste_clipboard_text(text: *const u8, length: usize) {
    if text.is_null() {
        return;
    }
    let text = unsafe { std::slice::from_raw_parts(text, length) };
    if let Ok(text) = std::str::from_utf8(text) {
        SURFACES.with_borrow_mut(|surfaces| {
            if let Some(surfaces) = surfaces.as_mut()
                && let Err(error) = surfaces
                    .timeline
                    .paste_context_clipboard_text(text.to_owned())
            {
                surfaces.context_action_error = error;
                surfaces.timeline_error_pending = true;
            }
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_delete_clip_count() -> usize {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0, |surfaces| surfaces.context_delete_clip_count)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_delete_context_folded_track() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            if let Err(error) = surfaces.timeline.delete_context_folded_track() {
                surfaces.context_action_error = error;
                surfaces.timeline_error_pending = true;
            }
            surfaces.context_delete_clip_count = 0;
        }
    });
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `output` is non-null, it must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_context_open_path(
    output: *mut u8,
    capacity: usize,
) -> usize {
    SURFACES.with_borrow(|surfaces| {
        let value = surfaces
            .as_ref()
            .map_or(&[][..], |surfaces| surfaces.context_open_path.as_bytes());
        if !output.is_null() && capacity > value.len() {
            unsafe { std::ptr::copy_nonoverlapping(value.as_ptr(), output, value.len()) };
            unsafe { *output.add(value.len()) = 0 };
        }
        value.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_frame_width() -> i32 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.context_frame.as_ref())
            .map_or(0, |frame| frame.width)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_timeline_context_frame_height() -> i32 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.context_frame.as_ref())
            .map_or(0, |frame| frame.height)
    })
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `output` is non-null, it must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_copy_context_frame(
    output: *mut u8,
    capacity: usize,
) -> usize {
    SURFACES.with_borrow(|surfaces| {
        let Some(pixels) = surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.context_frame.as_ref())
            .map(|frame| frame.pixels.as_slice())
        else {
            return 0;
        };
        if !output.is_null() && capacity >= pixels.len() {
            unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), output, pixels.len()) };
        }
        pixels.len()
    })
}

#[unsafe(no_mangle)]
/// # Safety
///
/// When `output` is non-null and `capacity` is nonzero, it must point to `capacity` writable bytes.
pub unsafe extern "C" fn shrimply_qt_timeline_context_action_error(
    output: *mut u8,
    capacity: usize,
) -> usize {
    SURFACES.with_borrow(|surfaces| {
        let error = surfaces
            .as_ref()
            .map_or("", |surfaces| surfaces.context_action_error.as_str());
        let bytes = error.as_bytes();
        if !output.is_null() && capacity > 0 {
            let length = bytes.len().min(capacity - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
                output.add(length).write(0);
            }
        }
        bytes.len()
    })
}

/// # Safety
/// `text` must point to `length` readable UTF-8 bytes from the native key event.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shrimply_qt_preview_keyboard(
    width: f32,
    height: f32,
    key: u32,
    text: *const u8,
    length: usize,
    pressed: bool,
    repeat: bool,
    control: bool,
    shift: bool,
    alt: bool,
    meta: bool,
) -> bool {
    assert!(
        !text.is_null(),
        "native preview key text pointer is non-null"
    );
    let text = unsafe { std::slice::from_raw_parts(text, length) };
    let text = std::str::from_utf8(text).expect("Qt preview key text is valid UTF-8");
    let mut modifiers = preview::pointer_modifiers(control, shift, alt);
    if meta {
        modifiers |= shrimply_preview_provider_nori::Modifiers::META;
    }
    let event = shrimply_preview_provider_nori::KeyboardEvent {
        key: preview::keyboard_key(key, text),
        state: if pressed {
            shrimply_preview_provider_nori::KeyState::Pressed
        } else {
            shrimply_preview_provider_nori::KeyState::Released
        },
        repeat,
        modifiers,
    };
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces
            .as_mut()
            .is_some_and(|surfaces| surfaces.preview.keyboard(panko::vec2(width, height), event))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pointer_move(
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    control: bool,
    shift: bool,
    alt: bool,
) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.pointer_move(
                width,
                height,
                x,
                y,
                preview::pointer_modifiers(control, shift, alt),
            );
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pointer_cursor() -> u8 {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .map_or(0, |surfaces| surfaces.preview.pointer_cursor())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pointer_leave() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.pointer_leave();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pointer_press(
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    control: bool,
    shift: bool,
    alt: bool,
    click_count: u32,
) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces.as_mut().is_some_and(|surfaces| {
            surfaces.preview.pointer_press(
                width,
                height,
                x,
                y,
                preview::pointer_modifiers(control, shift, alt),
                click_count,
            )
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pointer_release(
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    control: bool,
    shift: bool,
    alt: bool,
) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.pointer_release(
                width,
                height,
                x,
                y,
                preview::pointer_modifiers(control, shift, alt),
            );
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pointer_cancel() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.pointer_cancel();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_text_state() -> u8 {
    SURFACES.with_borrow(|surfaces| {
        surfaces.as_ref().map_or(0, |surfaces| {
            let state = surfaces.preview.text_selection_toolbar();
            u8::from(state.available)
                | (u8::from(state.enabled) << 1)
                | (u8::from(state.recognizing) << 2)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_set_text_enabled(enabled: bool) {
    SURFACES.with_borrow(|surfaces| {
        if let Some(surfaces) = surfaces {
            surfaces.preview.set_text_selection_enabled(enabled);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_text_context(
    width: f32,
    height: f32,
    x: f32,
    y: f32,
) -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces.as_mut().is_some_and(|surfaces| {
            surfaces
                .preview
                .select_text_context(panko::vec2(width, height), panko::vec2(x, y))
        })
    })
}

/// # Safety
/// A non-null output must point to at least capacity writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shrimply_qt_preview_selected_text(
    output: *mut u8,
    capacity: usize,
) -> usize {
    SURFACES.with_borrow(|surfaces| {
        let Some(text) = surfaces
            .as_ref()
            .and_then(|surfaces| surfaces.preview.selected_text())
        else {
            return 0;
        };
        if !output.is_null() && capacity >= text.len() {
            unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), output, text.len()) };
        }
        text.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_create_text_selection() -> bool {
    SURFACES.with_borrow_mut(|surfaces| {
        let Some(surfaces) = surfaces else {
            return false;
        };
        match surfaces.preview.create_text_selection() {
            Ok(()) => true,
            Err(error) => {
                surfaces.context_action_error = error;
                false
            }
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_guides_visible() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.preview.guides_visible())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_set_guides_visible(visible: bool) {
    SURFACES.with_borrow(|surfaces| {
        if let Some(surfaces) = surfaces.as_ref() {
            surfaces.preview.set_guides_visible(visible);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_pen_tool_active() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.preview.pen_tool_active())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_fill_tool_active() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.preview.fill_tool_active())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_transform_tool_active() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.preview.transform_tool_active())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_eraser_tool_active() -> bool {
    SURFACES.with_borrow(|surfaces| {
        surfaces
            .as_ref()
            .is_some_and(|surfaces| surfaces.preview.eraser_tool_active())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_select_pen_tool() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.select_pen_tool();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_select_fill_tool() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.select_fill_tool();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_select_transform_tool() {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.select_transform_tool();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_set_eraser_tool_active(active: bool) {
    SURFACES.with_borrow_mut(|surfaces| {
        if let Some(surfaces) = surfaces.as_mut() {
            surfaces.preview.set_eraser_tool_active(active);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn shrimply_qt_preview_navigation(
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    phase: u8,
    steps: f32,
) -> bool {
    use shrimply_preview_provider_nori::{
        PointerButton, PointerEvent, PointerInput, PointerSample,
    };
    let input = PointerInput {
        sample: PointerSample {
            position: panko::vec2(x, y),
            ..Default::default()
        },
        button: PointerButton::Middle,
        ..Default::default()
    };
    const PAN_BEGIN: u8 = 0;
    const PAN_END: u8 = 1;
    const ZOOM: u8 = 2;
    let event = match phase {
        PAN_BEGIN => PointerEvent::Begin(input),
        PAN_END => PointerEvent::End(input),
        ZOOM => PointerEvent::Scroll {
            input,
            delta: panko::vec2(0.0, steps),
        },
        _ => panic!("unknown preview navigation event"),
    };
    SURFACES.with_borrow_mut(|surfaces| {
        surfaces
            .as_mut()
            .is_some_and(|surfaces| surfaces.preview.navigate(panko::vec2(width, height), event))
    })
}
