use super::*;
use panko_core::Time;
use shrimply_editor_state::live_state::{self, LiveCommand};
use shrimply_project_types::LiveDeviceDescriptor;
use shrimply_timeline_nori::scene::TrackRecordingRequest;

#[wasm_bindgen(module = "/web/media.js")]
extern "C" {
    #[wasm_bindgen(js_name=watchDevices)]
    fn watch_devices(cb: &Closure<dyn Fn(String)>);
    #[wasm_bindgen(catch)]
    async fn capture(
        video: bool,
        id: &str,
        settings: &str,
        duration: f64,
        started: &Closure<dyn Fn()>,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name=stopCapture)]
    fn stop_capture();
    #[wasm_bindgen(catch)]
    async fn configure(settings: &str) -> Result<(), JsValue>;
}

pub(super) struct Recording {
    pub(super) request: TrackRecordingRequest,
    pub(super) address: Option<project::ItemAddress>,
    settings: String,
}

impl App {
    pub(in crate::app) fn watch_devices(&self) {
        let done = self.complete_later();
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            done(Box::new(move |app| {
                let devices: Vec<LiveDeviceDescriptor> = serde_json::from_str(&json)
                    .and_then(serde_json::from_value)
                    .map_err(|e| e.to_string())?;
                shrimply_project_service::live::set_local_devices(devices.into());
                if let Screen::Editor(editor) = &mut app.screen {
                    editor.reload_document();
                }
                Ok(())
            }))
        });
        watch_devices(&cb);
        cb.forget();
    }

    pub(in crate::app) fn record(&mut self, req: TrackRecordingRequest, video: bool) {
        self.start_recording(req, video, None, true);
    }

    fn start_recording(
        &mut self,
        req: TrackRecordingRequest,
        video: bool,
        address: Option<project::ItemAddress>,
        manual: bool,
    ) {
        if self.browser.recording.is_some() {
            stop_capture();
            return;
        }
        if self.browser.busy || self.export.is_some() {
            self.report("Finish the current operation before recording");
            return;
        }
        let Screen::Editor(editor) = &self.screen else {
            return;
        };
        let (device, settings, duration) = address
            .as_ref()
            .and_then(|address| {
                let project = editor.session.project.borrow();
                let clip = project
                    .live_clip_placements()
                    .into_iter()
                    .find(|c| &c.address == address)?;
                let source = &clip.live.source;
                Some((
                    source.device.device_id.clone().unwrap_or_default(),
                    serde_json::to_string(&source.settings).unwrap(),
                    clip.end.saturating_sub(clip.start),
                ))
            })
            .unwrap_or_else(|| (String::new(), "{}".into(), Time::ZERO));
        self.browser.recording = Some(Recording {
            request: req,
            address: address.clone(),
            settings: settings.clone(),
        });
        let done = self.complete_later();
        spawn_local(async move {
            let ready = done.clone();
            let started = Closure::<dyn Fn()>::new(move || {
                let address = address.clone();
                ready(Box::new(move |app| {
                    let editor = app.active_editor()?;
                    editor.timeline.recording_key = Some(req.key);
                    if let Some(address) = address {
                        live_state::set_recordings(
                            [(
                                address.item_id(),
                                live_state::ActiveRecording {
                                    sequence_path: vec![],
                                    manual,
                                },
                            )]
                            .into(),
                        );
                        editor.reload_document();
                    }
                    Ok(())
                }))
            });
            let recording = capture(
                video,
                &device,
                &settings,
                if manual { 0. } else { duration.as_secs_f64() },
                &started,
            )
            .await;
            done(Box::new(move |app| {
                live_state::set_recordings(Default::default());
                let editor = app.active_editor()?;
                editor.timeline.recording_key = None;
                editor.reload_document();
                match recording {
                    Ok(file) => {
                        let rec = app.browser.recording.take().ok_or("No active recording")?;
                        app.import_files(
                            PathAction::ImportTrack,
                            Array::of1(&file),
                            None,
                            Some(rec),
                        )
                    }
                    Err(e) => {
                        app.browser.recording = None;
                        Err(picker_error(e))
                    }
                }
            }));
        });
    }

    pub(in crate::app) fn poll_capture(&mut self) {
        let Screen::Editor(editor) = &self.screen else {
            return;
        };
        if let Some(rec) = &mut self.browser.recording
            && let Some(address) = &rec.address
        {
            let doc = editor.session.project.borrow();
            if let Some(clip) = doc
                .live_clip_placements()
                .into_iter()
                .find(|clip| &clip.address == address)
            {
                let settings = serde_json::to_string(&clip.live.source.settings).unwrap();
                if rec.settings != settings {
                    rec.settings = settings.clone();
                    let done = self.complete_later();
                    spawn_local(async move {
                        if let Err(e) = configure(&settings).await {
                            done(Box::new(move |_| Err(error(e))))
                        }
                    });
                }
            }
        }
        for command in live_state::drain_commands() {
            let (address, manual) = match command {
                LiveCommand::ToggleRecord { address, manual } => (address, manual),
                LiveCommand::PickScreen(id) => {
                    let Some(address) = self.active_editor().ok().and_then(|ed| {
                        ed.session
                            .project
                            .borrow()
                            .live_clip_placements()
                            .into_iter()
                            .find(|c| c.address.item_id() == id)
                            .map(|c| c.address)
                    }) else {
                        continue;
                    };
                    (address, true)
                }
                LiveCommand::VideoSourceChanged(_) => continue,
            };
            let Screen::Editor(editor) = &self.screen else {
                continue;
            };
            let req = {
                let doc = editor.session.project.borrow();
                let Some(key) = shrimply_timeline_nori::selection_state::item_key(&doc, &address)
                else {
                    continue;
                };
                let Some(clip) = doc
                    .live_clip_placements()
                    .into_iter()
                    .find(|c| c.address == address)
                else {
                    continue;
                };
                TrackRecordingRequest {
                    key: shrimply_timeline_nori::TrackKey {
                        kind: key.kind,
                        track_index: key.track_index,
                    },
                    position: clip.start,
                }
            };
            self.start_recording(
                req,
                address.kind() == project::ItemKind::Video,
                Some(address),
                manual,
            );
        }
    }
}
