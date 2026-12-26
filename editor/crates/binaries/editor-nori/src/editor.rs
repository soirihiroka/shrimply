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
use ika::gpu::scene::ImageSampling;
#[cfg(not(target_arch = "wasm32"))]
use ika::gpu::wgpu;
pub mod layout;
pub use layout::{Layout, Panel};
use nori_signals::{Memo, ReadSignal, Runtime, WriteSignal};
use panko::{Affine2, Vec2, vec2};
use shrimply_components_nori::audio_meter::AudioMeter;
use shrimply_inspector_core::{
    InspectorController, InspectorDocument, MediaBinSelection, media_bin_matches,
};
use shrimply_preview_render_core::scopes;
use std::{cell::RefCell, rc::Rc};

use crate::cross_ui::editor::EditorSession;
use shrimply_components_nori::Rect;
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
    pub render_prefs: ReadSignal<preferences::PreferencesSnapshot>,
    pub panel_layout: Memo<EditorLayout>,
    pub(crate) graph_snap_radius: Memo<Option<u32>>,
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
    pub rail_visible: Memo<bool>,
    pub meter: AudioMeter,
    pub scope: scopes::Pane,
    pub scope_tabs: nori_ui::TabBar<scopes::Mode>,
    pub console: shrimply_process_reporting::diagnostics::Log,
    pub console_scroll: nori_ui::VirtualList,
    scope_surface: nori_ui::Surface,
    audio_plot: Option<(scopes::Viewport, scopes::Mode)>,
    scope_audio: Option<ika::gpu::audio_scope::AudioScope>,
    waveform: Option<ika::gpu::waveform::Waveform>,
    #[cfg(not(target_arch = "wasm32"))]
    rgb_plot: Option<(Option<u64>, ika::gpu::waveform::Mode, [u32; 2], u32)>,
    pub scopes_visible: bool,
    pub scope_width: f32,
    pub tree_fraction: f32,
    pub inspection_fraction: Option<f32>,
    pub title: Rc<crate::cross_ui::editor::EditorTitle>,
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
    pub preview_text: Option<PreviewTextEdit>,
    pub fullscreen_until: Option<Instant>,
}

pub struct PreviewTextEdit {
    pub item: shrimply_project_document::project::ItemAddress,
    pub target: shrimply_inspector_core::InspectorTarget,
    pub control: shrimply_inspector_core::InspectorControl,
    pub entry: crate::app::TextField,
    pub item_bounds: Rect,
    pub item_to_window: panko::Mat3,
    pub clip_window: Rect,
    pub vertical: bool,
    pub dirty: bool,
}

impl PreviewTextEdit {
    fn draw(
        &mut self,
        ui: &mut crate::view::Ui<'_>,
        origin: Vec2,
        clip: Rect,
        info: surface::PreviewTextLayout,
    ) {
        let clip_window = clip.translated(origin);
        self.vertical = info.paragraph.is_vertical();
        self.item_bounds = info.item_bounds;
        self.item_to_window = panko::Mat3::from_translation(origin) * info.item_to_preview;
        self.clip_window = clip_window;
        self.entry.set_external_layout(
            info.paragraph,
            info.paragraph_bounds,
            Affine2::from_translation(origin) * info.paragraph_to_preview,
        );
        let corners = [
            info.item_bounds.min,
            Vec2::new(info.item_bounds.max.x, info.item_bounds.min.y),
            info.item_bounds.max,
            Vec2::new(info.item_bounds.min.x, info.item_bounds.max.y),
        ]
        .map(|p| self.item_to_window.transform_point2(p));
        let min = corners.into_iter().reduce(Vec2::min).unwrap_or(origin);
        let max = corners.into_iter().reduce(Vec2::max).unwrap_or(origin);
        let control_bounds = Rect::from_min_max(
            min.max(clip_window.min),
            max.min(clip_window.max).max(min.max(clip_window.min)),
        );
        let state = ui.control_state(
            crate::app::Action::PreviewText,
            control_bounds,
            false,
            false,
        );
        ui.register_control(
            crate::app::Action::PreviewText,
            "Text",
            control_bounds,
            state,
            nori_ui::Role::MultilineTextInput,
        );
        let blink = {
            let painter = ui.painter.with_clip_rect(clip_window);
            let canvas = painter.canvas();
            canvas.translate(origin);
            let accent = ui.theme.colors.accent_bg;
            ika::overlay::draw_control_rect(
                canvas,
                info.item_to_preview,
                info.item_bounds,
                accent.alpha_multiply(0.75),
            );
            let focused = ui.controls.focused() == Some(crate::app::Action::PreviewText)
                && ui.controls.window_active;
            self.entry.draw_external_overlay(
                canvas,
                info.paragraph_to_preview,
                focused,
                ui.cursor_blink(),
                accent,
                accent.alpha_multiply(0.35),
            )
        };
        if let Some(at) = blink.into_iter().chain(self.entry.touch_deadline()).min() {
            ui.controls.redraw_at(at);
        }
    }

