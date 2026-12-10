use crate::gpu::{Gpu, VideoFrame};
use ika::{
    draw::Corners,
    gpu::{canvas::Canvas, scene::ImageSampling},
};
use nori::split::{Axis, Split};
use panko::{Affine2, Color, Vec2, vec2};
use shrimply_components_core::layout::INSPECTOR_MIN_WIDTH;
use shrimply_components_nori::{Rect, canvas::ika_rect};
use shrimply_cross_ui_core::editor::EditorSession;
use shrimply_editor_state::{
    player_state,
    preferences::{self, EditorLayout},
};
use shrimply_inspector_core::{InspectorAnalysisBackend, InspectorController};
use shrimply_inspector_ffi::InspectorHost;
use shrimply_preview_interaction_nori::{
    captions::CaptionAppearance,
    surface::{self, Clock, Configuration, PointerEvent, Surface},
};
use shrimply_preview_render_core::{playback::PreviewMedia, worker::VideoEvent};
use shrimply_timeline_nori::{
    self as timeline,
    scene::{self, Scene},
};
use std::sync::Arc;

const PREVIEW_MIN: f32 = 230.0;
const TIMELINE_MIN: f32 = 140.0;
const TRANSPORT_HEIGHT: f32 = 52.0;
const TIMELINE_TOOLBAR: f32 = 42.0;

pub struct Editor {
    pub session: EditorSession,
    pub timeline: Scene,
    pub inspector: InspectorController,
    pub view: EditorLayout,
    pub fullscreen: bool,
    media: PreviewMedia<VideoFrame>,
    surface: Surface,
    frame: Option<VideoFrame>,
    media_files: Option<(u64, Vec<(String, String)>)>,
}

pub struct Layout {
    pub body: Rect,
    pub top: Rect,
    pub inspector: Option<Split>,
    pub timeline: Option<Split>,
    pub viewer: Rect,
    pub preview: Rect,
    pub transport: Rect,
    pub track_toolbar: Option<Rect>,
    pub tracks: Option<Rect>,
}

impl Layout {
    pub fn position(&self, axis: Axis, leading: f32) -> f32 {
        match axis {
            Axis::Horizontal => Axis::Horizontal
                .split(self.top, leading, [INSPECTOR_MIN_WIDTH, PREVIEW_MIN])
                .leading
                .width(),
            Axis::Vertical => {
                let leading = Axis::Vertical
                    .split(self.body, leading, [PREVIEW_MIN, TIMELINE_MIN])
                    .leading
                    .height();
                (1.0 - leading / Axis::Vertical.available(self.body).max(1.0)).clamp(0.05, 0.95)
            }
        }
    }

    pub fn new(body: Rect, view: EditorLayout, fullscreen: bool) -> Self {
        let timeline = (view.timeline_visible && !fullscreen).then(|| {
            let available = Axis::Vertical.available(body);
            Axis::Vertical.split(
                body,
                (1.0 - view.timeline_fraction) * available,
                [PREVIEW_MIN, TIMELINE_MIN],
            )
        });
        let top = timeline.as_ref().map_or(body, |split| split.leading);
        let inspector = (view.inspector_visible && !fullscreen).then(|| {
            Axis::Horizontal.split(
                top,
                view.inspector_width,
                [INSPECTOR_MIN_WIDTH, PREVIEW_MIN],
            )
        });
        let viewer = inspector.as_ref().map_or(top, |split| split.trailing);
        let transport_height = TRANSPORT_HEIGHT.min(viewer.height());
        let preview = Rect::from_xywh(
            viewer.left(),
            viewer.top(),
            viewer.width(),
            viewer.height() - transport_height,
        );
        let transport = Rect::from_xywh(
            viewer.left(),
            preview.bottom(),
            viewer.width(),
            transport_height,
        );
        let (track_toolbar, tracks) = timeline.as_ref().map_or((None, None), |split| {
            let bounds = split.trailing;
            let height = bounds.height().min(TIMELINE_TOOLBAR);
            (
                Some(Rect::from_xywh(
                    bounds.left(),
                    bounds.top(),
                    bounds.width(),
                    height,
                )),
                Some(Rect::from_xywh(
                    bounds.left(),
                    bounds.top() + height,
                    bounds.width(),
                    bounds.height() - height,
                )),
            )
        });
        Self {
            body,
            top,
            inspector,
            timeline,
            viewer,
            preview,
            transport,
            track_toolbar,
            tracks,
        }
    }
}

