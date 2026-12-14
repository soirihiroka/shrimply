#[cfg(target_arch = "wasm32")]
pub mod browser;
pub mod code;
pub mod expression;
pub mod inspect;
pub use inspect::Player;
mod scope;
use crate::gpu::Gpu;
#[cfg(not(target_arch = "wasm32"))]
use crate::gpu::VideoFrame;
#[cfg(not(target_arch = "wasm32"))]
use ika::gpu::wgpu;
use ika::{
    draw::Corners,
    gpu::{canvas::Canvas, scene::ImageSampling},
};
pub mod layout;
pub use layout::{Layout, Panel};
use nori_signals::{ReadSignal, Runtime, WriteSignal};
use panko::{Affine2, Vec2, vec2};
use shrimply_components_nori::audio_meter::AudioMeter;
use shrimply_inspector_core::{
    InspectorController, InspectorDocument, MediaBinSelection, media_bin_matches,
};
use shrimply_preview_render_core::scopes;
use std::{cell::RefCell, rc::Rc};

use shrimply_components_nori::{Rect, canvas::ika_rect};
use shrimply_cross_ui_core::editor::EditorSession;
use shrimply_editor_state::{
    player_state,
    preferences::{self, EditorLayout},
    preview_focus::{self, FocusedPreview},
};
use shrimply_preview_interaction_nori::{
    captions::CaptionAppearance,
    surface::{self, Clock, Configuration, Surface},
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_preview_render_core::{playback::PreviewMedia, worker::VideoEvent};
use shrimply_timeline_nori::{self as timeline, scene::Scene};
use std::sync::Arc;

pub struct Editor {
    #[cfg(target_arch = "wasm32")]
    pub media: browser::Media,
    pub session: EditorSession,
    pub timeline: Scene,
    pub inspector: InspectorController,
    pub view: EditorLayout,
    pub render_prefs: Rc<RefCell<preferences::PreferencesSnapshot>>,
    pub fullscreen: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub media: PreviewMedia<VideoFrame>,
    pub surface: Surface,
    #[cfg(not(target_arch = "wasm32"))]
    pub frame: Option<VideoFrame>,
    // Only an unfiltered clear proves that all root tracks are blank.
    #[cfg(not(target_arch = "wasm32"))]
    unfiltered_clear: bool,
    pub layers: crate::view::editor::Layers,
    pub panels: layout::Panels,
    pub rail_visible: ReadSignal<bool>,
    guides: ReadSignal<bool>,
    pub paint: Option<Rc<surface::paint_toolbar::Presentation>>,
    pub meter: AudioMeter,
    pub meter_revision: u64,
    pub scope: scopes::Pane,
    scope_surface: nori_ui::Surface,
    audio_plot: Option<(scopes::Viewport, scopes::Mode)>,
    scope_audio: Option<ika::gpu::audio_scope::AudioScope>,
    waveform: Option<ika::gpu::waveform::Waveform>,
    pub scopes_visible: bool,
    pub scope_extent: [f32; 2],
    pub title: Rc<shrimply_cross_ui_core::editor::EditorTitle>,
    pub document: Rc<InspectorDocument>,
    pub document_revision: ReadSignal<u64>,
    invalidate_document: WriteSignal<u64>,
    pub mounted_revision: u64,
    pub files: MediaBinSelection,
    pub file_rows: nori::virtual_list::RowFilter,
    pub search: crate::app::TextField,
    pub code: code::Scripts,
    pub inspection: Option<inspect::Inspection>,
    #[cfg(not(target_arch = "wasm32"))]
    retiring: Vec<PreviewMedia<VideoFrame>>,
    pub inspector_state: crate::app::property::State,
    pub property_edit: Option<crate::app::property::Edit>,
    pub rename: Option<crate::app::TextField>,
    pub fullscreen_until: Option<Instant>,
}

#[cfg(not(target_arch = "wasm32"))]
struct VideoSource<'a> {
    frame: Option<&'a VideoFrame>,
    // Only the owning viewport may change the compositor's requested size.
    media: Option<&'a PreviewMedia<VideoFrame>>,
    stream: Option<&'a mut crate::gpu::VideoStream>,
}

