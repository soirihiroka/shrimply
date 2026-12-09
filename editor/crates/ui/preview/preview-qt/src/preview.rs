use super::*;
use shrimply_editor_state::preview_focus::{self, SharedPreviewFocus};
use shrimply_paint_edit_nori::{PAINT_PREVIEW_STATE, PaintPreviewMode, PaintPreviewState};
use shrimply_preview_provider_nori::{
    Cursor, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent, PointerInput,
    PointerSample, PointerTool, PreviewResponse,
};
use shrimply_preview_runtime::scopes::{Mode, Pane, Viewport};
use shrimply_preview_runtime::surface::{Clock, Configuration, Surface};
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use std::cell::Cell;

pub struct ToolkitPreview {
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    selection_state: SharedSelectionState,
    preview_focus: SharedPreviewFocus,
    preferences: preferences_store::SharedPreferences,
    media: PreviewMedia,
    audio_player: Rc<AudioPlayer>,
    renderer: Option<renderer::ToolkitPreviewRenderer>,
    surface: Surface,
    frame: Option<CompositedVideoFrame>,
    fullscreen: bool,
    scopes_visible: bool,
    scopes: Pane,
    scopes_changed: bool,
    scope_height: f32,
    provider_invalidated: Rc<Cell<bool>>,
}

impl ToolkitPreview {
    pub fn new(
        project: Rc<RefCell<Project>>,
        player_state: SharedPlayerState,
        selection_state: SharedSelectionState,
        preview_focus: SharedPreviewFocus,
        playback_performance: playback_performance::SharedCollector,
        preferences: preferences_store::SharedPreferences,
        audio_player: Rc<AudioPlayer>,
    ) -> Result<Self, String> {
        let media = PreviewMedia::new(
            project.clone(),
            player_state.clone(),
            Some(playback_performance),
            preferences.clone(),
            false,
            shrimply_preview_runtime::spawn_worker,
        );
        let provider_invalidated = Rc::new(Cell::new(false));
        let selection_invalidated = provider_invalidated.clone();
        selection_state::connect_named(
            &selection_state,
            "Qt preview provider selection",
            move || selection_invalidated.set(true),
        );
        let focus_invalidated = provider_invalidated.clone();
        preview_focus::connect_named(&preview_focus, "Qt preview provider focus", move || {
            focus_invalidated.set(true);
        });
        let surface = Surface::new(&selection_state);
        Ok(Self {
            project,
            player_state,
            selection_state,
            preview_focus,
            preferences,
            media,
            audio_player,
            renderer: None,
            surface,
            frame: None,
            fullscreen: false,
            scopes_visible: false,
            scopes: Pane::default(),
            scopes_changed: false,
            scope_height: 0.0,
            provider_invalidated,
        })
    }

    fn configuration(
        &self,
        preferences: &preferences_store::PreferencesSnapshot,
        size: panko::Vec2,
    ) -> Configuration {
        Configuration {
            size,
            padding: preferences.preview_padding_px,
            guides_visible: preferences.preview_guides_visible,
            fullscreen: self.fullscreen,
            snap_enabled: preferences.timeline_magnet == "true",
            snap_radius: preferences.timeline_snap_radius_px as f32,
            navigation_enabled: preferences.preview_zoom_pan_enabled,
            text_selection_color: preferences.text_selection_color,
        }
    }

    fn clock(&self) -> Clock {
        let snapshot = player_state::snapshot(&self.player_state);
        Clock {
            revision: snapshot.revision,
            position: snapshot.position,
            moving: snapshot.playing || snapshot.scrubbing,
        }
    }

    fn sync_focus(&mut self) {
        self.surface.focus(
            preview_focus::snapshot(&self.preview_focus)
                .map(|focused| (focused.item, focused.target)),
        );
    }

