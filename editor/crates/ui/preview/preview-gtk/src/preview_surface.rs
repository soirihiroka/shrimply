use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::prelude::*;
use gtk::{gdk, glib};
use panko::{IVec2, Vec2 as GlamVec2};
use shrimply_preview_provider_nori::{
    CursorUpdate, Key, KeyState, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
    PointerInput, PointerSample, PointerTool, PreviewExtensionKey, PreviewResponse,
};
use shrimply_preview_render_core::capture::{PresentedFrame, RgbaFrame};
use shrimply_preview_runtime::captions::{self, CaptionAppearance};
use shrimply_preview_runtime::renderer::{Appearance, VideoRenderer};
use shrimply_preview_runtime::surface::{Clock, Configuration, Surface};

use crate::PreviewMedia;
use crate::player_state::{self, SharedPlayerState};
use crate::preferences::store as preferences_store;
use crate::preview_focus::{self, SharedPreviewFocus};
use crate::project::{CanvasSize, ItemAddress, Project, Time};
use crate::selection_state::{self, SharedSelectionState};
use crate::timeline::renderer::{Color, Rect, vec2};
use shrimply_preview_runtime::Frame as CompositedVideoFrame;

#[path = "preview_surface/dispatch.rs"]
mod dispatch;
use dispatch::{
    apply_response, attach_frame_scheduler, caption_split_at_pointer, split_caption_at_pointer,
};
#[path = "preview_surface/cursor.rs"]
mod cursor;
use cursor::name as cursor_name;
#[path = "preview_surface/ebi_inspector.rs"]
mod ebi_inspector;
#[path = "preview_surface/geometry.rs"]
mod geometry;
#[path = "preview_surface/ocr.rs"]
pub(crate) mod ocr;
#[path = "preview_surface/scopes.rs"]
pub(super) mod scopes;
#[path = "preview_surface/touch.rs"]
mod touch;

#[derive(Clone)]
pub struct VideoSurface {
    area: gtk::GLArea,
    state: Rc<RefCell<VideoSurfaceState>>,
}

#[derive(Clone)]
pub struct PreviewController {
    surface: VideoSurface,
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    selection_state: SharedSelectionState,
    preview_focus: SharedPreviewFocus,
}

impl std::ops::Deref for PreviewController {
    type Target = VideoSurface;

    fn deref(&self) -> &Self::Target {
        &self.surface
    }
}

struct VideoSurfaceState {
    ebi_inspector: ebi_inspector::Inspector,
    presentation: Option<Presentation>,
    renderer: Option<VideoRenderer>,
    frame: Option<PresentedFrame<CompositedVideoFrame>>,
    scope_area: glib::WeakRef<gtk::GLArea>,
    scope_pane: std::rc::Weak<RefCell<shrimply_preview_runtime::scopes::Pane>>,
    surface: Surface,
    media: PreviewMedia,
    guides_visible: bool,
    snap_enabled: bool,
    snap_radius_px: u32,
    caption_bottom_inset: f32,
    caption_font_size: f32,
    caption_background_color: Color<u8>,
    caption_split_hover: Option<GlamVec2>,
    preview_padding_px: u32,
    preview_shadow_size_px: u32,
    text_selection_color: Color<u8>,
    preview_upsample_method: preferences_store::PreviewUpsampleMethod,
    preview_downsample_method: preferences_store::PreviewDownsampleMethod,
    fullscreen: bool,
    inspecting: bool,
    zoom_pan_enabled: bool,
}

impl VideoSurfaceState {
    fn queue_scope(&self) {
        if let Some(area) = self.scope_area.upgrade().filter(|area| area.is_mapped()) {
            area.queue_render();
        }
    }

    fn configuration(&self, area: &gtk::GLArea) -> Configuration {
        Configuration {
            size: panko::vec2(area.width().max(1) as f32, area.height().max(1) as f32),
            padding: self.preview_padding_px,
            guides_visible: self.guides_visible,
            fullscreen: self.fullscreen,
            snap_enabled: self.snap_enabled,
            snap_radius: self.snap_radius_px as f32,
            navigation_enabled: self.zoom_pan_enabled,
            text_selection_color: self.text_selection_color,
        }
    }

