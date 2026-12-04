use super::*;
use shrimply_preview_interaction_nori::surface::Surface;
use shrimply_preview_render_core::{playback::PreviewMedia, worker::VideoEvent};

pub(super) mod captions;
mod context_menu;
mod input;

pub struct State {
    pub media: PreviewMedia<shrimply_preview_render_metal::Frame>,
    pub presenter: shrimply_preview_render_metal::Presenter,
    presentation_view: Option<ika::gpu::wgpu::TextureView>,
    startup: shrimply_preview_render_metal::Startup,
    displayed_position: Option<panko_core::Time>,
    presented_revision: Option<u64>,
    render_loading: bool,
    pub surface: Surface,
    pub guides_visible: bool,
    pub fullscreen: bool,
    pub caption_bottom_inset: f32,
    pub guide_button: Option<Retained<objc2_app_kit::NSButton>>,
    pub loading_done: Option<Retained<objc2_app_kit::NSButton>>,
    pub loading_spinner: Option<Retained<objc2_app_kit::NSProgressIndicator>>,
    pub frame_rate_label: Option<Retained<objc2_app_kit::NSTextField>>,
    pub loading_indicator: shrimply_preview_provider_nori::playback::LoadingIndicator,
    pub cursor_hidden: bool,
    pub last_sample: Option<shrimply_preview_provider_nori::PointerSample>,
    pub modifiers: shrimply_preview_provider_nori::Modifiers,
    pub caption_split_hover: Option<panko::Vec2>,
}

impl State {
    pub fn new(
        guide_button: Retained<objc2_app_kit::NSButton>,
        loading_done: Retained<objc2_app_kit::NSButton>,
        loading_spinner: Retained<objc2_app_kit::NSProgressIndicator>,
        frame_rate_label: Retained<objc2_app_kit::NSTextField>,
        session: &EditorSession,
    ) -> Self {
        let mut startup = None;
        let media = PreviewMedia::new(
            session.project.clone(),
            session.player_state.clone(),
            session.playback_performance.clone(),
            session.preferences.clone(),
            |project, config, observer| {
                let (tx, rx, state) =
                    shrimply_preview_render_metal::spawn_worker(project, config, observer, None);
                startup = Some(state);
                (tx, rx)
            },
        );
        Self {
            media,
            presenter: Default::default(),
            presentation_view: None,
            startup: startup.expect("Metal preview worker spawned"),
            displayed_position: None,
            presented_revision: None,
            render_loading: false,
            surface: Surface::default(),
            guides_visible: false,
            fullscreen: false,
            caption_bottom_inset: 0.0,
            guide_button: Some(guide_button),
            loading_done: Some(loading_done),
            loading_spinner: Some(loading_spinner),
            frame_rate_label: Some(frame_rate_label),
            loading_indicator: Default::default(),
            cursor_hidden: false,
            last_sample: None,
            modifiers: shrimply_preview_provider_nori::Modifiers::NONE,
            caption_split_hover: None,
        }
    }

    pub(super) fn texture_view(
        &mut self,
        renderer: &CanvasRenderer,
    ) -> Result<Option<&ika::gpu::wgpu::TextureView>, String> {
        let Some(texture) = self.presenter.texture() else {
            return Ok(None);
        };
        if self.presentation_view.is_none() {
            // Presenter only receives a frame after its compositor and
            // mipmap submissions complete, and published textures are immutable.
            self.presentation_view = Some(unsafe { renderer.import_rgba_texture(texture) }?);
        }
        Ok(self.presentation_view.as_ref())
    }

    pub fn sync_loading(
        &mut self,
        render_elapsed: Option<std::time::Duration>,
        playing: bool,
        position: panko_core::Time,
        tolerance: panko_core::Time,
    ) {
        if let Some(label) = render_elapsed
            .and_then(shrimply_preview_provider_nori::playback::rendered_frame_rate_label)
        {
            let field = self
                .frame_rate_label
                .as_ref()
                .expect("preview frame-rate label installed");
            let label = objc2_foundation::NSString::from_str(&label);
            if field.stringValue() != label {
                field.setStringValue(&label);
            }
        }
        let lagging = shrimply_preview_provider_nori::playback::playback_lagging(
            playing,
            position,
            self.displayed_position,
            tolerance,
        );
        let visible = self
            .loading_indicator
            .update(self.render_loading || lagging);
        let spinner = self
            .loading_spinner
            .as_ref()
            .expect("preview loading spinner installed");
        let done = self
            .loading_done
            .as_ref()
            .expect("preview loading indicator installed");
        if spinner.isHidden() == visible {
            spinner.setHidden(!visible);
            done.setHidden(visible);
            unsafe {
                if visible {
                    spinner.startAnimation(None);
                } else {
                    spinner.stopAnimation(None);
                }
            }
        }
    }

    pub fn sync_guides(&mut self, visible: bool) {
        self.guides_visible = visible;
        if let Some(button) = &self.guide_button {
            super::super::layout::set_toggle_selected(
                button,
                visible,
                super::super::layout::ToggleStyle::Solid,
            );
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if self.cursor_hidden {
            objc2_app_kit::NSCursor::unhide();
        }
    }
}

impl CanvasView {
    pub(in crate::macos) fn preview_media(
        &self,
    ) -> Option<PreviewMedia<shrimply_preview_render_metal::Frame>> {
        match &*self.ivars().content.borrow() {
            Content::Preview(preview) => Some(preview.media.clone()),
            _ => None,
        }
    }