#[cfg(not(target_arch = "wasm32"))]
impl VideoSource<'_> {
    fn view(
        self,
        gpu: &mut Gpu,
        extent: Vec2,
        content: Vec2,
        scale: f32,
        prefs: &preferences::PreferencesSnapshot,
    ) -> Result<Option<(wgpu::TextureView, ImageSampling)>, String> {
        if let Some(media) = self.media {
            media.set_preview_extent(Some(
                (extent * scale)
                    .round()
                    .max(Vec2::ONE)
                    .as_uvec2()
                    .to_array(),
            ));
        }
        let sampling = self.frame.map_or(ImageSampling::Linear, |frame| {
            surface::video_sampling(
                content,
                scale,
                [frame.width, frame.height],
                prefs.preview_upsample_method,
                prefs.preview_downsample_method,
            )
        });
        Ok(gpu
            .video_view(
                self.frame,
                sampling == ImageSampling::Trilinear,
                self.stream,
            )?
            .map(|image| (image, sampling)))
    }
}

impl Editor {
    pub fn new(
        session: EditorSession,
        wake: Arc<dyn Fn() + Send + Sync>,
        runtime: &Runtime,
        window: Arc<winit::window::Window>,
    ) -> Self {
        let prefs = preferences::snapshot(&session.preferences);
        let view = prefs.editor_layout;
        let (rail_visible, set_rail) = runtime.create_signal(prefs.preview_controls_visible);
        let (tools, set_tools) =
            runtime.create_signal(timeline::ToolState::from_preferences(&prefs));
        let (guides, set_guides) = runtime.create_signal(prefs.preview_guides_visible);
        // Both previews use this snapshot. Rebuild it on changes, never on
        // pointer motion or video presentation.
        let render_prefs = Rc::new(RefCell::new(prefs));
        preferences::connect_weak(
            &session.preferences,
            &render_prefs,
            move |current, prefs| {
                current.replace(prefs.clone());
                set_rail.set(prefs.preview_controls_visible);
                set_tools.set(timeline::ToolState::from_preferences(prefs));
                set_guides.set(prefs.preview_guides_visible);
            },
        );
        let mut timeline = Scene::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
            session.preferences.clone(),
            session.property_clipboard.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            session.playback_performance.clone(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        timeline.set_wake(wake.clone());
        timeline.set_recording_available(true, cfg!(target_arch = "wasm32"));
        let inspector = InspectorController::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
        )
        .with_preferences(session.preferences.clone())
        .with_property_clipboard(session.property_clipboard.clone());
        #[cfg(not(target_arch = "wasm32"))]
        let inspector = inspector
            .with_analysis_backend(shrimply_inspector_core::InspectorAnalysisBackend::native())
            .with_project_fonts();
        #[cfg(target_arch = "wasm32")]
        let media = browser::Media::default();
        #[cfg(target_arch = "wasm32")]
        let inspector = inspector.with_audio_sampler(media.inspector_sampler());
        let document = Rc::new(inspector.inspector_document());
        let (document_revision, invalidate_document) = runtime.create_signal(0u64);
        let invalidate = invalidate_document.clone();
        inspector.connect_document_refresh(
            "Nori inspector",
            true,
            || true,
            move || invalidate.update(|n| n + 1),
        );
        let surface = Surface::new(&session.selection_state);
        #[cfg(not(target_arch = "wasm32"))]
        let media = PreviewMedia::new(
            session.project.clone(),
            session.player_state.clone(),
            Some(session.playback_performance.clone()),
            session.preferences.clone(),
            false,
            |project, config, observer| {
                shrimply_preview_render_vulkan::worker::spawn_worker(
                    project,
                    config,
                    observer,
                    Some(wake),
                )
            },
        );
        Self {
            title: Rc::new(session.title()),
            render_prefs,
            layers: crate::view::editor::Layers::new(
                runtime,
                window,
                session.preferences.clone(),
                tools,
                guides.clone(),
            ),
            guides,
            panels: layout::Panels::new(view),
            session,
            view,
            rail_visible,
            paint: None,
            meter: AudioMeter::default(),
            meter_revision: 0,
            scope_surface: Default::default(),
            audio_plot: None,
            scope_audio: None,
            waveform: None,
            scope: scopes::Pane::default(),
            scopes_visible: false,
            scope_extent: [0.0; 2],
            document,
            document_revision,
            invalidate_document,
            mounted_revision: 0,
            files: Default::default(),
            file_rows: Default::default(),
            search: crate::app::TextField::new(String::new()),
            code: Default::default(),
            inspection: None,
            #[cfg(not(target_arch = "wasm32"))]
            retiring: Vec::new(),
            inspector_state: Default::default(),
            property_edit: None,
            rename: None,
            fullscreen_until: None,
            timeline,
            inspector,
            media,
            surface,
            #[cfg(not(target_arch = "wasm32"))]
            frame: None,
            #[cfg(not(target_arch = "wasm32"))]
            unfiltered_clear: false,

            fullscreen: false,
        }
    }