    fn sync_focus(&mut self, preview_focus: &SharedPreviewFocus) {
        self.surface.focus(
            preview_focus::snapshot(preview_focus).map(|focused| (focused.item, focused.target)),
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Presentation {
    position: Time,
    revision: u64,
    settled: bool,
}

fn gpu_area() -> gtk::GLArea {
    let area = gtk::GLArea::builder()
        .allowed_apis(gdk::GLAPI::GL)
        .auto_render(false)
        .has_depth_buffer(false)
        .has_stencil_buffer(false)
        .hexpand(true)
        .vexpand(true)
        .build();
    area.set_required_version(3, 3);
    area
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Edit,
    Snapshot,
    Inspect,
}

impl PreviewController {
    /// Widget-owned callbacks retain the shared state without retaining their widget.
    pub(crate) fn weak(&self) -> impl Fn() -> Option<Self> + 'static + use<> {
        let area = self.widget().downgrade();
        let state = self.surface.state.clone();
        let project = self.project.clone();
        let player_state = self.player_state.clone();
        let selection_state = self.selection_state.clone();
        let preview_focus = self.preview_focus.clone();
        move || {
            Some(Self {
                surface: VideoSurface {
                    area: area.upgrade()?,
                    state: state.clone(),
                },
                project: project.clone(),
                player_state: player_state.clone(),
                selection_state: selection_state.clone(),
                preview_focus: preview_focus.clone(),
            })
        }
    }

    pub fn new(
        project: Rc<RefCell<Project>>,
        player_state: SharedPlayerState,
        selection_state: SharedSelectionState,
        preview_focus: SharedPreviewFocus,
        preferences: preferences_store::SharedPreferences,
        media: PreviewMedia,
        mode: Mode,
    ) -> Self {
        let editing = mode == Mode::Edit;
        let inspecting = mode == Mode::Inspect;
        let area = gpu_area();
        area.set_focusable(true);
        let preference = preferences_store::snapshot(&preferences);
        let state = Rc::new(RefCell::new(VideoSurfaceState {
            ebi_inspector: Default::default(),
            presentation: None,
            renderer: None,
            frame: None,
            scope_area: glib::WeakRef::new(),
            scope_pane: Default::default(),
            surface: Surface::new(&selection_state),
            media,
            guides_visible: !inspecting && preference.preview_guides_visible,
            snap_enabled: preference.timeline_magnet == "true",
            snap_radius_px: preference.timeline_snap_radius_px,
            caption_bottom_inset: 0.0,
            caption_font_size: preference.caption_font_size,
            caption_background_color: preference.caption_background_color,
            caption_split_hover: None,
            preview_padding_px: if inspecting {
                0
            } else {
                preference.preview_padding_px
            },
            preview_shadow_size_px: if inspecting {
                0
            } else {
                preference.preview_shadow_size_px
            },
            text_selection_color: preference.text_selection_color,
            preview_upsample_method: preference.preview_upsample_method,
            preview_downsample_method: preference.preview_downsample_method,
            fullscreen: false,
            inspecting,
            zoom_pan_enabled: preference.preview_zoom_pan_enabled,
        }));

        let preview = Self {
            surface: VideoSurface {
                area: area.clone(),
                state: state.clone(),
            },
            project: project.clone(),
            player_state: player_state.clone(),
            selection_state: selection_state.clone(),
            preview_focus: preview_focus.clone(),
        };
        attach_render(
            &area,
            project.clone(),
            player_state.clone(),
            selection_state.clone(),
            preview_focus.clone(),
            state.clone(),
        );
        if editing {
            attach_input(&preview, preferences.clone());
        }
        attach_frame_scheduler(&area, state.clone());
        let resize_state = state.clone();
        area.connect_resize(move |_, _, _| resize_state.borrow().ebi_inspector.dismiss());

        let unrealize_state = state.clone();
        area.connect_unrealize(move |area| {
            area.make_current();
            let mut state = unrealize_state.borrow_mut();
            state.ebi_inspector.dismiss();
            state.media.set_visible(false);
            state.surface.reset_text();
            state.frame = None;
            if let Some(mut renderer) = state.renderer.take() {
                renderer.destroy();
            }
        });
        let map_state = state.clone();
        area.connect_map(move |_| {
            map_state.borrow().media.set_visible(true);
        });
        let unmap_state = state.clone();
        area.connect_unmap(move |area| {
            let mut state = unmap_state.borrow_mut();
            state.ebi_inspector.dismiss();
            state.media.set_visible(false);
            state.surface.reset_text();
            area.set_cursor_from_name(None);
        });
        if editing {
            let selection_area = area.clone();
            let selection_project = project.clone();
            let selection_surface = state.clone();
            let scope_selection = Rc::downgrade(&selection_state);
            selection_state::connect_named(
                &selection_state,
                "preview provider selection",
                move || {
                    let area = selection_area.clone();
                    let project = selection_project.clone();
                    let surface = selection_surface.clone();
                    let scope_selection = scope_selection.clone();
                    glib::idle_add_local_once(move || {
                        surface.borrow().ebi_inspector.dismiss();
                        cancel_provider(&area, &project, &surface, false);
                        let state = surface.borrow();
                        if let Some(selection) = scope_selection.upgrade()
                            && state
                                .scope_area
                                .upgrade()
                                .is_some_and(|scope| scope.is_mapped())
                        {
                            state.media.sync_scope_selection(Some(&selection));
                            state.queue_scope();
                        }
                        area.queue_render();
                    });
                },
            );
            let focus_area = area.clone();
            let focus_project = project.clone();
            let focus_surface = state.clone();
            preview_focus::connect_named(&preview_focus, "preview provider focus", move || {
                focus_surface.borrow().ebi_inspector.dismiss();
                cancel_provider(&focus_area, &focus_project, &focus_surface, false);
                focus_area.set_cursor_from_name(None);
                focus_area.queue_render();
            });
            let inspection_state = state.clone();
            let inspection_area = area.downgrade();
            player_state::connect_while_alive_named(
                &player_state,
                "preview Ebi element inspection",
                move || inspection_area.upgrade().is_some(),
                move |event| {
                    if matches!(event, player_state::PlayerEvent::Project(_))
                        || matches!(event, player_state::PlayerEvent::State(change) if change.position.is_some())
                    {
                        inspection_state.borrow().ebi_inspector.dismiss();
                    }
                },
            );
        }
        let preference_area = area.downgrade();
        let preference_state = Rc::downgrade(&state);
        preferences_store::connect(&preferences, move |preference| {
            let (Some(preference_area), Some(preference_state)) =
                (preference_area.upgrade(), preference_state.upgrade())
            else {
                return;
            };
            let mut state = preference_state.borrow_mut();
            state.ebi_inspector.dismiss();
            state.zoom_pan_enabled = preference.preview_zoom_pan_enabled;
            if !state.zoom_pan_enabled {
                preference_area.set_cursor_from_name(None);
            }
            state.caption_font_size = preference.caption_font_size;
            state.caption_background_color = preference.caption_background_color;
            if !inspecting {
                state.preview_padding_px = preference.preview_padding_px;
                state.preview_shadow_size_px = preference.preview_shadow_size_px;
                state.guides_visible = preference.preview_guides_visible;
            }
            state.text_selection_color = preference.text_selection_color;
            state.preview_upsample_method = preference.preview_upsample_method;
            state.preview_downsample_method = preference.preview_downsample_method;
            state.snap_enabled = preference.timeline_magnet == "true";
            state.snap_radius_px = preference.timeline_snap_radius_px;
            state.surface.invalidate();
            drop(state);
            preference_area.queue_render();
        });
        let style = adw::StyleManager::for_display(&area.display());
        let style_area = area.downgrade();
        let style_handler = style.connect_notify_local(None, move |_, _| {
            if let Some(area) = style_area.upgrade() {
                area.queue_render();
            }
        });
        let style_handler = RefCell::new(Some(style_handler));
        area.connect_destroy(move |_| {
            if let Some(handler) = style_handler.take() {
                style.disconnect(handler);
            }
        });

        preview
    }

    pub(crate) fn can_inspect_ebi(&self) -> bool {
        let project = self.project.borrow();
        !player_state::snapshot(&self.player_state).playing
            && selection_state::focused_video_address(&self.selection_state, &project)
                .and_then(|address| project.video_item(&address))
                .is_some_and(|item| {
                    matches!(item.content, crate::project::VideoItemContent::Ebi(_))
                })
    }

    pub(crate) fn inspect_ebi(&self, point: GlamVec2) {
        ebi_inspector::inspect(self.dispatch(), point);
    }

    fn dispatch(&self) -> ProviderDispatch<'_> {
        ProviderDispatch {
            area: &self.area,
            project: &self.project,
            player_state: &self.player_state,
            selection_state: &self.selection_state,
            preview_focus: &self.preview_focus,
            state: &self.state,
        }
    }

    pub(crate) fn preview_state<T: 'static, R>(
        &self,
        key: PreviewExtensionKey,
        read: impl FnOnce(&T) -> R,
    ) -> R {
        let state = self.surface.state.borrow();
        let value = state
            .surface
            .extension::<T>(key)
            .expect("preview state extension has the wrong type");
        read(value)
    }