    fn prepare_invalidation(&mut self) {
        if self.provider_invalidated.replace(false) {
            self.media
                .sync_scope_selection(self.scopes_visible.then_some(&self.selection_state));
            if self.surface.active() {
                self.pointer_cancel();
            }
            self.surface.invalidate();
        }
    }

    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        pixels_per_point: f32,
        background_color: Color,
        fullscreen: bool,
        scopes_visible: bool,
    ) -> Result<(), String> {
        self.fullscreen = fullscreen;
        if self.scopes_visible != scopes_visible {
            self.scopes_visible = scopes_visible;
            self.media
                .sync_scope_selection(scopes_visible.then_some(&self.selection_state));
            if !scopes_visible {
                self.scopes.suspend();
            }
        }
        self.prepare_invalidation();
        let background_color =
            shrimply_preview_runtime::background_color(background_color, fullscreen);
        let media = self.media.clone();
        let update = media.poll_with_surface(|apply| apply(&mut self.surface));
        assert!(update.running, "video compositor stopped unexpectedly");
        match update.visual {
            Some(VideoEvent::Frame { frame, .. }) => self.frame = Some(frame),
            Some(VideoEvent::Clear { .. }) => self.frame = None,
            Some(_) => unreachable!(),
            None => {}
        }
        if scopes_visible {
            self.sync_scopes();
        }
        if self.renderer.is_none() {
            self.renderer = Some(renderer::ToolkitPreviewRenderer::new()?);
        }
        self.sync_focus();
        let clock = self.clock();
        let project_handle = self.project.clone();
        let project = project_handle.borrow();
        let selected = selection_state::focused_video_address(&self.selection_state, &project);
        let preferences = preferences_store::snapshot(&self.preferences);
        let surface_px = panko::IVec2::new(width.max(1) as i32, height.max(1) as i32);
        let scale = pixels_per_point.max(1.0);
        let logical_surface =
            panko::vec2(width.max(1) as f32 / scale, height.max(1) as f32 / scale);
        let configuration = self.configuration(&preferences, logical_surface);
        self.surface
            .ensure_readonly(&project, selected.as_ref(), clock, configuration)?;
        self.media.sync_exclusion(self.surface.exclusion_update());
        let layout = self.surface.layout(&project, configuration);
        let appearance = Appearance {
            content_rect: layout.viewport.content_rect,
            clip_rect: layout.clip_rect,
            shadow_size_px: preferences.preview_shadow_size_px,
            background_color,
            upsample_method: preferences.preview_upsample_method,
            downsample_method: preferences.preview_downsample_method,
        };
        let captions = CaptionAppearance {
            preview_rect: layout.surface_rect,
            font_size: preferences.caption_font_size,
            background_color: preferences.caption_background_color,
            bottom_inset: 0.0,
        };
        let highlight = if scopes_visible {
            self.scopes.highlight(
                self.frame.as_ref().map(|frame| frame.ebi_sources.as_ref()),
                self.scope_height,
            )
        } else {
            None
        };
        let mut draw_result = Ok(());
        let Self {
            renderer,
            surface,
            frame,
            ..
        } = self;
        renderer
            .as_mut()
            .expect("toolkit preview renderer was initialized")
            .render(
                frame.as_ref(),
                surface_px,
                pixels_per_point,
                appearance,
                |canvas| {
                    draw_result = surface.draw_overlay(
                        canvas,
                        &project,
                        selected.as_ref(),
                        clock,
                        configuration,
                        captions,
                        None,
                        |canvas| {
                            shrimply_preview_runtime::scopes::draw_highlight(
                                canvas,
                                highlight,
                                layout.viewport.canvas_to_screen,
                                layout.clip_rect,
                            );
                        },
                    );
                },
            )?;
        draw_result
    }

    fn apply_provider_response(&mut self, response: PreviewResponse) {
        let media = self.media.clone();
        let _ = media.apply_interaction(&response, |apply| apply(&mut self.surface));
    }

    fn dispatch_pointer(&mut self, size: panko::Vec2, event: PointerEvent<'_>) -> PreviewResponse {
        if !size.is_finite() || size.min_element() <= 0.0 {
            return PreviewResponse::IGNORED;
        }
        self.prepare_invalidation();
        self.sync_focus();
        let clock = self.clock();
        let preferences = preferences_store::snapshot(&self.preferences);
        let configuration = self.configuration(&preferences, size);
        let project_handle = self.project.clone();
        let mut project = project_handle.borrow_mut();
        let selected = selection_state::focused_video_address(&self.selection_state, &project);
        let response =
            match self
                .surface
                .pointer(&mut project, selected.as_ref(), clock, configuration, event)
            {
                Ok(response) => response,
                Err(error) => {
                    tracing::error!(%error, "could not handle Qt preview pointer event");
                    return PreviewResponse::IGNORED;
                }
            };
        drop(project);
        self.apply_provider_response(response);
        response
    }

    pub fn destroy(&mut self) {
        self.pointer_cancel();
        self.media.stop();
        self.audio_player.stop();
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.destroy();
        }
        self.renderer = None;
    }

    fn sync_scopes(&mut self) {
        self.scopes_changed |= self.scopes.sync(
            &self.project.borrow(),
            &self.selection_state,
            player_state::snapshot(&self.player_state),
            self.frame.as_ref().map(|frame| frame.ebi_sources.as_ref()),
        );
    }

    pub(crate) fn scope_menu(
        &mut self,
    ) -> (Option<shrimply_preview_runtime::scopes::Context>, Mode) {
        self.sync_scopes();
        self.scopes.menu()
    }

    pub(crate) fn select_scope(&mut self, mode: Mode) {
        self.scopes.select(mode);
        self.scopes_changed = true;
    }

    pub(crate) fn scope_hover(&mut self, offset: Option<f32>, height: f32) -> bool {
        self.scope_height = height;
        let changed = self.scopes.hover(offset, height);
        self.scopes_changed |= changed;
        changed
    }

    pub(crate) fn scope_input(&mut self, offset: f32, height: f32, click: bool) -> bool {
        let handled = if click {
            self.scopes.toggle(offset, height)
        } else {
            self.scopes.scroll(offset, height)
        };
        self.scopes_changed |= handled;
        handled
    }

    pub(crate) fn scope_needs_render(&self) -> bool {
        self.scopes_changed
            || self.scopes.pending()
            || self.scopes.menu().1.rgb().is_some()
                && self.renderer.as_ref().is_none_or(|renderer| {
                    renderer.scope_needs_render(
                        self.frame.as_ref(),
                        self.media.scope_target().as_deref(),
                    )
                })
    }

    pub(crate) fn render_scope(&mut self, viewport: Viewport) -> Result<(), String> {
        if self.renderer.is_none() {
            self.renderer = Some(renderer::ToolkitPreviewRenderer::new()?);
        }
        self.sync_scopes();
        self.scope_height = viewport.size[1] as f32 / viewport.scale.max(1.0);
        self.scopes_changed = false;
        self.renderer
            .as_mut()
            .expect("initialized Qt preview renderer")
            .render_scope(
                viewport,
                self.frame.as_ref(),
                self.media.scope_target().as_deref(),
                &self.scopes,
            )
    }

    pub fn toolbar(&self) -> toolbar::Presentation {
        self.media.toolbar()
    }

    pub fn text_selection_toolbar(&self) -> toolbar::TextSelection {
        self.media.text_selection_toolbar()
    }

    pub fn set_text_selection_enabled(&self, enabled: bool) {
        preferences_store::set_preview_ocr_enabled(&self.preferences, enabled);
    }

    pub fn select_text_context(&mut self, size: panko::Vec2, point: panko::Vec2) -> bool {
        let clock = self.clock();
        let preferences = preferences_store::snapshot(&self.preferences);
        let configuration = self.configuration(&preferences, size);
        let layout = self.surface.layout(&self.project.borrow(), configuration);
        self.surface.select_text_context(clock, layout, point)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.surface.recognized_text(self.clock())?.text()
    }

    pub fn clear_text_selection(&mut self) {
        self.surface.clear_text_selection();
    }

    pub fn create_text_selection(&self) -> Result<(), String> {
        let items = self.media.insert_text_highlights(&self.surface)?;
        self.media
            .select_text_highlights(&self.selection_state, items);
        Ok(())
    }

    pub fn guides_visible(&self) -> bool {
        preferences_store::snapshot(&self.preferences).preview_guides_visible
    }

    pub fn set_guides_visible(&self, visible: bool) {
        preferences_store::set_preview_guides_visible(&self.preferences, visible);
    }

    fn paint_state<R>(&self, read: impl FnOnce(&PaintPreviewState) -> R) -> R {
        read(
            self.surface
                .extension::<PaintPreviewState>(PAINT_PREVIEW_STATE)
                .expect("Qt paint preview state is missing"),
        )
    }

    fn update_paint_state(&mut self, update: impl FnOnce(&mut PaintPreviewState)) {
        assert!(
            self.surface.update_extension(PAINT_PREVIEW_STATE, update),
            "Qt paint preview state is missing"
        );
    }

    pub fn pen_tool_active(&self) -> bool {
        self.paint_state(|state| state.mode == PaintPreviewMode::Pen && !state.eraser)
    }

    pub fn fill_tool_active(&self) -> bool {
        self.paint_state(|state| state.mode == PaintPreviewMode::Fill)
    }

    pub fn transform_tool_active(&self) -> bool {
        self.paint_state(|state| state.mode == PaintPreviewMode::StrokeTransform)
    }

    pub fn eraser_tool_active(&self) -> bool {
        self.paint_state(|state| state.eraser)
    }

    pub fn select_pen_tool(&mut self) {
        self.update_paint_state(|state| {
            state.set_eraser(false);
            state.set_mode(PaintPreviewMode::Pen);
        });
    }

    pub fn select_fill_tool(&mut self) {
        self.update_paint_state(|state| {
            state.set_eraser(false);
            state.set_mode(PaintPreviewMode::Fill);
        });
    }

    pub fn select_transform_tool(&mut self) {
        self.update_paint_state(|state| state.set_mode(PaintPreviewMode::StrokeTransform));
    }

    pub fn set_eraser_tool_active(&mut self, active: bool) {
        self.update_paint_state(|state| state.set_eraser(active));
    }

    pub fn navigate(&mut self, size: panko::Vec2, event: PointerEvent<'_>) -> bool {
        self.dispatch_pointer(size, event).handled
    }

    pub fn pointer_move(&mut self, width: f32, height: f32, x: f32, y: f32, modifiers: Modifiers) {
        let sample = pointer_sample(x, y);
        let event = if self.surface.active() && !self.surface.navigation_active() {
            PointerEvent::Samples {
                input: pointer_input(sample, modifiers),
                samples: std::slice::from_ref(&sample),
            }
        } else {
            PointerEvent::Hover(pointer_input(sample, modifiers))
        };
        self.dispatch_pointer(panko::vec2(width, height), event);
    }

    pub fn pointer_press(
        &mut self,
        width: f32,
        height: f32,
        x: f32,
        y: f32,
        modifiers: Modifiers,
        click_count: u32,
    ) -> bool {
        let sample = pointer_sample(x, y);
        let response = self.dispatch_pointer(
            panko::vec2(width, height),
            PointerEvent::Begin(PointerInput {
                click_count,
                ..pointer_input(sample, modifiers)
            }),
        );
        if !response.handled {
            self.pointer_cancel();
        }
        response.handled
    }

    pub fn pointer_release(
        &mut self,
        width: f32,
        height: f32,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    ) {
        let sample = pointer_sample(x, y);
        self.dispatch_pointer(
            panko::vec2(width, height),
            PointerEvent::End(pointer_input(sample, modifiers)),
        );
    }

    pub fn keyboard(&mut self, size: panko::Vec2, event: KeyboardEvent) -> bool {
        if !size.is_finite() || size.min_element() <= 0.0 {
            return false;
        }
        self.prepare_invalidation();
        self.sync_focus();
        let clock = self.clock();
        let preferences = preferences_store::snapshot(&self.preferences);
        let configuration = self.configuration(&preferences, size);
        let project_handle = self.project.clone();
        let mut project = project_handle.borrow_mut();
        let selected = selection_state::focused_video_address(&self.selection_state, &project);
        let response = match self.surface.keyboard(
            &mut project,
            selected.as_ref(),
            clock,
            configuration,
            event,
        ) {
            Ok(response) => response,
            Err(error) => {
                tracing::error!(%error, "could not handle Qt preview keyboard event");
                return false;
            }
        };
        drop(project);
        self.apply_provider_response(response);
        response.handled
    }

    pub fn pointer_cancel(&mut self) {
        let project_handle = self.project.clone();
        let response = self.surface.cancel(&mut project_handle.borrow_mut());
        self.apply_provider_response(response);
    }

    pub fn pointer_leave(&mut self) {
        let project_handle = self.project.clone();
        let response = self.surface.pointer_leave(&mut project_handle.borrow_mut());
        self.apply_provider_response(response);
    }

    pub fn pointer_cursor(&self) -> u8 {
        provider_cursor_code(self.surface.cursor())
    }
}