    pub fn hit_slop(touch: bool) -> f32 {
        if touch {
            nori_ui::text_entry::TOUCH_HIT_SLOP
        } else {
            4.0
        }
    }

    fn contains_item_point(
        item_bounds: Rect,
        item_to_window: panko::Mat3,
        window_point: Vec2,
        slop_px: f32,
    ) -> bool {
        let inv = item_to_window.inverse();
        if !inv.is_finite() {
            return false;
        }
        let local_slop = Vec2::new(
            Vec2::new(inv.x_axis.x, inv.y_axis.x).length(),
            Vec2::new(inv.x_axis.y, inv.y_axis.y).length(),
        ) * slop_px;
        item_bounds
            .outset(local_slop)
            .contains(inv.transform_point2(window_point))
    }

    pub fn contains_window_point(&self, window_point: Vec2, touch: bool) -> bool {
        if self.entry.hit_handle(window_point).is_some() {
            return true;
        }
        self.clip_window.contains(window_point)
            && Self::contains_item_point(
                self.item_bounds,
                self.item_to_window,
                window_point,
                Self::hit_slop(touch),
            )
    }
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
        shared: Vec2,
        scale: f32,
        prefs: &preferences::PreferencesSnapshot,
    ) -> Result<Option<(wgpu::TextureView, ImageSampling)>, String> {
        if let Some(media) = self.media {
            media.set_preview_extent(Some(
                (extent.max(shared) * scale)
                    .round()
                    .max(Vec2::ONE)
                    .as_uvec2()
                    .to_array(),
            ));
        }
        let (sampling, levels) = self.frame.map_or((ImageSampling::Linear, 1), |frame| {
            let size = [frame.width, frame.height];
            let sampling = surface::video_sampling(
                content,
                scale,
                size,
                prefs.preview_upsample_method,
                prefs.preview_downsample_method,
            );
            // The larger view sets the render resolution, the smaller one
            // needs the deepest mip. Unpack their shared frame just once.
            let levels = if prefs.preview_downsample_method
                == preferences::PreviewDownsampleMethod::Trilinear
            {
                let smallest = if shared.min_element() > 0.0 {
                    content.min(shared)
                } else {
                    content
                };
                shrimply_preview_render_core::math::preview_mip_levels(size, smallest * scale)
            } else {
                1
            };
            (sampling, levels)
        });
        Ok(gpu
            .video_view(self.frame, levels, self.stream)?
            .map(|image| (image, sampling)))
    }
}

fn playback_visibility(
    runtime: &Runtime,
    prefs: &ReadSignal<preferences::PreferencesSnapshot>,
) -> (Memo<bool>, Memo<bool>) {
    (
        runtime.derive(prefs, |p| p.preview_controls_visible),
        runtime.derive(prefs, |p| p.preview_guides_visible),
    )
}