    pub(crate) fn update_preview_state<T: 'static, R>(
        &self,
        key: PreviewExtensionKey,
        update: impl FnOnce(&mut T) -> R,
    ) -> R {
        let mut output = None;
        assert!(
            self.surface
                .state
                .borrow_mut()
                .surface
                .update_extension(key, |value: &mut T| output = Some(update(value))),
            "preview state extension has the wrong type"
        );
        self.area.queue_render();
        output.expect("preview state updated")
    }

    pub fn poll_media(&self) -> shrimply_preview_runtime::PreviewMediaUpdate {
        let media = self.surface.state.borrow().media.clone();
        media.poll_with_surface(|apply| apply(&mut self.surface.state.borrow_mut().surface))
    }

    pub(crate) fn present(&self, event: Option<shrimply_preview_runtime::VideoEvent>) {
        use shrimply_preview_runtime::VideoEvent;
        if let Some(event) = event {
            match event {
                VideoEvent::Frame {
                    frame,
                    position,
                    revision,
                    settled,
                    ..
                } => {
                    self.set_frame(frame, position, revision, settled);
                }
                VideoEvent::Clear { size, .. } => {
                    self.clear_frame(size);
                }
                VideoEvent::Manim(_) | VideoEvent::RenderError { .. } | VideoEvent::Error(_) => {
                    unreachable!()
                }
            }
        }
    }

    pub fn toolbar(&self) -> super::preview_toolbar::Presentation {
        self.surface.state.borrow().media.toolbar()
    }

    pub fn set_frame(
        &self,
        frame: CompositedVideoFrame,
        position: Time,
        revision: u64,
        settled: bool,
    ) {
        let mut state = self.surface.state.borrow_mut();
        state.presentation = Some(Presentation {
            position,
            revision,
            settled,
        });
        state.frame = Some(PresentedFrame::Image(frame));
        state.queue_scope();
        drop(state);
        self.area.queue_render();
    }

    pub fn clear_frame(&self, size: CanvasSize) {
        let mut state = self.surface.state.borrow_mut();
        state.ebi_inspector.dismiss();
        state.presentation = None;
        state.frame = Some(PresentedFrame::Clear(size));
        state.queue_scope();
        drop(state);
        self.area.queue_render();
    }
}