fn pointer_sample(x: f32, y: f32) -> PointerSample {
    PointerSample {
        position: panko::vec2(x, y),
        ..PointerSample::default()
    }
}

fn pointer_input(sample: PointerSample, modifiers: Modifiers) -> PointerInput {
    PointerInput {
        sample,
        tool: PointerTool::Mouse,
        button: PointerButton::Primary,
        modifiers,
        click_count: 1,
    }
}

pub(crate) fn keyboard_key(key: u32, text: &str) -> Key {
    const QT_ESCAPE: u32 = 0x0100_0000;
    const QT_TAB: u32 = 0x0100_0001;
    const QT_BACKTAB: u32 = 0x0100_0002;
    const QT_BACKSPACE: u32 = 0x0100_0003;
    const QT_RETURN: u32 = 0x0100_0004;
    const QT_ENTER: u32 = 0x0100_0005;
    const QT_DELETE: u32 = 0x0100_0007;
    const QT_SHIFT: u32 = 0x0100_0020;
    const QT_CONTROL: u32 = 0x0100_0021;
    const QT_ALT: u32 = 0x0100_0023;
    match key {
        QT_ESCAPE => Key::Escape,
        QT_TAB | QT_BACKTAB => Key::Tab,
        QT_BACKSPACE => Key::Backspace,
        QT_RETURN | QT_ENTER => Key::Enter,
        QT_DELETE => Key::Delete,
        QT_SHIFT => Key::Shift,
        QT_CONTROL => Key::Control,
        QT_ALT => Key::Alt,
        _ => text
            .chars()
            .next()
            .filter(|value| !value.is_control())
            .or_else(|| char::from_u32(key).filter(|value| !value.is_control()))
            .map_or(Key::Unknown, |value| {
                if value == ' ' {
                    Key::Space
                } else {
                    Key::Character(value)
                }
            }),
    }
}

pub(crate) fn pointer_modifiers(control: bool, shift: bool, alt: bool) -> Modifiers {
    let mut modifiers = Modifiers::NONE;
    if control {
        modifiers |= Modifiers::CONTROL;
    }
    if shift {
        modifiers |= Modifiers::SHIFT;
    }
    if alt {
        modifiers |= Modifiers::ALT;
    }
    modifiers
}

fn provider_cursor_code(cursor: Cursor) -> u8 {
    match cursor {
        Cursor::Default => 0,
        Cursor::Pointer => 3,
        Cursor::Crosshair => 4,
        Cursor::Move => 5,
        Cursor::Grab => 6,
        Cursor::Grabbing => 7,
        Cursor::Text => 8,
        Cursor::ResizeHorizontal => 1,
        Cursor::ResizeVertical => 2,
        Cursor::ResizeDiagonalDown => 9,
        Cursor::ResizeDiagonalUp => 10,
        Cursor::Hidden => 11,
    }
}
