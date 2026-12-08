use panko::Color;
use shrimply_components_nori::{
    canvas::{Vec2, vec2},
    cursor::SoftwareCursor,
};
use shrimply_editor_state::{
    player_state::{self, SharedPlayerState},
    preferences::SharedPreferences,
};
use shrimply_playback_performance as playback_performance;
#[cfg(target_os = "linux")]
use shrimply_pointer_lock_wayland::WaylandPointerLock;
pub use shrimply_preview_render_core::capture::RgbaFrame as RenderedVideoFrame;
use shrimply_project_document::project::Project;
use shrimply_surface_gl::TimelineRenderer;
use shrimply_timeline_edit::selection_state::SharedSelectionState;
pub use shrimply_timeline_nori::scene::PointerButton as ToolkitPointerButton;
use shrimply_timeline_nori::{
    ContextMenu, ContextMenuAction, ContextMenuControl, ContextMenuRequest, TrackAddAction,
    TrackAddOutcome, VideoFrameSelection,
    external_content::{ExternalDrop, ExternalDropAction},
    metrics::*,
    scene::{
        ClipSpeedAdjustment, Event, Frame, KeyAction, PointerButton, Scene, TimelineModifiers,
        TrackAddMenuRequest, TrackDeletion,
    },
    view::{TimelineCursor, TimelineScrollEvent, TimelineScrollInput},
};
#[cfg(any(target_os = "linux", windows))]
use shrimply_video_recording as video_recording;
#[cfg(target_os = "linux")]
use std::ffi::c_void;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

#[repr(u8)]
pub enum TrackFileImport {
    Started = 1,
    ConfirmRemux,
}

pub struct TrackAddMenuPresentation {
    pub kind: shrimply_timeline_edit::TrackKind,
    pub x: f32,
    pub y: f32,
    pub bottom_sheet: bool,
}

/// Qt owns the GL context and native pointer capture; Scene owns timeline behavior.
pub struct ToolkitTimeline {
    scene: Scene,
    renderer: TimelineRenderer,
    project: Rc<RefCell<Project>>,
    player: SharedPlayerState,
    selection: SharedSelectionState,
    context_menu: ContextMenu,
    context_menu_request: Option<(Vec2, bool)>,
    track_add_request: Option<TrackAddMenuRequest>,
    track_add_presentation: Option<TrackAddMenuPresentation>,
    track_remux_request: Option<shrimply_timeline_nori::import_queue::BatchId>,
    source_deletion: Option<shrimply_timeline_nori::import_queue::SourceDeletion>,
    interaction_error: Option<String>,
    video_recording: Option<video_recording::VideoRecording>,
    #[cfg(windows)]
    native_window: usize,
    deletion: Option<TrackDeletion>,
    #[cfg(target_os = "linux")]
    pointer_lock: Option<WaylandPointerLock>,
    pointer_lock_origin: Option<Vec2>,
}