impl VideoSurface {
    pub fn widget(&self) -> &gtk::GLArea {
        &self.area
    }

    pub fn has_frame(&self) -> bool {
        self.state.borrow().frame.is_some()
    }

    pub fn current_frame_texture(&self) -> Result<Option<gdk::Texture>, String> {
        let state = self.state.borrow();
        let RgbaFrame {
            width,
            height,
            pixels,
        } = match &state.frame {
            Some(PresentedFrame::Image(frame)) => frame.capture_rgba()?,
            Some(PresentedFrame::Clear(size)) => RgbaFrame::transparent(*size),
            None => return Ok(None),
        };
        let stride = width as usize * std::mem::size_of::<u32>();
        Ok(Some(
            gdk::MemoryTexture::new(
                width,
                height,
                gdk::MemoryFormat::R8g8b8a8,
                &glib::Bytes::from_owned(pixels),
                stride,
            )
            .upcast(),
        ))
    }

    pub fn set_caption_bottom_inset(&self, inset: f32) {
        self.state.borrow_mut().caption_bottom_inset = inset.max(0.0);
        self.area.queue_render();
    }

    pub fn set_fullscreen(&self, fullscreen: bool) {
        let mut state = self.state.borrow_mut();
        state.ebi_inspector.dismiss();
        state.fullscreen = fullscreen;
        drop(state);
        self.area.queue_render();
    }
}

fn attach_render(
    area: &gtk::GLArea,
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    selection_state: SharedSelectionState,
    preview_focus: SharedPreviewFocus,
    state: Rc<RefCell<VideoSurfaceState>>,
) {
    area.connect_render(move |area, _| {
        if let Some(error) = area.error() {
            tracing::error!("Video GLArea error: {error}");
            return glib::Propagation::Stop;
        }
        let surface_scale = area.scale_factor().max(1) as f32;
        let surface_px = IVec2::new(
            (area.width().max(1) as f32 * surface_scale) as i32,
            (area.height().max(1) as f32 * surface_scale) as i32,
        );
        let project = project.borrow();
        let clock = current_clock(&player_state);
        let focused_video = selection_state::focused_video_address(&selection_state, &project);
        let focused_caption = selection_state::focused_item_address(&selection_state, &project)
            .filter(|address| project.caption_item(address).is_some());
        let mut state = state.borrow_mut();
        if state.renderer.is_none() {
            match VideoRenderer::new() {
                Ok(renderer) => {
                    state.renderer = Some(renderer);
                    state.queue_scope();
                }
                Err(error) => {
                    tracing::error!("Could not initialize preview renderer: {error}");
                    return glib::Propagation::Stop;
                }
            }
        }
        state.sync_focus(&preview_focus);
        let configuration = state.configuration(area);
        if let Err(error) =
            state
                .surface
                .ensure_readonly(&project, focused_video.as_ref(), clock, configuration)
        {
            tracing::error!(%error, "Could not prepare preview provider");
            return glib::Propagation::Stop;
        }
        let exclusion = state.surface.exclusion_update();
        state.media.sync_exclusion(exclusion);
        let layout = state.surface.layout(&project, configuration);
        let background_color = shrimply_preview_runtime::background_color(
            geometry::theme_window_color(area),
            state.fullscreen,
        );
        let captions = CaptionAppearance {
            preview_rect: layout.surface_rect,
            font_size: state.caption_font_size,
            background_color: state.caption_background_color,
            bottom_inset: state.caption_bottom_inset,
        };
        let caption_split_hover = focused_caption.as_ref().zip(state.caption_split_hover);
        let appearance = Appearance {
            content_rect: layout.viewport.content_rect,
            clip_rect: layout.clip_rect,
            shadow_size_px: state.preview_shadow_size_px,
            background_color,
            upsample_method: state.preview_upsample_method,
            downsample_method: state.preview_downsample_method,
        };
        let ebi_inspector = state.ebi_inspector.clone();
        let inspecting = state.inspecting;
        let highlight = state
            .scope_area
            .upgrade()
            .filter(|area| area.is_mapped())
            .and_then(|area| {
                let pane = state.scope_pane.upgrade()?;
                pane.borrow().highlight(
                    state
                        .frame
                        .as_ref()
                        .and_then(PresentedFrame::image)
                        .map(|frame| frame.ebi_sources.as_ref()),
                    area.height() as f32,
                )
            });
        let VideoSurfaceState {
            renderer,
            frame,
            surface,
            ..
        } = &mut *state;
        let frame = frame.as_ref().and_then(PresentedFrame::image);
        let ebi_sources = frame.map(|frame| frame.ebi_sources.clone());
        let result = renderer
            .as_mut()
            .expect("preview renderer was initialized")
            .render(surface_px, surface_scale, frame, appearance, |canvas| {
                if !inspecting
                    && let Err(error) = surface.draw_overlay(
                        canvas,
                        &project,
                        focused_video.as_ref(),
                        clock,
                        configuration,
                        captions,
                        caption_split_hover,
                        |canvas| {
                            ebi_inspector.draw(canvas, ebi_sources.as_deref());
                            shrimply_preview_runtime::scopes::draw_highlight(
                                canvas,
                                highlight,
                                layout.viewport.canvas_to_screen,
                                layout.clip_rect,
                            );
                        },
                    )
                {
                    tracing::error!(%error, "Could not draw preview overlay");
                }
            });
        if let Err(error) = result {
            tracing::error!("Could not render video preview: {error}");
        }
        glib::Propagation::Stop
    });
}

