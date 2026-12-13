use super::*;
use ika::gpu::{canvas::Canvas, scene::SurfacePresenter, wgpu};
use panko_core::Time;
use serde_json::{Value, json};
use web_sys::OffscreenCanvas;

#[wasm_bindgen(module = "/web/media.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn encode(
        handle: Handle,
        size: Option<js_sys::Array>,
        fps: f64,
        bitrate: u32,
        tracks: js_sys::Array,
        decoded: &js_sys::Map,
        duration: f64,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    fn ready(job: &JsValue) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch)]
    fn submit(
        job: &JsValue,
        canvas: Option<&OffscreenCanvas>,
        timestamp: f64,
        end: f64,
    ) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    fn png_output(handle: Option<Handle>) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn save_png(output: JsValue, canvas: Option<&OffscreenCanvas>) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    async fn finish(job: JsValue, save: bool) -> Result<(), JsValue>;
}

impl crate::app::export::Page {
    pub(in crate::app) fn browser_schema(&self) -> Value {
        let video = self.selected_audio.is_none();
        let bitrate = &self.values["bitrate"];
        let rate = bitrate
            .as_u64()
            .or_else(|| bitrate.as_str()?.parse().ok())
            .unwrap_or(8)
            .clamp(1, 100);
        json!({"title":"Export WebM","filename":format!("{}.webm",self.project.name),"submit_label":"Export",
        "groups":[{"label":"Video","visible":video}],"fields":[{"id":"bitrate","widget":"number","label":"Bitrate (Mbps)","value":rate,"range":[1,100,1],"visible":video,"group":"Video"}],
        "values":{"bitrate":rate}})
    }
}

enum Output {
    WebM { job: JsValue, decoded: js_sys::Map },
    Png(JsValue),
}

pub(in crate::app) struct Export {
    project: project::Project,
    video: Option<(OffscreenCanvas, SurfacePresenter)>,
    render: crate::editor::browser::Video,
    next: Time,
    duration: Time,
    last_update: Instant,
    output: Output,
}

impl App {
    pub(in crate::app) fn choose_export(&mut self) -> Result<(), String> {
        let page = self
            .ui
            .dialog
            .as_ref()
            .and_then(|d| d.export_page.as_ref())
            .ok_or("No open export")?;
        if self.browser.recording.is_some() {
            return Err("Stop recording before exporting".into());
        }
        let filename = page.filename.clone();
        let project = page
            .selected_audio
            .as_ref()
            .unwrap_or(&page.project)
            .clone();
        let duration = project.duration();
        if duration <= Time::ZERO {
            return Err("Nothing to export".into());
        }
        let bitrate =
            page.values["bitrate"].as_u64().expect("normalized bitrate") as u32 * 1_000_000;
        let video = page.selected_audio.is_none();
        let inputs = self.export_inputs(&page.project);
        let media = &self.active_editor()?.media;
        let audio = media.export_audio(&project)?;
        if !video && audio.length() == 0 {
            return Err("No enabled audio selected".into());
        }
        let size = video.then(|| {
            Array::of2(
                &project.canvas_size.width.into(),
                &project.canvas_size.height.into(),
            )
        });
        let fps = panko_core::fraction_as_f64(project.fps);
        let video = video.then(|| self.output_surface(&project)).transpose()?;
        self.file_task(
            async move {
                let handle = output_file(&filename, "webm", inputs).await?;
                let decoded = js_sys::Map::new();
                let job = encode(
                    handle,
                    size,
                    fps,
                    bitrate,
                    audio,
                    &decoded,
                    duration.as_secs_f64(),
                )
                .await
                .map_err(error)?;
                Ok((job, decoded))
            },
            move |app, (job, decoded)| {
                app.start_export(Export {
                    project,
                    video,
                    render: Default::default(),
                    next: Time::ZERO,
                    duration,
                    last_update: Instant::now(),
                    output: Output::WebM { job, decoded },
                });
                Ok(())
            },
        );
        Ok(())
    }

    fn export_inputs(&self, project: &project::Project) -> Vec<String> {
        project
            .asset_files
            .keys()
            .map(|name| media_key(&self.browser.key, project, name))
            .collect()
    }

    fn output_surface(
        &self,
        project: &project::Project,
    ) -> Result<(OffscreenCanvas, SurfacePresenter), String> {
        let element = OffscreenCanvas::new(project.canvas_size.width, project.canvas_size.height)
            .map_err(error)?;
        let surface = self
            .gpu
            .as_ref()
            .unwrap()
            .presenter_for(wgpu::SurfaceTarget::OffscreenCanvas(element.clone()))?;
        Ok((element, surface))
    }

    pub(in crate::app) fn capture_frame(
        &mut self,
        selection: Option<shrimply_timeline_nori::VideoFrameSelection>,
        request: shrimply_preview_render_core::playback::toolbar::ContextRequest,
    ) -> Result<(), String> {
        use shrimply_preview_render_core::playback::toolbar::ContextRequest;
        use shrimply_timeline_nori::video_selection::selected_video_project;
        if !self.can_capture() {
            return Err("Finish the current operation first".into());
        }
        let editor = self.active_editor()?;
        let (project, next, filename) = if let Some(selection) = selection {
            let (doc, position, ids) = editor.timeline.selected_video_frame(selection);
            (selected_video_project(&doc, &ids)?, position, "frame.png")
        } else {
            (
                editor.session.project.borrow().clone(),
                player_state::snapshot(&editor.session.player_state).position,
                "preview.png",
            )
        };
        let inputs = self.export_inputs(&project);
        let video = Some(self.output_surface(&project)?);
        self.file_task(
            async move {
                let handle = match request {
                    ContextRequest::SaveImage => Some(output_file(filename, "png", inputs).await?),
                    ContextRequest::CopyImage => None,
                };
                png_output(handle).map_err(error)
            },
            move |app, destination| {
                app.start_export(Export {
                    duration: next.saturating_add(project.frame_step()),
                    project,
                    video,
                    render: Default::default(),
                    next,
                    last_update: Instant::now(),
                    output: Output::Png(destination),
                });
                Ok(())
            },
        );
        Ok(())
    }