    pub(super) fn connect_preview_redraw(&self) {
        use shrimply_editor_state::{player_state, preferences, preview_focus};
        let session = &self.ivars().session;
        let dirty = Rc::downgrade(&self.ivars().surface_dirty);
        let alive = dirty.clone();
        player_state::connect_while_alive_named(
            &session.player_state,
            "preview redraw",
            move || alive.strong_count() > 0,
            move |_| {
                if let Some(dirty) = dirty.upgrade() {
                    dirty.set(true);
                }
            },
        );
        let dirty = Rc::downgrade(&self.ivars().surface_dirty);
        shrimply_timeline_nori::selection_state::connect_named(
            &session.selection_state,
            "preview redraw",
            move || {
                if let Some(dirty) = dirty.upgrade() {
                    dirty.set(true);
                }
            },
        );
        let dirty = Rc::downgrade(&self.ivars().surface_dirty);
        preferences::connect(&session.preferences, move |_| {
            if let Some(dirty) = dirty.upgrade() {
                dirty.set(true);
            }
        });
        let dirty = Rc::downgrade(&self.ivars().surface_dirty);
        let alive = dirty.clone();
        preview_focus::connect_while_alive_named(
            &session.preview_focus,
            "preview redraw",
            move || alive.strong_count() > 0,
            move || {
                if let Some(dirty) = dirty.upgrade() {
                    dirty.set(true);
                }
            },
        );
    }

    // Worker progress and native loading indicators must not depend on painting a drawable.
    pub(super) fn poll_preview(&self) -> Result<(), String> {
        let Some(media) = self.preview_media() else {
            return Ok(());
        };
        let update = media.poll_with_surface(|apply| {
            if let Content::Preview(preview) = &mut *self.ivars().content.borrow_mut() {
                apply(&mut preview.surface);
            }
        });
        let session = &self.ivars().session;
        let player = shrimply_editor_state::player_state::snapshot(&session.player_state);
        let tolerance = shrimply_project_document::project::scaled_time_delta(
            session.project.borrow().frame_step(),
            player.playback_speed,
        );
        if let Content::Preview(preview) = &mut *self.ivars().content.borrow_mut() {
            if let Some(loading) = update.render_loading {
                preview.render_loading = loading;
            }
            match update.visual {
                Some(VideoEvent::Frame {
                    frame,
                    position,
                    revision,
                    ..
                }) => {
                    preview.presenter.set_frame(frame);
                    preview.presentation_view = None;
                    preview.displayed_position = Some(position);
                    preview.presented_revision = Some(revision);
                    self.ivars().surface_dirty.set(true);
                }
                Some(VideoEvent::Clear {
                    position, revision, ..
                }) => {
                    preview.presenter.clear();
                    preview.presentation_view = None;
                    preview.displayed_position = Some(position);
                    preview.presented_revision = Some(revision);
                    self.ivars().surface_dirty.set(true);
                }
                Some(_) => unreachable!(),
                None => {}
            }
            preview.sync_loading(
                update.render_elapsed,
                player.playing,
                player.position,
                tolerance,
            );
        }
        if let Some(error) = update.errors.into_iter().next_back() {
            return Err(error);
        }
        if !update.running {
            return Err("Metal preview worker stopped unexpectedly".into());
        }
        Ok(())
    }

    pub(super) fn cancel_preview_pointer(&self) {
        self.finish_preview_pointer(false);
    }

    pub(super) fn teardown_preview_pointer(&self) {
        self.finish_preview_pointer(true);
    }

    fn finish_preview_pointer(&self, teardown: bool) {
        self.ivars().surface_dirty.set(true);
        let reset_cursor = matches!(&*self.ivars().content.borrow(), Content::Preview(state)
            if !state.surface.is_idle() || state.surface.provider().is_some() || state.cursor_hidden || state.caption_split_hover.is_some());
        let response = if let Content::Preview(state) = &mut *self.ivars().content.borrow_mut() {
            state.last_sample = None;
            state.caption_split_hover = None;
            Some(
                state
                    .surface
                    .cancel_with(&mut self.ivars().session.project.borrow_mut(), teardown),
            )
        } else {
            None
        };
        if teardown {
            self.ivars().secondary_preview_active.set(false);
            self.ivars().suppress_primary.set(false);
        }
        if let Some(response) = response {
            self.apply_preview_response(response);
        }
        if reset_cursor {
            self.set_preview_cursor(shrimply_preview_provider_nori::CursorUpdate::Clear);
        }
    }

    pub fn set_preview_fullscreen(&self, fullscreen: bool) {
        if let Content::Preview(state) = &mut *self.ivars().content.borrow_mut()
            && state.fullscreen != fullscreen
        {
            state.fullscreen = fullscreen;
            self.ivars().surface_dirty.set(true);
        }
    }

    pub fn set_caption_bottom_inset(&self, inset: f32) {
        if let Content::Preview(state) = &mut *self.ivars().content.borrow_mut()
            && state.caption_bottom_inset != inset
        {
            state.caption_bottom_inset = inset;
            self.ivars().surface_dirty.set(true);
        }
    }

    pub fn poll_startup(&self) -> Result<shrimply_preview_render_metal::StartupStatus, String> {
        use shrimply_preview_render_metal::StartupStatus;

        if self.preview_media().is_none() {
            return Ok(StartupStatus::Ready);
        }
        self.poll_preview()?;
        let content = self.ivars().content.borrow();
        let Content::Preview(preview) = &*content else {
            return Ok(StartupStatus::Ready);
        };
        if !preview.startup.shaders_ready()? {
            return Ok(StartupStatus::CompilingShaders);
        }
        if preview.presenter.has_frame()
            && !preview.render_loading
            && preview
                .presented_revision
                .is_some_and(|revision| preview.media.accepts_revision(revision))
        {
            Ok(StartupStatus::Ready)
        } else {
            Ok(StartupStatus::PreparingPreview)
        }
    }
}