#[derive(Clone, Copy)]
struct ProviderDispatch<'a> {
    area: &'a gtk::GLArea,
    project: &'a Rc<RefCell<Project>>,
    player_state: &'a SharedPlayerState,
    selection_state: &'a SharedSelectionState,
    preview_focus: &'a SharedPreviewFocus,
    state: &'a Rc<RefCell<VideoSurfaceState>>,
}

impl ProviderDispatch<'_> {
    fn clock(&self) -> Clock {
        current_clock(self.player_state)
    }
}

fn current_clock(player_state: &SharedPlayerState) -> Clock {
    let player = player_state::snapshot(player_state);
    Clock {
        revision: player.revision,
        position: player.position,
        moving: player.playing || player.scrubbing,
    }
}

fn dispatch_pointer(surface: ProviderDispatch<'_>, event: PointerEvent<'_>) -> PreviewResponse {
    let clock = surface.clock();
    let response = {
        let mut project = surface.project.borrow_mut();
        let mut state = surface.state.borrow_mut();
        let selected = selection_state::focused_video_address(surface.selection_state, &project);
        let config = state.configuration(surface.area);
        state.sync_focus(surface.preview_focus);
        let result = state
            .surface
            .pointer(&mut project, selected.as_ref(), clock, config, event);
        match result {
            Ok(response) => response,
            Err(error) => {
                tracing::error!(%error, "Could not dispatch preview pointer event");
                return PreviewResponse::IGNORED;
            }
        }
    };
    if response.redraw && surface.state.borrow().surface.navigation_active() {
        surface.state.borrow().ebi_inspector.dismiss();
    }
    apply_response(surface.area, surface.state, response);
    response
}

fn dispatch_keyboard(surface: ProviderDispatch<'_>, event: KeyboardEvent) -> PreviewResponse {
    let clock = surface.clock();
    let response = {
        let mut project = surface.project.borrow_mut();
        let mut state = surface.state.borrow_mut();
        let selected = selection_state::focused_video_address(surface.selection_state, &project);
        let config = state.configuration(surface.area);
        state.sync_focus(surface.preview_focus);
        let result = state
            .surface
            .keyboard(&mut project, selected.as_ref(), clock, config, event);
        match result {
            Ok(response) => response,
            Err(error) => {
                tracing::error!(%error, "Could not dispatch preview keyboard event");
                return PreviewResponse::IGNORED;
            }
        }
    };
    apply_response(surface.area, surface.state, response);
    response
}

fn cancel_provider(
    area: &gtk::GLArea,
    project: &Rc<RefCell<Project>>,
    state: &Rc<RefCell<VideoSurfaceState>>,
    teardown: bool,
) {
    let response = {
        let mut project = project.borrow_mut();
        let mut state = state.borrow_mut();
        state.surface.cancel_with(&mut project, teardown)
    };
    apply_response(area, state, response);
}