    fn start_export(&mut self, export: Export) {
        if let Screen::Editor(editor) = &mut self.screen {
            player_state::set_playing(&editor.session.player_state, false);
            editor.media.stop_audio();
        }
        self.export = Some(export);
        self.ui.dialog = Some(Dialog::new(
            commands::EXPORT_PROGRESS_TITLE,
            vec![Choice::new("Cancel export", Command::CancelExport)],
        ));
    }

    pub(in crate::app) fn cancel_export(&mut self) {
        self.finish_export(false);
    }

    fn finish_export(&mut self, save: bool) {
        let Some(export) = self.export.take() else {
            return;
        };
        if let Screen::Editor(editor) = &mut self.screen {
            editor.media.stop_audio();
        }
        self.ui.dialog = None;
        self.file_task(
            async move {
                match export.output {
                    Output::WebM { job, .. } => finish(job, save).await.map_err(error),
                    Output::Png(destination) => {
                        let (element, _surface) = export.video.expect("image output surface");
                        save_png(destination, save.then_some(&element))
                            .await
                            .map_err(error)
                    }
                }
            },
            |_, _| Ok(()),
        );
    }

    pub(in crate::app) fn poll_export(&mut self) -> bool {
        if self.export.is_none() {
            return false;
        }
        match self.export_frame() {
            Ok(true) => self.finish_export(true),
            Ok(false) => {
                let export = self.export.as_mut().unwrap();
                if export.last_update.elapsed() < Duration::from_millis(250) {
                    return false;
                }
                export.last_update = Instant::now();
                if let Some(dialog) = self
                    .ui
                    .dialog
                    .as_mut()
                    .filter(|d| d.title == commands::EXPORT_PROGRESS_TITLE)
                {
                    let progress =
                        export.next.as_nanos_i128() * 100 / export.duration.as_nanos_i128();
                    dialog.message = format!("{progress}%");
                }
            }
            Err(e) => {
                self.cancel_export();
                self.report(e);
            }
        }
        true
    }
    fn export_frame(&mut self) -> Result<bool, String> {
        let export = self.export.as_mut().unwrap();
        let project = &export.project;
        let Screen::Editor(editor) = &mut self.screen else {
            return Err("Editor closed during export".into());
        };
        let mut state = player_state::snapshot(&editor.session.player_state);
        let (decoded, clear) = match &export.output {
            Output::WebM { job, decoded } => {
                if !ready(job).map_err(error)? {
                    return Ok(false);
                }
                (Some(decoded), Color::BLACK)
            }
            Output::Png(_) => {
                if editor.media.analysis_pending() {
                    return Ok(false);
                }
                (None, Color::TRANSPARENT)
            }
        };
        state.position = export.next;
        if state.position >= export.duration {
            return Ok(true);
        }
        state.playing = true;
        state.playback_speed = project::default_playback_speed();
        if let Some((element, surface)) = &mut export.video {
            let gpu = self.gpu.as_mut().unwrap();
            let canvas = Canvas::new([element.width(), element.height()]);
            let bounds = Rect::from_xywh(0., 0., element.width() as f32, element.height() as f32);
            export.render.draw(
                &mut editor.media.sources.borrow_mut(),
                project,
                state,
                &canvas,
                &gpu.renderer,
                crate::editor::browser::Pass::Export(decoded),
            )?;
            if export
                .render
                .decoder
                .as_ref()
                .is_some_and(|d| d.missing_frame())
            {
                return Ok(false);
            }
            if project
                .caption_tracks
                .iter()
                .any(|t| t.enabled && !t.items.is_empty())
            {
                use shrimply_preview_interaction_nori::captions::{self, CaptionAppearance};
                let prefs = preferences::snapshot(&self.preferences);
                captions::draw_captions(
                    &canvas,
                    project,
                    state.position,
                    CaptionAppearance {
                        preview_rect: bounds,
                        font_size: prefs.caption_font_size,
                        background_color: prefs.caption_background_color,
                        bottom_inset: 0.,
                    },
                    None,
                );
            }
            if !surface.present_with(&mut gpu.renderer, &canvas, clear, || {})? {
                return Ok(false);
            }
        }
        let Output::WebM { job, .. } = &export.output else {
            return Ok(true);
        };
        export.next = state
            .position
            .saturating_add(project.frame_step())
            .min(export.duration);
        submit(
            job,
            export.video.as_ref().map(|v| &v.0),
            (state.position.as_nanos_i128() / 1000) as f64,
            (export.next.as_nanos_i128() / 1000) as f64,
        )
        .map_err(error)?;
        Ok(false)
    }
}

async fn output_file(
    filename: &str,
    extension: &str,
    inputs: Vec<String>,
) -> Result<Handle, String> {
    let handle = pick(&filename, false, false)
        .await
        .map_err(picker_error)?
        .dyn_into::<Handle>()
        .map_err(error)?;
    if !handle
        .name()
        .to_ascii_lowercase()
        .ends_with(&format!(".{extension}"))
    {
        return Err(format!("Choose a .{extension} output file"));
    }
    for key in inputs {
        if let Ok(input) = lookup(&key).await.map_err(error)?.dyn_into::<Handle>()
            && JsFuture::from(handle.is_same_entry(&input))
                .await
                .map_err(error)?
                .is_truthy()
        {
            return Err("Export cannot replace a project source".into());
        }
    }
    Ok(handle)
}