    pub fn has_background_work(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let native = !self.retiring.is_empty()
            || (self.scopes_visible && self.scope.pending())
            || self.inspection.as_ref().is_some_and(|i| i.video.is_some())
            || shrimply_editor_state::live_state::is_recording();
        #[cfg(target_arch = "wasm32")]
        let native = false;
        native
            || self.surface.frame_pending()
            || self.fullscreen_until.is_some()
            || self.inspector_state.performance.is_some()
    }

    pub fn poll(&mut self, bounds: &Layout) -> (bool, Option<String>) {
        let update = self.session.poll(true);
        let mut redraw = update.title.is_some();
        if let Some(title) = update.title {
            self.title = Rc::new(title);
        }
        let state = player_state::snapshot(&self.session.player_state);
        let now = Instant::now();
        let (platform_redraw, platform_error) = self.poll_platform(bounds, state, now);
        redraw |= platform_redraw;
        if self
            .inspector_state
            .performance
            .as_mut()
            .is_some_and(|live| live.poll(now))
        {
            self.layers.inspector.invalidate();
            redraw = true;
        }
        if self
            .fullscreen_until
            .is_some_and(|deadline| now >= deadline)
        {
            self.fullscreen_until = None;
            redraw = true;
        }
        if self.inspector.poll_document_dependencies() {
            self.invalidate_document.update(|n| n + 1);
        }
        redraw |= match bounds.tracks {
            Some(bounds) => self.timeline.needs_redraw(bounds.size()),
            None => self.timeline.update_media(),
        };
        (
            redraw,
            update
                .audio_playback_stopped
                .or(update.recording_error)
                .or(update.version_notice)
                .or(platform_error)
                .or_else(|| self.timeline.take_error()),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_platform(
        &mut self,
        bounds: &Layout,
        state: player_state::Snapshot,
        now: Instant,
    ) -> (bool, Option<String>) {
        self.retiring.retain(|worker| !worker.poll_stopped());
        let media = self
            .media
            .poll_with_surface(|apply| apply(&mut self.surface));
        let mut redraw = media.toolbar_changed;
        if self
            .meter
            .update(self.session.audio_levels.take_peaks(), now)
        {
            self.meter_revision += 1;
            redraw |= bounds.meter.is_some();
        }
        redraw |= self
            .inspection
            .as_mut()
            .and_then(|i| i.video.as_mut())
            .is_some_and(|video| video.poll());
        redraw |= self.scopes_visible && self.scope.pending();
        if let Some(event) = media.visual {
            redraw = true;
            match event {
                VideoEvent::Frame { frame, .. } => {
                    self.frame = Some(frame);
                    self.unfiltered_clear = false;
                }
                VideoEvent::Clear {
                    excluded_item_id, ..
                } => {
                    self.frame = None;
                    self.unfiltered_clear = excluded_item_id.is_none();
                }
                _ => {}
            }
        }
        let imported = self.inspector.poll_bin_import();
        redraw |= imported.is_some()
            || state.playing
            || self.surface.frame_pending()
            || self.timeline.poll_external_content();
        // The desktop scene is drawn directly and has no external event consumer.
        drop(self.timeline.drain_external_import_events());
        // Keep the originals after a lossless remux.
        while self.timeline.take_source_deletion().is_some() {}
        (
            redraw,
            imported
                .and_then(Result::err)
                .or_else(|| media.errors.into_iter().next()),
        )
    }

    #[cfg(target_arch = "wasm32")]
    fn poll_platform(
        &mut self,
        bounds: &Layout,
        state: player_state::Snapshot,
        now: Instant,
    ) -> (bool, Option<String>) {
        let mut redraw = false;
        if bounds.meter.is_some()
            && (!state.playing || self.media.video.needs_frame(state))
            && self.meter.update(self.media.audio_peaks(), now)
        {
            self.meter_revision += 1;
            redraw = true;
        }
        let preview_visible = bounds.preview.size().min_element() > 0.;
        redraw |= bounds.inspector.is_some()
            && self
                .inspection
                .as_ref()
                .and_then(|i| i.video.as_ref())
                .is_some_and(|video| {
                    video.pending() || (preview_visible && self.media.video.pending())
                });
        if preview_visible {
            redraw |= self.media.video.needs_frame(state) || self.surface.frame_pending();
        }
        let error = match self.sync_browser_waveforms(false) {
            Ok(changed) => {
                redraw |= changed;
                None
            }
            Err(error) => Some(error),
        };
        (redraw, error)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_bin_files(&self, paths: Vec<std::path::PathBuf>) -> Result<(), String> {
        self.inspector.clone().for_media_bin().add_bin_files(paths)
    }

    pub fn reveal_controls(&mut self) {
        self.fullscreen_until = self.fullscreen.then(|| {
            Instant::now() + shrimply_preview_interaction_nori::fullscreen::CONTROLS_HIDE_DELAY
        });
    }

    pub fn filter_files(&mut self) {
        let query = self.search.text().trim();
        if !query.is_empty()
            && let Some((_, files)) = self.document.media_bin()
        {
            self.file_rows
                .filter(files, |f| media_bin_matches(&f.path, query));
        } else {
            self.file_rows.reset();
        }
        self.layers.inspector.invalidate();
    }

    pub fn select_file(&mut self, index: usize, extend: bool, additive: bool) {
        if let Some((_, files)) = self.document.media_bin()
            && let Some(row) = self.file_rows.position(index)
        {
            let visible = self
                .file_rows
                .indices(files.len())
                .map(|i| files[i].path.as_str());
            self.files.select_index(row, visible, extend, additive);
        }
    }

    pub fn inspector_control(
        &self,
        category: usize,
        index: usize,
    ) -> Option<&shrimply_inspector_core::InspectorControl> {
        self.document
            .categories
            .get(category)?
            .controls()
            .nth(index)
    }

    pub fn paint_action(
        &mut self,
        action: surface::paint_toolbar::Action,
        value: Option<f32>,
    ) -> Result<(), String> {
        if preview_focus::snapshot(&self.session.preview_focus).is_some_and(|focus| {
            focus.target.facet() != shrimply_project_document::project::PAINT_PREVIEW_FACET
        }) {
            self.set_preview_focus(None);
        } else if !self.surface.is_idle() {
            self.cancel_preview();
        }
        let project = self.session.project.borrow();
        let (_, paint, time) = surface::selected_paint(
            &project,
            self.timeline.focused_video_address(),
            player_state::snapshot(&self.session.player_state).position,
        )
        .ok_or("No paint item is selected")?;
        self.surface.paint_toolbar_action(paint, action, value)?;
        self.paint = Some(self.surface.paint_toolbar(paint, time));
        Ok(())
    }

    fn apply_interaction(&mut self, response: &surface::PreviewResponse) {
        #[cfg(target_arch = "wasm32")]
        shrimply_preview_render_core::playback::apply_interaction_edit(
            &self.session.player_state,
            response,
            |apply| apply(&mut self.surface),
        );
        #[cfg(not(target_arch = "wasm32"))]
        self.media
            .apply_interaction(response, |apply| apply(&mut self.surface));
    }

    pub fn cancel_preview(&mut self) {
        let response = self.surface.cancel(&mut self.session.project.borrow_mut());
        self.apply_interaction(&response);
    }

    pub fn set_preview_focus(&mut self, focus: Option<FocusedPreview>) {
        if preview_focus::snapshot(&self.session.preview_focus) == focus {
            return;
        }
        self.cancel_preview();
        let state = &self.session.preview_focus;
        self.surface
            .focus(focus.as_ref().map(|f| (f.item.clone(), f.target)));
        if let Some(focus) = focus {
            preview_focus::set(state, focus)
        } else {
            preview_focus::clear(state)
        }
        self.layers.inspector.invalidate();
    }

    pub fn focus_inspector_at(&mut self, point: Vec2) -> bool {
        if !self.view.inspector_visible || self.fullscreen {
            return false;
        }
        let Some((_, focus)) = self
            .inspector_state
            .focus_regions
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(point))
        else {
            return false;
        };
        if let Some(focus) = self
            .inspector
            .resolve_preview_focus(&self.document.target, focus)
        {
            self.set_preview_focus(Some(focus));
        }
        true
    }

    pub fn refresh_document(&mut self) -> bool {
        let revision = self.document_revision.get();
        if revision == self.mounted_revision {
            return false;
        }
        self.reload_document()
    }

    pub fn reload_document(&mut self) -> bool {
        self.mounted_revision = self.document_revision.get();
        let document = self.inspector.inspector_document();
        let changed = document.target != self.document.target;
        if let Some(focus) = preview_focus::snapshot(&self.session.preview_focus)
            && !matches!(&document.target,shrimply_inspector_core::InspectorTarget::Item(address)
                if self.inspector.valid_preview_focus(&focus.item,focus.target,address))
        {
            self.set_preview_focus(None);
        }
        if let Some((_, files)) = document.media_bin() {
            self.files.retain(files.iter().map(|f| f.path.as_str()));
        }
        if changed {
            self.property_edit = None;
        }
        self.document = Rc::new(document);
        self.filter_files();
        changed
    }

    pub fn save_view(&mut self) -> Result<(), String> {
        let view = self.view;
        self.view = preferences::update_editor_layout(&self.session.preferences, |saved| {
            saved.inspector_visible = view.inspector_visible;
            saved.timeline_visible = view.timeline_visible;
            saved.inspector_width = view.inspector_width;
            saved.timeline_fraction = view.timeline_fraction;
        })?;
        Ok(())
    }

    pub fn preview_selection(&self) -> Option<String> {
        self.surface
            .recognized_text(Self::preview_clock(&self.session.player_state))?
            .text()
    }

    fn preview_clock(player: &player_state::SharedPlayerState) -> Clock {
        let state = player_state::snapshot(player);
        Clock {
            revision: state.revision,
            position: state.position,
            moving: state.playing || state.scrubbing,
        }
    }

    fn preview_config(
        player: &player_state::SharedPlayerState,
        fullscreen: bool,
        size: Vec2,
        prefs: &preferences::PreferencesSnapshot,
    ) -> (Clock, Configuration) {
        (
            Self::preview_clock(player),
            Configuration {
                size,
                padding: prefs.preview_padding_px,
                guides_visible: prefs.preview_guides_visible,
                fullscreen,
                snap_enabled: prefs.timeline_magnet == "true",
                snap_radius: prefs.timeline_snap_radius_px as f32,
                navigation_enabled: prefs.preview_zoom_pan_enabled,
                text_selection_color: prefs.text_selection_color,
            },
        )
    }

    pub fn preview_event<'a>(
        &mut self,
        size: Vec2,
        event: impl Into<surface::Event<'a>>,
    ) -> Result<surface::InteractionResponse, String> {
        let (clock, config) = Self::preview_config(
            &self.session.player_state,
            self.fullscreen,
            size,
            &self.render_prefs.borrow(),
        );
        let response = {
            let mut project = self.session.project.borrow_mut();
            let selected = timeline::selection_state::focused_video_address(
                &self.session.selection_state,
                &project,
            );
            self.surface
                .dispatch(&mut project, selected.as_ref(), clock, config, event.into())?
        };
        self.apply_interaction(&response.response);
        Ok(response)
    }

    pub fn preview(&mut self) -> ProjectPreview<'_> {
        ProjectPreview {
            #[cfg(target_arch = "wasm32")]
            media: &mut self.media,
            project: &self.session.project,
            player_state: &self.session.player_state,
            selection: Some(&self.session.selection_state),
            surface: &mut self.surface,
            overlay: &mut self.layers.preview_overlay,
            #[cfg(not(target_arch = "wasm32"))]
            video: VideoSource {
                media: Some(&self.media),
                frame: self.frame.as_ref(),
                stream: None,
            },
            #[cfg(not(target_arch = "wasm32"))]
            minimum_extent: self
                .inspection
                .as_ref()
                .filter(|i| i.shared)
                .map_or(Vec2::ZERO, |i| i.extent),
            fullscreen: self.fullscreen,
        }
    }
}