impl ToolkitTimeline {
    pub fn new(
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        performance: playback_performance::SharedCollector,
        selection: SharedSelectionState,
        preferences: SharedPreferences,
        clipboard: shrimply_property_transfer::SharedClipboard,
    ) -> Self {
        let mut scene = Scene::new(
            project.clone(),
            player.clone(),
            selection.clone(),
            preferences,
            clipboard,
            performance,
        );
        scene.set_stabilization_handler(shrimply_visual_core::stabilization::request);
        Self {
            scene,
            renderer: TimelineRenderer::new(),
            project,
            player,
            selection,
            context_menu: ContextMenu::default(),
            context_menu_request: None,
            track_add_request: None,
            track_add_presentation: None,
            track_remux_request: None,
            source_deletion: None,
            interaction_error: None,
            video_recording: None,
            #[cfg(windows)]
            native_window: 0,
            deletion: None,
            #[cfg(target_os = "linux")]
            pointer_lock: None,
            pointer_lock_origin: None,
        }
    }

    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        accent_color: Color,
        native_window: usize,
        force_redraw: bool,
    ) -> Result<(), String> {
        #[cfg(windows)]
        {
            self.native_window = native_window;
        }
        #[cfg(not(windows))]
        let _ = native_window;
        self.poll_video_recording();
        self.poll_pointer_lock();
        let size = vec2(width as f32 / scale, height as f32 / scale);
        if !force_redraw && !self.scene.needs_redraw(size) {
            return Ok(());
        }
        self.renderer.draw(
            panko::UVec2::new(width.max(1), height.max(1)),
            scale,
            shrimply_cross_ui_theme::current().view_bg,
            |painter| {
                self.scene.draw_frame(
                    painter.canvas(),
                    size,
                    Frame {
                        before_seek: None,
                        accent_color,
                        active_audio_recording_key: None,
                        active_video_recording_key: None,
                        live_recording: None,
                        live_video_recording: None,
                    },
                );
            },
        )?;
        let requests = self.scene.take_requests();
        if let Some((point, touch)) = requests.context_menu {
            self.prepare_context_menu_for_input(point, touch);
            if !self.context_menu.sections.is_empty() {
                self.context_menu_request = Some((point, touch));
            }
        }
        if requests.pause_playback {
            player_state::set_playing(&self.player, false);
        }
        if let Some(request) = requests.audio_record
            && let Err(error) = self
                .scene
                .toggle_audio_recording_at(request.key, request.position)
        {
            self.interaction_error = Some(format!("Could not record audio: {error}"));
        }
        if let Some(request) = requests.video_record
            && let Err(error) = self
                .scene
                .toggle_video_recording_at(request.key, request.position)
        {
            self.interaction_error = Some(format!("Could not record video: {error}"));
        }
        if let Some(request) = requests.track_add {
            self.track_add_presentation = Some(TrackAddMenuPresentation {
                kind: request.key.kind,
                x: request.point.x,
                y: request.point.y,
                bottom_sheet: shrimply_components_core::layout::menu_uses_bottom_sheet(
                    if request.touch { "touch" } else { "pointer" },
                ),
            });
            self.track_add_request = Some(request);
        }
        if let Err(error) = self.apply_video_recording_commands() {
            self.interaction_error = Some(format!("Could not record video: {error}"));
        }
        Ok(())
    }

    fn poll_video_recording(&mut self) {
        loop {
            let event = match self
                .video_recording
                .as_ref()
                .map(video_recording::VideoRecording::try_event)
            {
                Some(Ok(event)) => event,
                Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => return,
                Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                    video_recording::VideoRecordingEvent::Finished(Err(
                        "Screen capture stopped without a final event".into(),
                    ))
                }
            };
            let terminal = matches!(
                event,
                video_recording::VideoRecordingEvent::Cancelled
                    | video_recording::VideoRecordingEvent::Finished(_)
            );

            let result = self.scene.handle_video_recording_event(event);
            if terminal {
                self.video_recording = None;
            }
            if let Err(error) = result.and_then(|()| self.apply_video_recording_commands()) {
                self.interaction_error = Some(format!("Could not record video: {error}"));
            }
            if terminal {
                return;
            }
        }
    }

    fn apply_video_recording_commands(&mut self) -> Result<(), String> {
        while let Some(command) = self.scene.take_video_recording_command() {
            match command {
                shrimply_timeline_nori::recording::VideoRecordingCommand::Start { fps, source } => {
                    if self.video_recording.is_some() {
                        return Err("A video recording is already active".into());
                    }
                    #[cfg(target_os = "linux")]
                    let result = video_recording::VideoRecording::start(fps, source.as_deref());
                    #[cfg(windows)]
                    let result = video_recording::VideoRecording::start(
                        fps,
                        source.as_deref(),
                        self.native_window,
                    );
                    match result {
                        Ok(recording) => self.video_recording = Some(recording),
                        Err(error) => self.scene.handle_video_recording_event(
                            shrimply_timeline_nori::recording::VideoRecordingEvent::Finished(Err(
                                error,
                            )),
                        )?,
                    }
                }
                shrimply_timeline_nori::recording::VideoRecordingCommand::Stop => {
                    if let Some(recording) = self.video_recording.as_ref() {
                        recording.stop();
                    }
                }
            }
        }
        Ok(())
    }

    pub fn take_track_add_menu(&mut self) -> Option<TrackAddMenuPresentation> {
        self.track_add_presentation.take()
    }
    pub fn activate_track_add_action(&mut self, action: TrackAddAction) -> Result<bool, String> {
        let request = self
            .track_add_request
            .as_ref()
            .ok_or("Track add menu is no longer active")?;
        self.scene
            .activate_track_add_at(request.key, action, request.position)
            .map(|outcome| outcome != TrackAddOutcome::Unchanged)
    }
    pub fn import_track_file(&mut self, path: PathBuf) -> Result<TrackFileImport, String> {
        let request = self
            .track_add_request
            .as_ref()
            .ok_or("Track add menu is no longer active")?;
        if self.track_remux_request.is_some() {
            return Err("A track import is already awaiting confirmation".into());
        }
        let started =
            self.scene
                .import_track_file_at(path, &request.import_targets, request.position)?;
        if started.needs_remux {
            self.track_remux_request = Some(started.batch);
            Ok(TrackFileImport::ConfirmRemux)
        } else {
            Ok(TrackFileImport::Started)
        }
    }
    pub fn confirm_track_remux(&mut self, remux: bool) -> Result<(), String> {
        let batch = self
            .track_remux_request
            .take()
            .ok_or("Track remux request is no longer active")?;
        self.scene.confirm_import_remux(batch, remux)
    }
    pub fn poll_external_imports(&mut self) -> Option<String> {
        self.scene.poll_external_content();
        drop(self.scene.drain_external_import_events());
        self.scene.take_error()
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.interaction_error
            .take()
            .or_else(|| self.scene.take_error())
    }

    pub fn take_source_deletion(&mut self) -> bool {
        if self.source_deletion.is_some() {
            return false;
        }
        self.source_deletion = self.scene.take_source_deletion();
        self.source_deletion.is_some()
    }

    pub fn source_deletion_path(&self) -> Option<&std::path::Path> {
        self.source_deletion
            .as_ref()
            .map(|request| request.source())
    }

    pub fn confirm_source_deletion(&mut self, delete: bool) -> Result<(), String> {
        let request = self
            .source_deletion
            .take()
            .ok_or("Source deletion request is no longer active")?;
        if delete {
            request.delete()?;
        }
        Ok(())
    }

    fn poll_pointer_lock(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some((x, y)) = self
            .pointer_lock
            .as_mut()
            .and_then(WaylandPointerLock::poll)
        {
            self.scene.event(Event::RelativeMotion {
                delta: vec2(x as f32, y as f32),
            });
        }
    }
    pub fn relative_motion(&mut self, x: f32, y: f32) {
        self.scene
            .event(Event::RelativeMotion { delta: vec2(x, y) });
    }
    pub fn touch(&mut self, changes: Vec<shrimply_components_nori::input::TouchChange>) {
        self.scene.event(Event::Touch(changes));
    }
    pub fn cancel_input(&mut self) {
        self.scene.event(Event::Cancel);
    }
    pub fn pointer_move(&mut self, x: f32, y: f32, ctrl: bool, shift: bool) {
        self.scene.event(Event::Motion {
            point: vec2(x, y),
            modifiers: TimelineModifiers { ctrl, shift },
        });
    }
    pub fn pointer_cursor(&self) -> TimelineCursor {
        self.scene.pointer_cursor()
    }
    pub fn pointer_leave(&mut self) {
        self.scene.event(Event::Leave);
    }
    pub fn pointer_press(
        &mut self,
        button: PointerButton,
        x: f32,
        y: f32,
        ctrl: bool,
        shift: bool,
    ) {
        self.scene.event(Event::Press {
            point: vec2(x, y),
            double: false,
            modifiers: TimelineModifiers { ctrl, shift },
            button,
        });
    }
    pub fn pointer_release(
        &mut self,
        button: PointerButton,
        x: f32,
        y: f32,
        ctrl: bool,
        shift: bool,
    ) {
        self.scene.event(Event::Release {
            point: vec2(x, y),
            modifiers: TimelineModifiers { ctrl, shift },
            button,
        });
    }
    /// # Safety
    /// Pointers must belong to the live Wayland connection and remain valid until capture ends.
    #[cfg(target_os = "linux")]
    pub unsafe fn begin_pointer_lock(
        &mut self,
        display: *mut c_void,
        surface: *mut c_void,
        seat: *mut c_void,
        cursor: SoftwareCursor,
    ) -> bool {
        if self.pointer_lock.is_some() {
            return true;
        }
        let Some(lock) = (unsafe { WaylandPointerLock::new(display, surface, seat) }) else {
            return false;
        };
        let position = self.scene.pointer_state().position.unwrap_or(Vec2::ZERO);
        self.scene.begin_relative_pointer(position, cursor);
        self.pointer_lock = Some(lock);
        self.pointer_lock_origin = Some(position);
        true
    }
    #[cfg(windows)]
    pub fn begin_pointer_lock(&mut self, cursor: SoftwareCursor) -> bool {
        if self.pointer_lock_origin.is_some() {
            return true;
        }
        let position = self.scene.pointer_state().position.unwrap_or(Vec2::ZERO);
        self.scene.begin_relative_pointer(position, cursor);
        self.pointer_lock_origin = Some(position);
        true
    }
    pub fn end_pointer_lock(&mut self, ctrl: bool, shift: bool) {
        self.poll_pointer_lock();
        #[cfg(target_os = "linux")]
        let Some(mut lock) = self.pointer_lock.take() else {
            return;
        };
        let origin = self
            .pointer_lock_origin
            .take()
            .expect("Pointer lock must have an origin");
        let cursor = self
            .scene
            .end_relative_pointer()
            .expect("Pointer lock must own a software cursor");
        #[cfg(target_os = "linux")]
        lock.restore_cursor_with_offset(
            f64::from(cursor.x - origin.x),
            f64::from(cursor.y - origin.y),
        );
        #[cfg(windows)]
        let _ = (origin, cursor);
        #[cfg(target_os = "linux")]
        drop(lock);
        if let Some(point) = self.scene.pointer_state().position {
            self.scene.event(Event::Release {
                point,
                button: PointerButton::Middle,
                modifiers: TimelineModifiers { ctrl, shift },
            });
        }
    }
    pub fn scroll(&mut self, dx: f32, dy: f32, ctrl: bool, shift: bool) {
        self.scene
            .event(Event::Modifiers(TimelineModifiers { ctrl, shift }));
        self.scene.event(Event::Scroll(TimelineScrollEvent {
            delta: vec2(
                dx * SCROLL_PIXELS_PER_STEP as f32,
                dy * SCROLL_PIXELS_PER_STEP as f32,
            ),
            ctrl,
            pointer: self.scene.pointer_state().position,
            input: TimelineScrollInput::Wheel,
        }));
    }
    pub fn key_action(&mut self, action: KeyAction) -> Result<Option<ContextMenuRequest>, String> {
        let request = self.scene.key_action(action)?;
        if matches!(request, Some(ContextMenuRequest::DeleteTracks { .. })) {
            self.deletion = Some(self.scene.track_deletion());
        }
        Ok(request)
    }
    pub fn tools_progress(&self) -> f64 {
        self.scene.tools_progress()
    }
    pub fn audio_monitor_progress(&self) -> f64 {
        self.scene.audio_monitor_progress()
    }
    pub fn prepare_context_menu(&mut self, x: f32, y: f32) {
        self.prepare_context_menu_for_input(vec2(x, y), false);
    }
    fn prepare_context_menu_for_input(&mut self, point: Vec2, touch: bool) {
        self.context_menu = self.scene.prepare_context_menu_with_cameras(
            point,
            touch,
            video_recording::camera_devices,
        );
        self.deletion = None;
    }
    pub fn take_context_menu(&mut self) -> Option<(Vec2, bool)> {
        self.context_menu_request.take()
    }
    pub fn context_menu(&self) -> &ContextMenu {
        &self.context_menu
    }
    pub fn set_context_menu_control(
        &mut self,
        control: ContextMenuControl,
        value: f64,
    ) -> Result<(), String> {
        self.scene.set_context_menu_control(control, value)
    }
    pub fn clip_speed_adjustment(&self) -> Result<ClipSpeedAdjustment, String> {
        self.scene.clip_speed_adjustment()
    }
    pub fn apply_clip_speed(
        &mut self,
        adjustment: &ClipSpeedAdjustment,
        percentage: f64,
    ) -> Result<(), String> {
        self.scene.apply_clip_speed(adjustment, percentage)
    }
    pub fn activate_context_menu_action(
        &mut self,
        action: ContextMenuAction,
    ) -> Result<Option<ContextMenuRequest>, String> {
        let request = self.scene.activate_context_menu_action(action)?;
        if matches!(request, Some(ContextMenuRequest::DeleteFoldedTrack { .. })) {
            self.deletion = Some(self.scene.track_deletion());
        }
        Ok(request)
    }
    pub fn render_context_video_frame(
        &self,
        selection: VideoFrameSelection,
    ) -> Result<RenderedVideoFrame, String> {
        let (project, position, ids) =
            shrimply_timeline_nori::video_selection::prepare_selected_video_frame(
                &self.project,
                &self.player,
                &self.selection,
                selection,
            );
        shrimply_preview_render_vulkan::Compositor::new()?.render_rgba(
            &project,
            position,
            Some(shrimply_preview_render_core::CaptureTarget::Items(ids)),
            &std::sync::atomic::AtomicBool::new(false),
        )
    }
    pub fn context_file_path(&self) -> Option<PathBuf> {
        self.scene.context_file_path()
    }
    pub fn delete_context_folded_track(&mut self) -> Result<(), String> {
        let deletion = self.deletion.take().ok_or("No track deletion is pending")?;
        self.scene.confirm_delete_selected_tracks(deletion)
    }
    pub fn preview_external_drop(&mut self, content: Option<ExternalDrop>, point: Vec2) -> bool {
        self.scene.preview_external_drop(content, point)
    }

    pub fn drop_external(
        &mut self,
        content: ExternalDrop,
        point: Vec2,
    ) -> Result<TrackFileImport, String> {
        if self.track_remux_request.is_some() {
            self.scene.preview_external_drop(None, point);
            return Err("A track import is already awaiting confirmation".into());
        }
        match self.scene.perform_external_drop(content, Some(point))? {
            ExternalDropAction::ConfirmRemux { batch } => {
                self.track_remux_request = Some(batch);
                Ok(TrackFileImport::ConfirmRemux)
            }
            ExternalDropAction::Complete | ExternalDropAction::Importing(_) => {
                Ok(TrackFileImport::Started)
            }
        }
    }

    pub fn paste_context_clipboard_text(&mut self, text: String) -> Result<(), String> {
        self.scene.paste_context_text(text)
    }
    pub fn destroy(&mut self) {
        self.end_pointer_lock(false, false);
        self.scene.suspend();
        self.renderer.destroy();
    }
}