fn attach_input(preview: &PreviewController, preferences: preferences_store::SharedPreferences) {
    let area = preview.widget();
    let project = preview.project.clone();
    let player_state = preview.player_state.clone();
    let selection_state = preview.selection_state.clone();
    let preview_focus = preview.preview_focus.clone();
    let state = preview.surface.state.clone();
    let sequence_button = Rc::new(Cell::new(0));
    let sequence_origin = Rc::new(Cell::new(None::<PointerSample>));
    let sequence_moved = Rc::new(Cell::new(false));
    let sequence_inspect = Rc::new(Cell::new(false));
    let click_count = Rc::new(Cell::new(1));
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let captured_count = click_count.clone();
    click.connect_pressed(move |_, count, _, _| captured_count.set(count as u32));
    area.add_controller(click);
    touch::attach(preview);
    let caption_hover = Cell::new(false);

    let motion = gtk::EventControllerMotion::new();
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        motion.connect_motion(move |source, x, y| {
            let position = GlamVec2::new(x as f32, y as f32);
            if !state.borrow().surface.is_idle() {
                if state.borrow_mut().caption_split_hover.take().is_some() {
                    area.queue_render();
                }
                return;
            }
            let dispatch = ProviderDispatch {
                area: &area,
                project: &project,
                player_state: &player_state,
                selection_state: &selection_state,
                preview_focus: &preview_focus,
                state: &state,
            };
            let split_active = caption_split_at_pointer(
                &area,
                &project,
                &player_state,
                &selection_state,
                &state,
                position,
            )
            .is_some();
            if split_active {
                if state.borrow().caption_split_hover != Some(position) {
                    state.borrow_mut().caption_split_hover = Some(position);
                    area.queue_render();
                }
                caption_hover.set(true);
                area.set_cursor_from_name(Some("text"));
                return;
            }
            if state.borrow_mut().caption_split_hover.take().is_some() {
                area.queue_render();
            }
            if caption_hover.replace(false) {
                area.set_cursor_from_name(None);
            }
            dispatch_pointer(
                dispatch,
                PointerEvent::Hover(pointer_input(source, position, 0)),
            );
        });
    }
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        motion.connect_leave(move |_| {
            if state.borrow_mut().caption_split_hover.take().is_some() {
                area.queue_render();
            }
            if !state.borrow().surface.is_idle() {
                return;
            }
            dispatch_pointer(
                ProviderDispatch {
                    area: &area,
                    project: &project,
                    player_state: &player_state,
                    selection_state: &selection_state,
                    preview_focus: &preview_focus,
                    state: &state,
                },
                PointerEvent::Leave,
            );
            area.set_cursor_from_name(None);
        });
    }
    area.add_controller(motion);

    let pointer = gtk::GestureStylus::new();
    pointer.set_button(0);
    pointer.set_stylus_only(false);
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        let sequence_button = sequence_button.clone();
        let sequence_origin = sequence_origin.clone();
        let sequence_moved = sequence_moved.clone();
        let sequence_inspect = sequence_inspect.clone();
        pointer.connect_down(move |source, x, y| {
            let button = source.current_button();
            if (!state.borrow().surface.is_idle() && button == 2)
                || state.borrow().surface.navigation_active()
            {
                return;
            }
            area.grab_focus();
            state.borrow().ebi_inspector.dismiss();
            sequence_button.set(button);
            let mut input = pointer_input(source, GlamVec2::new(x as f32, y as f32), button);
            input.click_count = click_count.replace(1);
            sequence_origin.set(Some(input.sample));
            sequence_moved.set(false);
            sequence_inspect.set(false);
            let dispatch = ProviderDispatch {
                area: &area,
                project: &project,
                player_state: &player_state,
                selection_state: &selection_state,
                preview_focus: &preview_focus,
                state: &state,
            };
            if button == 1
                && split_caption_at_pointer(
                    &area,
                    &project,
                    &player_state,
                    &selection_state,
                    &state,
                    input.sample.position,
                )
            {
                return;
            }
            let response = dispatch_pointer(dispatch, PointerEvent::Begin(input));
            if button == 1
                && input.modifiers == Modifiers::NONE
                && !state.borrow().surface.selecting_text()
                && !player_state::snapshot(&player_state).playing
            {
                let project = project.borrow();
                let state = state.borrow();
                sequence_inspect.set(
                    selection_state::focused_video_address(&selection_state, &project)
                        .and_then(|address| project.video_item(&address))
                        .is_some_and(|item| {
                            matches!(item.content, crate::project::VideoItemContent::Ebi(_))
                                && state.surface.provider().is_none_or(|provider| {
                                    provider.target == item.default_preview_target()
                                })
                        }),
                );
            }
            if response.handled && (button == 2 || state.borrow().surface.selecting_text()) {
                source.set_state(gtk::EventSequenceState::Claimed);
            }
        });
    }
    let update_pointer = {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        let sequence_button = sequence_button.clone();
        let sequence_origin = sequence_origin.clone();
        let sequence_moved = sequence_moved.clone();
        let sequence_inspect = sequence_inspect.clone();
        move |source: &gtk::GestureStylus, x: f64, y: f64| {
            let input = pointer_input(
                source,
                GlamVec2::new(x as f32, y as f32),
                sequence_button.get(),
            );
            let dispatch = ProviderDispatch {
                area: &area,
                project: &project,
                player_state: &player_state,
                selection_state: &selection_state,
                preview_focus: &preview_focus,
                state: &state,
            };
            if state.borrow().surface.navigation_active() {
                dispatch_pointer(dispatch, PointerEvent::Hover(input));
                return;
            }
            let mut samples = pointer_backlog(source);
            if samples.last().copied() != Some(input.sample) {
                samples.push(input.sample);
            }
            let drag_threshold = !sequence_moved.get() && sequence_inspect.get();
            let changed = sequence_origin.get().is_some_and(|origin| {
                samples
                    .iter()
                    .any(|sample| pointer_sample_changed(&area, *sample, origin, drag_threshold))
            });
            if !changed {
                return;
            }
            sequence_moved.set(true);
            dispatch_pointer(
                dispatch,
                PointerEvent::Samples {
                    input,
                    samples: &samples,
                },
            );
        }
    };
    pointer.connect_motion(update_pointer.clone());
    let proximity_state = state.clone();
    pointer.connect_proximity(move |source, x, y| {
        if proximity_state.borrow().surface.navigation_active() {
            update_pointer(source, x, y);
        }
    });
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        let sequence_button = sequence_button.clone();
        let sequence_origin = sequence_origin.clone();
        let sequence_moved = sequence_moved.clone();
        let sequence_inspect = sequence_inspect.clone();
        pointer.connect_up(move |source, x, y| {
            let input = pointer_input(
                source,
                GlamVec2::new(x as f32, y as f32),
                sequence_button.get(),
            );
            let dispatch = ProviderDispatch {
                area: &area,
                project: &project,
                player_state: &player_state,
                selection_state: &selection_state,
                preview_focus: &preview_focus,
                state: &state,
            };
            let mut samples = pointer_backlog(source);
            let drag_threshold = !sequence_moved.get() && sequence_inspect.get();
            if sequence_origin.get().is_some_and(|origin| {
                samples
                    .iter()
                    .chain(std::iter::once(&input.sample))
                    .any(|sample| pointer_sample_changed(&area, *sample, origin, drag_threshold))
            }) {
                sequence_moved.set(true);
            }
            let was_guide = state.borrow().surface.guides_active();
            if !was_guide && sequence_moved.get() && !samples.is_empty() {
                if samples.last().copied() != Some(input.sample) {
                    samples.push(input.sample);
                }
                dispatch_pointer(
                    dispatch,
                    PointerEvent::Samples {
                        input,
                        samples: &samples,
                    },
                );
            }
            let provider_input = if !was_guide && sequence_inspect.get() && !sequence_moved.get() {
                PointerInput {
                    sample: sequence_origin
                        .get()
                        .expect("inspection press has an origin"),
                    ..input
                }
            } else {
                input
            };
            dispatch_pointer(dispatch, PointerEvent::End(provider_input));
            if !was_guide
                && sequence_inspect.get()
                && !sequence_moved.get()
                && input.modifiers == Modifiers::NONE
            {
                ebi_inspector::inspect(dispatch, input.sample.position);
            }
            sequence_button.set(0);
            sequence_origin.set(None);
            sequence_moved.set(false);
            area.set_cursor_from_name(None);
        });
    }
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        pointer.connect_cancel(move |_, _| {
            let dispatch = ProviderDispatch {
                area: &area,
                project: &project,
                player_state: &player_state,
                selection_state: &selection_state,
                preview_focus: &preview_focus,
                state: &state,
            };
            dispatch_pointer(dispatch, PointerEvent::Cancel);
            sequence_button.set(0);
            sequence_origin.set(None);
            sequence_moved.set(false);
            area.set_cursor_from_name(None);
        });
    }
    area.add_controller(pointer);

    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        scroll.connect_scroll(move |source, dx, dy| {
            let position = source
                .current_event()
                .and_then(|event| event.position())
                .map_or_else(
                    || GlamVec2::new(area.width() as f32 * 0.5, area.height() as f32 * 0.5),
                    |(x, y)| {
                        let native = area.native().expect("preview must have a native surface");
                        let (offset_x, offset_y) = native.surface_transform();
                        let native_widget = native
                            .dynamic_cast::<gtk::Widget>()
                            .expect("native surface must be a widget");
                        native_widget
                            .compute_point(
                                &area,
                                &gtk::graphene::Point::new(
                                    (x - offset_x) as f32,
                                    (y - offset_y) as f32,
                                ),
                            )
                            .map(|point| GlamVec2::new(point.x(), point.y()))
                            .expect("preview must share its native coordinate space")
                    },
                );
            let delta = shrimply_preview_provider_nori::math::preview_scroll_delta(
                GlamVec2::new(dx as f32, dy as f32),
                source.unit() == gdk::ScrollUnit::Surface,
                state.borrow().zoom_pan_enabled,
            );
            let response = dispatch_pointer(
                ProviderDispatch {
                    area: &area,
                    project: &project,
                    player_state: &player_state,
                    selection_state: &selection_state,
                    preview_focus: &preview_focus,
                    state: &state,
                },
                PointerEvent::Scroll {
                    input: pointer_input(source, position, 0),
                    delta,
                },
            );
            if response.handled {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    area.add_controller(scroll);

    let key = gtk::EventControllerKey::new();
    {
        let area = area.clone();
        let project = project.clone();
        let player_state = player_state.clone();
        let selection_state = selection_state.clone();
        let preview_focus = preview_focus.clone();
        let state = state.clone();
        key.connect_key_pressed(move |_, key, _, modifiers| {
            let dispatch = ProviderDispatch {
                area: &area,
                project: &project,
                player_state: &player_state,
                selection_state: &selection_state,
                preview_focus: &preview_focus,
                state: &state,
            };
            let event = keyboard_event(key, KeyState::Pressed, modifiers);
            if shrimply_components_gtk::shortcuts::chord(key, modifiers).is_some_and(|chord| {
                use preferences_store::shortcuts::{self, Command, Platform, Scope};
                shortcuts::resolve(&preferences, Scope::Preview, Platform::Gtk, chord)
                    == Some(Command::CopyPreviewText)
            }) && dispatch.copy_ocr_selection()
            {
                return glib::Propagation::Stop;
            }
            let response = dispatch_keyboard(dispatch, event);
            if response.handled {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    {
        let area = area.clone();
        key.connect_key_released(move |_, key, _, modifiers| {
            dispatch_keyboard(
                ProviderDispatch {
                    area: &area,
                    project: &project,
                    player_state: &player_state,
                    selection_state: &selection_state,
                    preview_focus: &preview_focus,
                    state: &state,
                },
                keyboard_event(key, KeyState::Released, modifiers),
            );
        });
    }
    area.add_controller(key);
}

fn pointer_input(
    controller: &impl IsA<gtk::EventController>,
    position: GlamVec2,
    button: u32,
) -> PointerInput {
    let event = controller.current_event();
    let time_millis = event.as_ref().map_or(0, |event| event.time());
    let tool = event
        .as_ref()
        .and_then(|event| event.device_tool())
        .map_or_else(
            || match event
                .as_ref()
                .and_then(|event| event.device())
                .map(|device| device.source())
            {
                Some(gdk::InputSource::Pen) => PointerTool::Pen,
                Some(gdk::InputSource::Touchscreen) => PointerTool::Touch,
                _ => PointerTool::Mouse,
            },
            |tool| match tool.tool_type() {
                gdk::DeviceToolType::Eraser => PointerTool::Eraser,
                gdk::DeviceToolType::Mouse => PointerTool::Mouse,
                _ => PointerTool::Pen,
            },
        );
    let pressure = event
        .as_ref()
        .and_then(|event| event.axis(gdk::AxisUse::Pressure))
        .map(|value| value as f32);
    let tilt = event.as_ref().and_then(|event| {
        Some(GlamVec2::new(
            event.axis(gdk::AxisUse::Xtilt)? as f32,
            event.axis(gdk::AxisUse::Ytilt)? as f32,
        ))
    });
    PointerInput {
        sample: PointerSample {
            position,
            pressure,
            tilt,
            time_millis,
        },
        tool,
        button: match button {
            1 => PointerButton::Primary,
            2 => PointerButton::Middle,
            3 => PointerButton::Secondary,
            button => PointerButton::Other(button),
        },
        modifiers: preview_modifiers(controller.current_event_state()),
        click_count: 1,
    }
}

fn pointer_backlog(pointer: &gtk::GestureStylus) -> Vec<PointerSample> {
    const X: usize = gdk::ffi::GDK_AXIS_X as usize;
    const Y: usize = gdk::ffi::GDK_AXIS_Y as usize;
    const PRESSURE: usize = gdk::ffi::GDK_AXIS_PRESSURE as usize;
    const X_TILT: usize = gdk::ffi::GDK_AXIS_XTILT as usize;
    const Y_TILT: usize = gdk::ffi::GDK_AXIS_YTILT as usize;

    pointer
        .backlog()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|coord| {
            let flags = coord.flags();
            if !flags.contains(gdk::AxisFlags::X | gdk::AxisFlags::Y) {
                return None;
            }
            let axes = coord.axes();
            Some(PointerSample {
                position: GlamVec2::new(axes[X] as f32, axes[Y] as f32),
                pressure: flags
                    .contains(gdk::AxisFlags::PRESSURE)
                    .then(|| axes[PRESSURE] as f32),
                tilt: flags
                    .contains(gdk::AxisFlags::XTILT | gdk::AxisFlags::YTILT)
                    .then(|| GlamVec2::new(axes[X_TILT] as f32, axes[Y_TILT] as f32)),
                time_millis: coord.time(),
            })
        })
        .collect()
}

fn pointer_sample_changed(
    area: &gtk::GLArea,
    sample: PointerSample,
    previous: PointerSample,
    inspecting: bool,
) -> bool {
    if inspecting {
        area.drag_check_threshold(
            previous.position.x.round() as i32,
            previous.position.y.round() as i32,
            sample.position.x.round() as i32,
            sample.position.y.round() as i32,
        )
    } else {
        sample.position != previous.position
            || sample.pressure != previous.pressure
            || sample.tilt != previous.tilt
    }
}

fn keyboard_event(key: gdk::Key, state: KeyState, modifiers: gdk::ModifierType) -> KeyboardEvent {
    KeyboardEvent {
        key: match key {
            gdk::Key::BackSpace => Key::Backspace,
            gdk::Key::Delete | gdk::Key::KP_Delete => Key::Delete,
            gdk::Key::Escape => Key::Escape,
            gdk::Key::Return | gdk::Key::KP_Enter => Key::Enter,
            gdk::Key::space => Key::Space,
            gdk::Key::Tab => Key::Tab,
            gdk::Key::Control_L | gdk::Key::Control_R => Key::Control,
            gdk::Key::Shift_L | gdk::Key::Shift_R => Key::Shift,
            gdk::Key::Alt_L | gdk::Key::Alt_R => Key::Alt,
            key => key.to_unicode().map_or(Key::Unknown, Key::Character),
        },
        state,
        repeat: false,
        modifiers: preview_modifiers(modifiers),
    }
}

fn preview_modifiers(modifiers: gdk::ModifierType) -> Modifiers {
    let mut result = Modifiers::NONE;
    if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
        result |= Modifiers::SHIFT;
    }
    if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
        result |= Modifiers::CONTROL;
    }
    if modifiers.contains(gdk::ModifierType::ALT_MASK) {
        result |= Modifiers::ALT;
    }
    if modifiers.contains(gdk::ModifierType::SUPER_MASK) {
        result |= Modifiers::META;
    }
    result
}