pub fn format_date(seconds: i64) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        Some(
            js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(seconds as f64 * 1000.))
                .to_string()
                .into(),
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use chrono::{Local, TimeZone};
        Some(
            Local
                .timestamp_opt(seconds, 0)
                .single()?
                .format("%x %X")
                .to_string(),
        )
    }
}

pub struct ProjectPreview<'a> {
    #[cfg(target_arch = "wasm32")]
    media: &'a mut browser::Media,
    project: &'a RefCell<shrimply_project_document::project::Project>,
    player_state: &'a player_state::SharedPlayerState,
    selection: Option<&'a timeline::selection_state::SharedSelectionState>,
    #[cfg(not(target_arch = "wasm32"))]
    video: VideoSource<'a>,
    #[cfg(not(target_arch = "wasm32"))]
    minimum_extent: Vec2,
    surface: &'a mut Surface,
    overlay: &'a mut crate::view::editor::PreviewOverlayLayer,
    fullscreen: bool,
}

impl ProjectPreview<'_> {
    pub fn draw_preview(
        self,
        prefs: &preferences::PreferencesSnapshot,
        ui: &mut crate::view::Ui<'_>,
        gpu: &mut Gpu,
        bounds: Rect,
        scale: f32,
    ) -> Result<(), String> {
        if bounds.size().min_element() <= 0.0 {
            return Ok(());
        }
        let background = ui.theme.colors.window_bg;
        let (clock, config) =
            Editor::preview_config(self.player_state, self.fullscreen, bounds.size(), prefs);
        let project = self.project.borrow();
        let layout = self.surface.layout(&project, config);
        let content_rect = layout.viewport.content_rect;
        #[cfg(not(target_arch = "wasm32"))]
        let image = self.video.view(
            gpu,
            layout.fit.content_rect.size().max(self.minimum_extent),
            content_rect.size(),
            scale,
            prefs,
        )?;
        {
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.clip_rect(ika_rect(bounds), Corners::Round(0.0));
            canvas.transform(Affine2::from_translation(bounds.min));
            surface::draw_background(
                canvas,
                surface::BackgroundAppearance {
                    content_rect,
                    clip_rect: layout.clip_rect,
                    background: surface::background_color(background, self.fullscreen),
                    shadow_size: prefs.preview_shadow_size_px,
                    pixel_scale: scale,
                },
            );
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((image, sampling)) = image {
                canvas.save();
                canvas.clip_rect(ika_rect(layout.clip_rect), Corners::Round(0.0));
                canvas.image_view_premultiplied(ika_rect(content_rect), &image, 1.0, sampling);
                canvas.restore();
            }
            #[cfg(target_arch = "wasm32")]
            {
                canvas.save();
                canvas.clip_rect(ika_rect(layout.clip_rect), Corners::Round(0.0));
                let state = player_state::snapshot(self.player_state);
                let result = self.media.video.preview(
                    &mut self.media.sources.borrow_mut(),
                    &project,
                    state,
                    &mut gpu.renderer,
                    content_rect.size() * scale,
                    None,
                );
                if let Ok(view) = &result {
                    canvas.image_view_premultiplied(
                        ika_rect(content_rect),
                        view,
                        1.,
                        ImageSampling::Linear,
                    );
                }
                canvas.restore();
                if let Err(e) = result {
                    self.surface.take_frame_pending();
                    canvas.restore();
                    return Err(e);
                }
            }
            canvas.restore();
        }
        let selected = self
            .selection
            .and_then(|s| timeline::selection_state::focused_video_address(s, &project));
        let rect_bits = |r: Rect| {
            [
                r.min.x.to_bits(),
                r.min.y.to_bits(),
                r.max.x.to_bits(),
                r.max.y.to_bits(),
            ]
        };
        let overlay_key = crate::view::editor::PreviewOverlayKey {
            revision: player_state::snapshot(self.player_state).revision,
            position: self.surface.displayed_position(clock),
            selected: selected.clone(),
            guides_visible: config.guides_visible,
            fullscreen: self.fullscreen,
            caption_font_size: prefs.caption_font_size.to_bits(),
            caption_bg: prefs.caption_background_color.to_srgba().map(f32::to_bits),
            content_rect: rect_bits(content_rect),
            clip_rect: rect_bits(layout.clip_rect),
        };
        if self.surface.take_frame_pending() {
            self.overlay.invalidate();
        }
        let mut overlay_result = Ok(());
        self.overlay
            .draw_local(ui, bounds, &overlay_key, |ui, local| {
                overlay_result = self.surface.draw_overlay(
                    ui.painter.canvas(),
                    &project,
                    selected.as_ref(),
                    clock,
                    config,
                    CaptionAppearance {
                        preview_rect: local,
                        font_size: prefs.caption_font_size,
                        background_color: prefs.caption_background_color,
                        bottom_inset: 0.0,
                    },
                    None,
                    |_| {},
                );
            });
        let _ = self.surface.take_frame_pending();
        overlay_result
    }
}

use web_time::Instant;
