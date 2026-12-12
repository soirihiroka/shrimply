use super::*;
use ika::gpu::{canvas::Canvas, scene::SurfacePresenter, wgpu};
use panko_core::Time;
use serde_json::{Value, json};
use web_sys::{HtmlCanvasElement, MediaStreamAudioDestinationNode};

#[wasm_bindgen(module = "/web/media.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    fn encode(
        canvas: Option<&HtmlCanvasElement>,
        fps: f64,
        bitrate: u32,
        audio: Option<&MediaStreamAudioDestinationNode>,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn finish(job: JsValue, handle: Option<Handle>) -> Result<(), JsValue>;
}

impl crate::app::export::Page {
    pub(in crate::app) fn browser_schema(&self) -> Value {
        let video = self.selected_audio.is_none();
        let rate = self.values["bitrate"].as_u64().unwrap_or(8);
        json!({"title":"Export WebM","filename":format!("{}.webm",self.project.name),"submit_label":"Export",
        "groups":[{"label":"Video","visible":video}],"fields":[{"id":"bitrate","widget":"number","label":"Bitrate (Mbps)","value":rate,"range":[1,100,1],"visible":video,"group":"Video"}],
        "values":{"bitrate":rate}})
    }
}

pub(in crate::app) struct Export {
    project: project::Project,
    handle: Handle,
    video: Option<(HtmlCanvasElement, SurfacePresenter)>,
    start: Option<web_time::Instant>,
    job: Option<JsValue>,
    bitrate: u32,
    audio: Option<MediaStreamAudioDestinationNode>,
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
        if project.duration() <= Time::ZERO {
            return Err("Nothing to export".into());
        }
        let bitrate = page.values["bitrate"].as_u64().unwrap_or(8) as u32 * 1_000_000;
        let video = page.selected_audio.is_none();
        self.file_task(
            async move {
                pick(&filename, false, false)
                    .await
                    .map_err(error)?
                    .dyn_into::<Handle>()
                    .map_err(error)
            },
            move |app, handle| {
                let video = if video {
                    let element: HtmlCanvasElement = web_sys::window()
                        .unwrap()
                        .document()
                        .unwrap()
                        .create_element("canvas")
                        .map_err(error)?
                        .unchecked_into();
                    element.set_width(project.canvas_size.width);
                    element.set_height(project.canvas_size.height);
                    let surface = app
                        .gpu
                        .as_ref()
                        .unwrap()
                        .presenter_for(wgpu::SurfaceTarget::Canvas(element.clone()))?;
                    Some((element, surface))
                } else {
                    None
                };
                let editor = app.active_editor()?;
                player_state::set_playing(&editor.session.player_state, false);
                let audio = project
                    .audio_tracks
                    .iter()
                    .any(|track| track.enabled && track.items.iter().any(|i| i.enabled))
                    .then(|| editor.media.export_audio())
                    .transpose()?;
                app.export = Some(Export {
                    project,
                    handle,
                    video,
                    start: None,
                    job: None,
                    bitrate,
                    audio,
                });
                app.ui.dialog = Some(Dialog::new(
                    "Export",
                    vec![Choice::new("Cancel export", Command::CancelExport)],
                ));
                Ok(())
            },
        );
        Ok(())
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
        if let Some(job) = export.job {
            self.file_task(
                async move {
                    finish(job, save.then_some(export.handle))
                        .await
                        .map_err(error)
                },
                |_, _| Ok(()),
            );
        }
    }

    pub(in crate::app) fn poll_export(&mut self) -> bool {
        if self.export.is_none() {
            return false;
        }
        match self.export_frame() {
            Ok(true) => self.finish_export(true),
            Ok(false) => {}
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
        state.position = export.start.map_or(Time::ZERO, |start| {
            Time::from_nanos(start.elapsed().as_nanos() as u64)
        });
        if state.position >= project.duration() {
            return Ok(true);
        }
        state.playing = true;
        state.playback_speed = project::default_playback_speed();
        if let Some((element, surface)) = &mut export.video {
            let gpu = self.gpu.as_mut().unwrap();
            let canvas = Canvas::new([element.width(), element.height()]);
            let bounds = Rect::from_xywh(0., 0., element.width() as f32, element.height() as f32);
            editor
                .media
                .draw(project, state, &canvas, &gpu.renderer, bounds)?;
            if editor.media.missing() {
                return Ok(false);
            }
            if !surface.present_with(&mut gpu.renderer, &canvas, Color::BLACK, || {})? {
                return Ok(false);
            }
        }
        if export.job.is_none() {
            let job = encode(
                export.video.as_ref().map(|v| &v.0),
                panko_core::fraction_as_f64(project.fps),
                export.bitrate,
                export.audio.as_ref(),
            )
            .map_err(error)?;
            export.job = Some(job);
            export.start = Some(web_time::Instant::now());
        }
        if let Some(audio) = &export.audio {
            editor.media.audio(project, state, Some(audio))?;
        }
        Ok(false)
    }
}