impl Editor {
    pub fn new(
        session: EditorSession,
        wake: Arc<dyn Fn() + Send + Sync>,
        runtime: &Runtime,
        render_prefs: ReadSignal<preferences::PreferencesSnapshot>,
        window: Arc<winit::window::Window>,
    ) -> Self {
        let panel_layout = runtime.derive(&render_prefs, |p| p.editor_layout);
        let view = panel_layout.get();
        let (rail_visible, guides) = playback_visibility(runtime, &render_prefs);
        let tools = runtime.derive(&render_prefs, timeline::ToolState::from_preferences);
        let timeline = Scene::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
            timeline::TimelinePreferences {
                store: session.preferences.clone(),
                snapshot: render_prefs.clone(),
                tools: tools.clone(),
                runtime: runtime.clone(),
            },
            session.property_clipboard.clone(),
            session.playback_performance.clone(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        let timeline = {
            let mut timeline = timeline;
            timeline.set_wake(wake.clone());
            timeline
        };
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
        let media = {
            let mut media = browser::Media::default();
            media.video.performance = Some(session.playback_performance.clone());
            media
        };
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
        let surface = Surface::new(&session.selection_state).with_paint(runtime);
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
            graph_snap_radius: runtime.derive(
                &render_prefs,
                preferences::PreferencesSnapshot::snap_radius_px,
            ),
            render_prefs,
            panel_layout,
            layers: crate::view::editor::Layers::new(
                runtime,
                window,
                session.preferences.clone(),
                tools,
                guides,
            ),
            panels: layout::Panels::new(view),
            session,
            rail_visible,
            meter: AudioMeter::default(),
            scope_surface: Default::default(),
            audio_plot: None,
            scope_audio: None,
            waveform: None,
            #[cfg(not(target_arch = "wasm32"))]
            rgb_plot: None,
            scope: scopes::Pane::default(),
            scope_tabs: Default::default(),
            console: Default::default(),
            console_scroll: Default::default(),
            scopes_visible: false,
            scope_width: 0.,
            tree_fraction: 0.5,
            inspection_fraction: None,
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
            preview_text: None,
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
        let native = self.media.media_status().pending()
            || !self.retiring.is_empty()
            || (self.scopes_visible && self.scope.pending())
            || self.inspection.as_ref().is_some_and(|i| i.video.is_some())
            || shrimply_project_document::project::has_unpublished_edits();
        #[cfg(target_arch = "wasm32")]
        let native = false;
        native
            || self.surface.frame_pending()
            || self.inspection.as_ref().is_some_and(|i| {
                i.waveform.is_none()
                    && i.audio.is_some()
                    && matches!(i.target, shrimply_inspector_core::InspectorTarget::Item(_))
            })
            || self.fullscreen_until.is_some()
            || self.inspector_state.performance.is_some()
    }

    pub fn poll(
        &mut self,
        bounds: &Layout,
        toasts: &mut nori_ui::ToastOverlay,
    ) -> (bool, Option<String>) {
        let update = self.session.poll();
        let mut redraw = update.playback_changed || update.title.is_some();
        if let Some(title) = update.title {
            self.title = Rc::new(title);
        }
        let now = Instant::now();
        let (platform_redraw, platform_error) = self.poll_platform(bounds, now);
        redraw |= platform_redraw;
        if bounds.scopes.is_some() && self.scope.is_console() {
            redraw |= self.console.refresh();
        }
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
            redraw = true;
        }
        let (inspector_redraw, inspector_error) =
            self.inspection.as_mut().map_or((false, None), |i| {
                i.poll(
                    &self.session.player_state,
                    #[cfg(target_arch = "wasm32")]
                    &self.media,
                )
            });
        redraw |= inspector_redraw;
        redraw |= self.timeline.poll(bounds.tracks.map(Rect::size));
        if let Some(notice) = update.version_notice {
            toasts.push(notice);
            redraw = true;
        }
        for error in update
            .audio_playback_stopped
            .into_iter()
            .chain(platform_error)
            .chain(inspector_error)
            .chain(self.timeline.take_error())
        {
            tracing::warn!(%error, "Nori session");
            toasts.push(error);
            redraw = true;
        }
        (redraw, update.recording_error)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_preview(&mut self) -> (bool, Vec<String>) {
        let media = self.media.poll(&mut self.surface);
        let mut redraw = media.toolbar_changed;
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
        (redraw, media.errors)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_platform(&mut self, bounds: &Layout, now: Instant) -> (bool, Vec<String>) {
        self.retiring.retain(|worker| !worker.poll_stopped());
        let (mut redraw, mut errors) = self.poll_preview();
        if self
            .meter
            .update(self.session.audio_levels.take_peaks(), now)
        {
            self.layers.meter.invalidate();
            redraw |= bounds.meter.is_some();
        }
        redraw |= self
            .inspection
            .as_mut()
            .and_then(|i| i.video.as_mut())
            .is_some_and(|video| video.poll());
        redraw |= self.scopes_visible && self.scope.pending();
        let imported = self.inspector.poll_bin_import();
        redraw |= imported.is_some() || self.surface.frame_pending();
        redraw |= self.timeline.poll_external_content();
        errors.extend(imported.and_then(Result::err));
        (redraw, errors)
    }

    #[cfg(target_arch = "wasm32")]
    fn poll_platform(&mut self, bounds: &Layout, now: Instant) -> (bool, Option<String>) {
        let state = player_state::snapshot(&self.session.player_state);
        let mut redraw = false;
        if bounds.meter.is_some()
            && (!state.playing || self.media.video.needs_frame(state))
            && self.meter.update(self.media.audio_peaks(), now)
        {
            self.layers.meter.invalidate();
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
                .filter(files, |f| media_bin_matches(&f.label, query));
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
        let (paint, _) = surface::selected_paint(
            &project,
            self.timeline.focused_video_address(),
            player_state::snapshot(&self.session.player_state).position,
        )
        .ok_or("No paint item is selected")?;
        self.surface.paint_toolbar_action(paint, action, value)
    }

    fn apply_interaction(&mut self, response: &surface::PreviewResponse) {
        #[cfg(target_arch = "wasm32")]
        shrimply_preview_render_core::playback::apply_interaction_edit(
            &self.session.player_state,
            response,
            &mut self.surface,
        );
        #[cfg(not(target_arch = "wasm32"))]
        self.media.apply_interaction(response, &mut self.surface);
    }

    pub(super) fn delete_preview_selection(&mut self) -> Result<(), String> {
        let clock = Self::preview_clock(&self.session.player_state);
        let response = self
            .surface
            .delete_selection(&mut self.session.project.borrow_mut(), clock)?;
        self.apply_interaction(&response);
        Ok(())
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
        if !self.panel_layout.get().inspector_visible || self.fullscreen {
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
            let _ = self.finish_preview_text_edit(true);
        }
        self.document = Rc::new(document);
        self.filter_files();
        changed
    }

    pub fn begin_preview_text_edit(
        &mut self,
        preview_bounds: Rect,
        window_point: Vec2,
        touch: bool,
    ) -> bool {
        let _ = self.finish_preview_text_edit(true);
        let address = {
            let project = self.session.project.borrow();
            timeline::selection_state::focused_video_address(
                &self.session.selection_state,
                &project,
            )
        };
        let Some(address) = address else {
            return false;
        };
        let target = shrimply_inspector_core::InspectorTarget::Item(address.clone());
        if self.document.target != target {
            return false;
        }
        let Some(control) = self
            .document
            .categories
            .iter()
            .flat_map(shrimply_inspector_core::InspectorCategory::controls)
            .find(|c| c.path == "/content/text")
            .cloned()
        else {
            return false;
        };
        let (clock, config) = self.input_config(preview_bounds.size());
        let info = {
            let project = self.session.project.borrow();
            self.surface.text_item_layout(
                &project,
                &address,
                clock,
                self.surface.layout(&project, config).viewport,
                None,
            )
        };
        let Some(info) = info.filter(|i| i.editable) else {
            return false;
        };
        let item_to_window =
            panko::Mat3::from_translation(preview_bounds.min) * info.item_to_preview;
        if !PreviewTextEdit::contains_item_point(
            info.item_bounds,
            item_to_window,
            window_point,
            PreviewTextEdit::hit_slop(touch),
        ) {
            return false;
        }
        let vertical = info.paragraph.is_vertical();
        let mut entry = crate::app::TextField::new(info.text).multiline();
        let to_window = Affine2::from_translation(preview_bounds.min) * info.paragraph_to_preview;
        entry.set_external_layout(info.paragraph, info.paragraph_bounds, to_window);
        if touch {
            use nori::input::{TouchChange, TouchPhase};
            let now = Instant::now();
            let _ = entry.touch(
                TouchChange {
                    id: 0,
                    point: window_point,
                    phase: TouchPhase::Begin,
                },
                now,
                false,
            );
            let _ = entry.touch(
                TouchChange {
                    id: 0,
                    point: window_point,
                    phase: TouchPhase::End,
                },
                now,
                false,
            );
        } else {
            let local = to_window.inverse().transform_point2(window_point);
            entry.press_at(info.paragraph_bounds, local, 1, false, false);
        }
        self.preview_text = Some(PreviewTextEdit {
            item: address,
            target,
            control,
            entry,
            item_bounds: info.item_bounds,
            item_to_window,
            clip_window: preview_bounds,
            vertical,
            dirty: false,
        });
        self.surface.invalidate();
        true
    }

    pub fn sync_preview_text_edit(&mut self) -> Result<(), String> {
        let Some((target, control, value)) = self.preview_text.as_mut().map(|edit| {
            edit.dirty = true;
            (
                edit.target.clone(),
                edit.control.clone(),
                edit.entry.display_or_preedit().to_owned(),
            )
        }) else {
            return Ok(());
        };
        self.inspector
            .set_basic_control_value(&target, &control, &value)?;
        self.surface.invalidate();
        Ok(())
    }

    pub fn finish_preview_text_edit(&mut self, commit: bool) -> Result<(), String> {
        let Some(mut edit) = self.preview_text.take() else {
            return Ok(());
        };
        self.surface.invalidate();
        if !edit.dirty {
            return Ok(());
        }
        if commit {
            if edit.entry.composing() {
                edit.entry.set_preedit("", None);
                self.inspector.set_basic_control_value(
                    &edit.target,
                    &edit.control,
                    edit.entry.text(),
                )?;
            }
            self.inspector
                .commit_basic_control(&edit.target, &edit.control)
        } else {
            self.inspector
                .set_basic_control_value(&edit.target, &edit.control, &edit.control.value)
        }
    }

    pub fn preview_selection(&self) -> Option<String> {
        self.surface
            .recognized_text(Self::preview_clock(&self.session.player_state))?
            .text()
    }

    pub fn preview_text_at(&self, preview_bounds: Rect, window_point: Vec2) -> bool {
        let clock = Self::preview_clock(&self.session.player_state);
        let layout = self.element_layout(preview_bounds);
        self.surface
            .text_at(clock, layout, window_point - preview_bounds.min)
    }

    pub fn ocr_text_entry(&self) -> Option<&nori_ui::text_entry::TextEntry> {
        let clock = Self::preview_clock(&self.session.player_state);
        Some(self.surface.recognized_text(clock)?.entry())
    }

    pub fn ocr_text_entry_mut(&mut self) -> Option<&mut nori_ui::text_entry::TextEntry> {
        let clock = Self::preview_clock(&self.session.player_state);
        Some(self.surface.recognized_text_mut(clock)?.entry_mut())
    }

    pub fn ocr_accent(&self) -> panko::Color {
        self.render_prefs.with(|p| p.text_selection_color.into())
    }

    pub fn is_preview_playing(&self) -> bool {
        Self::preview_clock(&self.session.player_state).moving
    }

    pub fn select_all_preview_text(&mut self) -> bool {
        let clock = Self::preview_clock(&self.session.player_state);
        self.surface.select_all_text(clock)
    }

    pub fn insert_preview_highlights(&mut self) -> Result<(), String> {
        let clock = Self::preview_clock(&self.session.player_state);
        let (duration, color) = self
            .render_prefs
            .with(|p| (p.default_visual_duration, p.text_selection_color));
        let mut candidate = self.session.project.borrow().clone();
        let items = {
            let Some(selection) = self.surface.recognized_text(clock) else {
                return Err(
                    shrimply_i18n::text("Select text again on the current frame").into_owned(),
                );
            };
            selection.insert_highlights(&mut candidate, clock.position, duration, color)?
        };
        shrimply_project_document::project::commit_edit_checked(
            &candidate,
            "create-ocr-highlights",
        )?;
        let focus = items.first().cloned();
        *self.session.project.borrow_mut() = candidate;
        timeline::selection_state::set_selected_item_addresses(
            &self.session.selection_state,
            &self.session.project.borrow(),
            items,
            focus,
        );
        self.surface.clear_text_selection();
        player_state::refresh_project(
            &self.session.player_state,
            player_state::ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    fn preview_clock(player: &player_state::SharedPlayerState) -> Clock {
        let state = player_state::snapshot(player);
        Clock {
            revision: state.revision,
            position: state.position,
            moving: state.playing || state.scrubbing,
        }
    }

    fn input_config(&self, size: Vec2) -> (Clock, Configuration) {
        self.render_prefs.with(|prefs| {
            Self::preview_config(&self.session.player_state, self.fullscreen, size, prefs)
        })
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
                snap_radius: prefs.snap_radius_px().map(|radius| radius as f32),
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
        let (clock, config) = self.input_config(size);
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
            preview_text: self.preview_text.as_mut(),
            #[cfg(not(target_arch = "wasm32"))]
            video: VideoSource {
                media: Some(&self.media),
                frame: self.frame.as_ref(),
                stream: None,
            },
            #[cfg(not(target_arch = "wasm32"))]
            shared_extent: self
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
    shared_extent: Vec2,
    surface: &'a mut Surface,
    preview_text: Option<&'a mut PreviewTextEdit>,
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
        let (clock, config) =
            Editor::preview_config(self.player_state, self.fullscreen, bounds.size(), prefs);
        let project = self.project.borrow();
        let selected = self
            .selection
            .filter(|_| self.preview_text.is_none())
            .and_then(|s| timeline::selection_state::focused_video_address(s, &project));
        let frame = self.surface.prepare_frame(
            &project,
            selected.as_ref(),
            clock,
            config,
            &mut ui.controls.animating,
        )?;
        let layout = frame.layout;
        let content = layout.viewport.content_rect.size();
        #[cfg(not(target_arch = "wasm32"))]
        let image = self.video.view(
            gpu,
            content.max(layout.fit.content_rect.size()),
            content,
            self.shared_extent,
            scale,
            prefs,
        )?;
        #[cfg(not(target_arch = "wasm32"))]
        let video = image.as_ref().map(|(view, sampling)| (view, *sampling));
        #[cfg(target_arch = "wasm32")]
        let view = self.media.video.preview(
            &mut self.media.sources.borrow_mut(),
            &project,
            player_state::snapshot(self.player_state),
            &mut gpu.renderer,
            None,
        )?;
        #[cfg(target_arch = "wasm32")]
        let video = {
            let size = view.texture().size();
            let sampling = surface::video_sampling(
                content,
                scale,
                [size.width, size.height],
                prefs.preview_upsample_method,
                prefs.preview_downsample_method,
            );
            Some((view, sampling))
        };
        let text = self.preview_text.and_then(|edit| {
            let info = frame.text_layout(&edit.item, edit.entry.display_or_preedit())?;
            Some((edit, info))
        });
        ui.draw(
            surface::Preview {
                frame,
                video,
                captions: CaptionAppearance {
                    preview_rect: layout.surface_rect,
                    font_size: prefs.caption_font_size,
                    background_color: prefs.caption_background_color,
                    bottom_inset: 0.0,
                },
                shadow_size: prefs.preview_shadow_size_px,
                pixel_scale: scale,
            },
            bounds,
        );
        if let Some((edit, info)) = text {
            edit.draw(ui, bounds.min, layout.clip_rect, info);
        }
        Ok(())
    }
}

use web_time::Instant;