impl Editor {
    pub fn new(session: EditorSession, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let view = preferences::snapshot(&session.preferences).editor_layout;
        let mut timeline = Scene::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
            session.preferences.clone(),
            session.property_clipboard.clone(),
            session.playback_performance.clone(),
        );
        timeline.set_wake(wake.clone());
        timeline.set_recording_available(true, false);
        let inspector = InspectorController::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
        )
        .with_preferences(session.preferences.clone())
        .with_property_clipboard(session.property_clipboard.clone());
        let surface = Surface::new(&session.selection_state);
        let media = PreviewMedia::new(
            session.project.clone(),
            session.player_state.clone(),
            Some(session.playback_performance.clone()),
            session.preferences.clone(),
            false,
            |project, config, observer| {
                #[cfg(not(target_os = "macos"))]
                {
                    shrimply_preview_render_vulkan::worker::spawn_worker(
                        project,
                        config,
                        observer,
                        Some(wake),
                    )
                }
                #[cfg(target_os = "macos")]
                {
                    let (commands, events, _) = shrimply_preview_render_metal::spawn_worker(
                        project,
                        config,
                        observer,
                        Some(wake),
                    );
                    (commands, events)
                }
            },
        );
        Self {
            session,
            view,
            timeline,
            inspector,
            media,
            surface,
            frame: None,
            media_files: None,
            fullscreen: false,
        }
    }

    pub fn poll(&mut self, bounds: &Layout) -> (bool, Option<String>) {
        let update = self.session.poll(true);
        let media = self
            .media
            .poll_with_surface(|apply| apply(&mut self.surface));
        let mut redraw = update.title.is_some() || media.toolbar_changed;
        let state = player_state::snapshot(&self.session.player_state);
        if self
            .media_files
            .as_ref()
            .is_some_and(|(revision, _)| *revision != state.revision)
        {
            self.media_files = None;
            redraw = true;
        }
        if let Some(event) = media.visual {
            redraw = true;
            match event {
                VideoEvent::Frame { frame, .. } => self.frame = Some(frame),
                VideoEvent::Clear { .. } => self.frame = None,
                _ => {}
            }
        }
        let imported = self.inspector.poll_bin_import();
        redraw |= imported.is_some();
        redraw |= state.playing;
        redraw |= self.surface.frame_pending();
        redraw |= self.timeline.poll_external_content();
        // The desktop scene is drawn directly and has no external event consumer.
        drop(self.timeline.drain_external_import_events());
        redraw |= match bounds.tracks {
            Some(bounds) => self.timeline.needs_redraw(bounds.size()),
            None => self.timeline.maintain_recording(),
        };

        (
            redraw,
            update
                .audio_playback_stopped
                .or(update.recording_error)
                .or(update.version_notice)
                .or_else(|| imported.and_then(Result::err))
                .or_else(|| media.errors.into_iter().next())
                .or_else(|| self.timeline.take_error()),
        )
    }

    pub fn add_bin_files(&self, paths: Vec<std::path::PathBuf>) -> Result<(), String> {
        self.inspector.clone().for_media_bin().add_bin_files(paths)
    }

    pub fn media_files(&mut self) -> &[(String, String)] {
        let revision = player_state::snapshot(&self.session.player_state).revision;
        &self
            .media_files
            .get_or_insert_with(|| {
                let section =
                    shrimply_inspector_core::project::media_bin(&self.session.project.borrow());
                let files = section
                    .controls
                    .into_iter()
                    .filter(|control| !control.path.is_empty())
                    .map(|control| (control.path, control.value))
                    .collect();
                (revision, files)
            })
            .1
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

    fn preview_config(
        &self,
        size: Vec2,
        prefs: &preferences::PreferencesSnapshot,
    ) -> (Clock, Configuration) {
        let state = player_state::snapshot(&self.session.player_state);
        (
            Clock {
                revision: state.revision,
                position: state.position,
                moving: state.playing || state.scrubbing,
            },
            Configuration {
                size,
                padding: prefs.preview_padding_px,
                guides_visible: prefs.preview_guides_visible,
                fullscreen: self.fullscreen,
                snap_enabled: prefs.timeline_magnet == "true",
                snap_radius: prefs.timeline_snap_radius_px as f32,
                navigation_enabled: prefs.preview_zoom_pan_enabled,
                text_selection_color: prefs.text_selection_color,
            },
        )
    }

    pub fn preview_event(&mut self, size: Vec2, event: PointerEvent<'_>) -> Result<(), String> {
        let prefs = preferences::snapshot(&self.session.preferences);
        let (clock, config) = self.preview_config(size, &prefs);
        let response = {
            let mut project = self.session.project.borrow_mut();
            let selected = timeline::selection_state::focused_video_address(
                &self.session.selection_state,
                &project,
            );
            self.surface
                .pointer(&mut project, selected.as_ref(), clock, config, event)?
        };
        self.media
            .apply_interaction(&response, |apply| apply(&mut self.surface));
        Ok(())
    }

    pub fn draw_preview(
        &mut self,
        canvas: &Canvas,
        gpu: &mut Gpu,
        bounds: Rect,
        scale: f32,
    ) -> Result<(), String> {
        if bounds.size().min_element() <= 0.0 {
            return Ok(());
        }
        let prefs = preferences::snapshot(&self.session.preferences);
        let (clock, config) = self.preview_config(bounds.size(), &prefs);
        let project = self.session.project.borrow();
        let layout = self.surface.layout(&project, config);
        let content_rect = layout.viewport.content_rect;
        self.media.set_preview_extent(Some(
            (layout.fit.content_rect.size() * scale)
                .round()
                .max(Vec2::ONE)
                .as_uvec2()
                .to_array(),
        ));
        let sampling = self.frame.as_ref().map_or(ImageSampling::Linear, |frame| {
            #[cfg(target_os = "macos")]
            let size = [frame.size.0, frame.size.1];
            #[cfg(not(target_os = "macos"))]
            let size = [frame.width, frame.height];
            surface::video_sampling(
                content_rect.size(),
                scale,
                size,
                prefs.preview_upsample_method,
                prefs.preview_downsample_method,
            )
        });
        let image = gpu.video_view(self.frame.as_ref(), sampling == ImageSampling::Trilinear)?;
        canvas.save();
        canvas.clip_rect(ika_rect(bounds), Corners::Round(0.0));
        canvas.transform(Affine2::from_translation(bounds.min));
        surface::draw_background(
            canvas,
            surface::BackgroundAppearance {
                content_rect,
                clip_rect: layout.clip_rect,
                background: Color::BLACK,
                shadow_size: prefs.preview_shadow_size_px,
                pixel_scale: scale,
            },
        );
        if let Some(image) = image {
            canvas.save();
            canvas.clip_rect(ika_rect(layout.clip_rect), Corners::Round(0.0));
            canvas.image_view_premultiplied(ika_rect(content_rect), &image, 1.0, sampling);
            canvas.restore();
        }
        let selected = timeline::selection_state::focused_video_address(
            &self.session.selection_state,
            &project,
        );
        let result = self.surface.draw_overlay(
            canvas,
            &project,
            selected.as_ref(),
            clock,
            config,
            CaptionAppearance {
                preview_rect: Rect::from_min_size(Vec2::ZERO, bounds.size()),
                font_size: prefs.caption_font_size,
                background_color: prefs.caption_background_color,
                bottom_inset: 0.0,
            },
            None,
            |_| {},
        );
        self.surface.take_frame_pending();
        canvas.restore();
        result
    }

    pub fn draw_tracks(&mut self, canvas: &Canvas, bounds: Rect, accent_color: Color) {
        if bounds.size().min_element() <= 0.0 {
            return;
        }
        canvas.save();
        canvas.clip_rect(ika_rect(bounds), Corners::Round(0.0));
        canvas.translate(bounds.min);
        self.timeline.draw_frame(
            canvas,
            vec2(bounds.width(), bounds.height()),
            scene::Frame {
                before_seek: None,
                accent_color,
                active_audio_recording_key: None,
                active_video_recording_key: None,
                live_recording: None,
                live_video_recording: None,
            },
        );
        canvas.restore();
    }
}

pub struct DesktopInspector;

impl InspectorHost for DesktopInspector {
    fn format_date(seconds: i64) -> Option<String> {
        use std::process::Command;
        let seconds = seconds.to_string();
        #[cfg(target_os = "linux")]
        let result = Command::new("date")
            .args(["-d", &format!("@{seconds}"), "+%x %X"])
            .output()
            .ok()?;
        #[cfg(target_os = "macos")]
        let result = Command::new("date")
            .args(["-r", &seconds, "+%x %X"])
            .output()
            .ok()?;
        #[cfg(windows)]
        let result = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "[DateTimeOffset]::FromUnixTimeSeconds({seconds}).LocalDateTime.ToString('G')"
                ),
            ])
            .output()
            .ok()?;
        if !result.status.success() {
            return None;
        }
        Some(String::from_utf8(result.stdout).ok()?.trim().to_owned())
    }

    fn analysis_backend() -> InspectorAnalysisBackend {
        InspectorAnalysisBackend::default()
    }
}
