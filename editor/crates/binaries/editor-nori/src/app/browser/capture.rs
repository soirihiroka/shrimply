use super::*;
use panko_core::Time;
use shrimply_editor_state::live_state::{self, LiveCommand};
use shrimply_project_types::LiveDeviceDescriptor;
use shrimply_timeline_nori::{scene::TrackRecordingRequest, selection_state};
use std::cell::Cell;

#[wasm_bindgen(raw_module = "./media.js")]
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

pub(in crate::app) fn recording_sources(
    kind: shrimply_timeline_edit::TrackKind,
) -> Vec<(String, String)> {
    use shrimply_project_types::LiveMediaKind;
    use shrimply_timeline_edit::TrackKind;
    let media = match kind {
        TrackKind::Audio => LiveMediaKind::Audio,
        TrackKind::Video => LiveMediaKind::Video,
        _ => return Vec::new(),
    };
    shrimply_project_service::live::snapshot()
        .local_devices
        .iter()
        .filter(|device| device.media == media && !device.id.is_empty() && device.id != "default")
        .map(|device| (device.id.clone(), device.name.clone()))
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Timing {
    offset: Time,
    duration: Time,
}

fn capture_timing(clip: &project::LiveClipPlacement<'_>) -> Result<Timing, &'static str> {
    let source = &clip.live.source;
    if source.device.host_id.is_some() {
        return Err("Choose a local device before recording in the browser");
    }
    if source
        .automation
        .keys()
        .any(|id| source.manual_curve(id).is_some())
    {
        return Err("This clip uses device automation that browser recording cannot apply");
    }
    if !clip.forward {
        return Err("Live recording requires forward playback");
    }
    Ok(Timing {
        offset: live_state::recording_source_offset(clip),
        duration: clip
            .visible_end
            .saturating_sub(clip.visible_start)
            .scaled(clip.speed),
    })
}

fn manual_settings(source: &project::LiveInput) -> shrimply_project_types::LiveTelemetryMap {
    let mut settings = source.settings.clone();
    settings.retain(|id, _| !source.automatic.contains(id));
    settings
}

pub(super) enum Recording {
    Track(project::TrackAddress, Time),
    Live {
        address: project::ItemAddress,
        device: project::LiveDeviceRef,
        settings: shrimply_project_types::LiveTelemetryMap,
        applied: Rc<Cell<bool>>,
        revision: u64,
        original: Timing,
        started: Option<web_time::Instant>,
    },
    Bin,
}

pub(super) enum Destination {
    Track(TrackRecordingRequest),
    Live(project::ItemAddress, Time),
    Bin,
}

impl Recording {
    pub(super) fn destination(self, doc: &project::Project) -> Destination {
        match self {
            Self::Track(track, position) => selection_state::track_key(doc, &track)
                .map_or(Destination::Bin, |key| {
                    Destination::Track(TrackRecordingRequest { key, position })
                }),
            Self::Live {
                address,
                device,
                settings,
                applied,
                original,
                ..
            } if applied.get()
                && doc.live_clip_placements().iter().any(|clip| {
                    clip.address == address
                        && capture_timing(clip) == Ok(original)
                        && clip.live.source.device == device
                        && manual_settings(&clip.live.source) == settings
                }) =>
            {
                Destination::Live(address, original.offset)
            }
            _ => Destination::Bin,
        }
    }
}

impl App {
    pub(in crate::app) fn watch_devices(&self) {
        let done = self.complete_later();
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            done(Box::new(move |app| {
                // Resolve numeric tokens before decoding the internally tagged
                // feature kinds. Ebi enables serde_json's arbitrary_precision.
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

    pub(in crate::app) fn record(&mut self, req: TrackRecordingRequest) {
        let Screen::Editor(editor) = &self.screen else {
            return;
        };
        let Some(track) = selection_state::track_address(&editor.session.project.borrow(), req.key)
        else {
            return self.report("Recording track no longer exists");
        };
        let device = editor
            .timeline
            .recording_source(req.key.kind)
            .unwrap_or_default()
            .to_owned();
        self.start_recording(Recording::Track(track, req.position), device, true);
    }

    fn start_recording(&mut self, target: Recording, device: String, manual: bool) {
        if self.browser.recording.is_some() {
            stop_capture();
            return;
        }
        if self.browser.busy || self.export.is_some() {
            self.report("Finish the current operation before recording");
            return;
        }
        let (video, settings, duration) = match &target {
            Recording::Track(track, _) => (
                track.kind() == project::ItemKind::Video,
                "{}".into(),
                Time::ZERO,
            ),
            Recording::Live {
                address,
                settings,
                original,
                ..
            } => (
                address.kind() == project::ItemKind::Video,
                serde_json::to_string(settings).unwrap(),
                original.duration,
            ),
            Recording::Bin => return,
        };
        self.browser.recording = Some(target);
        let done = self.complete_later();
        spawn_local(async move {
            let ready = done.clone();
            let started = Closure::<dyn Fn()>::new(move || {
                ready(Box::new(move |app| {
                    let Screen::Editor(editor) = &mut app.screen else {
                        return Ok(());
                    };
                    let track = match &mut app.browser.recording {
                        Some(Recording::Track(track, _)) => track.clone(),
                        Some(Recording::Live {
                            address, started, ..
                        }) => {
                            *started = Some(web_time::Instant::now());
                            live_state::set_recordings(
                                [(
                                    address.item_id(),
                                    live_state::ActiveRecording {
                                        sequence_path: address.sequence_path().to_vec(),
                                        manual,
                                    },
                                )]
                                .into(),
                            );
                            editor.reload_document();
                            address.track()
                        }
                        _ => return Ok(()),
                    };
                    editor.timeline.recording_key =
                        selection_state::track_key(&editor.session.project.borrow(), &track);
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
        if let Some(Recording::Live {
            address,
            started: Some(start),
            original,
            ..
        }) = &self.browser.recording
            && original.duration > Time::ZERO
        {
            let progress =
                panko_core::time_ratio_f64(Time::from_duration(start.elapsed()), original.duration)
                    .min(1.);
            if live_state::recording_progress(address.item_id()) != Some(progress) {
                live_state::set_recording_progress(address.item_id(), progress);
                self.window().request_redraw();
            }
        }
        if let Some(Recording::Live {
            address,
            device,
            settings,
            applied,
            revision,
            original,
            ..
        }) = &mut self.browser.recording
            && *revision != project::history_revision()
        {
            *revision = project::history_revision();
            let doc = editor.session.project.borrow();
            let placements = doc.live_clip_placements();
            let current = placements.iter().find(|clip| clip.address == *address);
            if let Some(clip) = current.filter(|clip| {
                clip.live.source.device == *device && capture_timing(clip) == Ok(*original)
            }) {
                let current = manual_settings(&clip.live.source);
                if *settings != current {
                    *settings = current;
                    let json = serde_json::to_string(settings).unwrap();
                    *applied = Rc::new(Cell::new(false));
                    let applied = applied.clone();
                    let done = self.complete_later();
                    spawn_local(async move {
                        match configure(&json).await {
                            Ok(()) => applied.set(true),
                            Err(e) => done(Box::new(move |_| Err(error(e)))),
                        }
                    });
                }
            } else {
                self.browser.recording = Some(Recording::Bin);
                stop_capture();
            }
        }
        for command in live_state::drain_commands() {
            let manual = match &command {
                LiveCommand::ToggleRecord { manual, .. } => *manual,
                LiveCommand::PickScreen(_) => true,
                LiveCommand::VideoSourceChanged(_) => continue,
            };
            let Screen::Editor(editor) = &self.screen else {
                continue;
            };
            let (target, device) = {
                let doc = editor.session.project.borrow();
                let Some(clip) = doc
                    .live_clip_placements()
                    .into_iter()
                    .find(|c| match &command {
                        LiveCommand::ToggleRecord { address, .. } => c.address == *address,
                        LiveCommand::PickScreen(id) => c.address.item_id() == *id,
                        LiveCommand::VideoSourceChanged(_) => false,
                    })
                else {
                    continue;
                };
                let original = match capture_timing(&clip) {
                    Ok(timing) => timing,
                    Err(message) => {
                        drop(doc);
                        self.report(message);
                        continue;
                    }
                };
                let source = &clip.live.source;
                (
                    Recording::Live {
                        address: clip.address,
                        device: source.device.clone(),
                        settings: manual_settings(source),
                        applied: Rc::new(Cell::new(true)),
                        revision: project::history_revision(),
                        started: None,
                        original,
                    },
                    source.device.device_id.clone().unwrap_or_default(),
                )
            };
            self.start_recording(target, device, manual);
        }
    }
}
