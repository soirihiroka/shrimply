use super::*;
use crate::editor::browser::AudioMix;
use ika::gpu::{scene::SurfacePresenter, wgpu};
use panko_core::Time;
use serde_json::json;
use shrimply_export::{audio, captions, media::Request, quantize_gif_rgba, shrimply_aac as aac};
use web_sys::OffscreenCanvas;

#[wasm_bindgen(raw_module = "./media.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn encode(
        handle: Handle,
        size: Option<js_sys::Array>,
        settings: &str,
        subtitles: Array,
        helpers: ExportHelpers,
        tracks: js_sys::Array,
        decoded: &js_sys::Map,
        duration: f64,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn save_blob(handle: Handle, data: web_sys::Blob) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    fn ready(job: &JsValue) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch)]
    fn submit(job: &JsValue, canvas: Option<&OffscreenCanvas>, end: f64) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    fn png_output(handle: Option<Handle>) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn save_png(output: JsValue, canvas: Option<&OffscreenCanvas>) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    async fn finish(job: JsValue, save: bool) -> Result<(), JsValue>;
}

// Reuse the same quantizer and independent AAC-LC encoder as native export.
#[wasm_bindgen]
pub struct ExportHelpers {
    aac: Option<Box<aac::Encoder>>,
    audio: Option<AudioMix>,
}

#[wasm_bindgen]
impl ExportHelpers {
    pub fn gif(&self, rgba: &[u8], width: usize, height: usize, colors: u16) -> Vec<u8> {
        let mut pixels = quantize_gif_rgba(rgba, width, height, colors);
        pixels
            .indices
            .extend(pixels.palette.into_iter().flat_map(u32::to_le_bytes));
        pixels.indices
    }

    pub fn mix_block(
        &mut self,
        decoded: &js_sys::Map,
        start: u64,
        frames: usize,
    ) -> Result<Vec<f32>, JsValue> {
        Ok(self
            .audio
            .as_mut()
            .ok_or("Missing audio mix")?
            .render(decoded, start, frames)?)
    }

    pub fn aac_block(&mut self, samples: &[f32]) -> Option<Vec<u8>> {
        let mut block = [[0.; 2]; aac::FRAME_SAMPLES];
        block[..samples.len() / 2].copy_from_slice(samples.as_chunks::<2>().0);
        self.aac.as_mut().expect("AAC encoder").encode(&block)
    }
}

fn subtitle_tracks(project: &project::Project, mov: bool) -> Result<Array, String> {
    let tracks = Array::new();
    for track in captions::exportable_tracks(project) {
        let samples = Array::new();
        let mut end = 0;
        for item in &track.items {
            if let Some(cue) = captions::subtitle_sample(item, end, mov)? {
                end = cue.end;
                samples.push(&Array::of3(
                    &(cue.start as f64).into(),
                    &((end - cue.start) as f64).into(),
                    &js_sys::Uint8Array::from(&cue.data[..]),
                ));
            }
        }
        tracks.push(&Array::of2(
            &track.language.as_deref().unwrap_or_default().into(),
            &samples,
        ));
    }
    Ok(tracks)
}

enum Output {
    Media {
        job: JsValue,
        decoded: js_sys::Map,
        clear: Color,
        fps: panko_core::Fraction,
        frame: u64,
    },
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
        let request = page.request()?;
        let extension = request.extension();
        let inputs = self.export_inputs(page.source.project());
        let timeline = &page.source.timeline;
        if let Request::Subtitles(settings) = request {
            let outputs = captions::prepare_export(timeline, Path::new(&filename), settings)?;
            self.write_task(
                async move {
                    let separate = outputs.len() > 1;
                    for output in outputs {
                        let name = output.path.to_str().ok_or("Invalid subtitle filename")?;
                        let blob = web_sys::Blob::new_with_str_sequence(&Array::of1(
                            &output.content.into(),
                        ))
                        .map_err(error)?;
                        if separate {
                            // A browser gesture can open only one native save picker.
                            let file = File::new_with_blob_sequence(&Array::of1(&blob), name)
                                .map_err(error)?;
                            download_file(&file).map_err(error)?;
                        } else {
                            let handle = output_file(name, extension, inputs.clone()).await?;
                            save_blob(handle, blob).await.map_err(error)?;
                        }
                    }
                    Ok(())
                },
                |app, ()| {
                    app.ui.dialog = None;
                    Ok(())
                },
            );
            return Ok(());
        }
        let mut options = page.values.clone();
        let mut subtitles = Array::new();
        let video = matches!(request, Request::Video(_));
        let project = timeline.clone();
        let duration = match &request {
            Request::Video(config) => config.common.duration(&project),
            _ => project.duration(),
        };
        if duration <= Time::ZERO {
            return Err("Nothing to export".into());
        }
        let (fps, alpha, audio) = match request {
            Request::Video(config) => {
                let s = config.common;
                let muxer = s.container.muxer();
                options["muxer"] = json!(muxer);
                options["video"] = json!(s.video_encoder.format().ffmpeg);
                options["gop"] = json!(shrimply_export::video::video_gop(&s));
                options["max_bitrate_kbps"] = json!(s.max_bitrate_kbps);
                options["alpha"] = json!(s.background_alpha < 255);
                if s.include_subtitles {
                    let mov = matches!(muxer, "mov" | "mp4");
                    subtitles = subtitle_tracks(&project, mov)?;
                    if mov {
                        options["header"] = json!(captions::MOV_TEXT_HEADER.to_str().unwrap());
                    }
                }
                (
                    s.fps,
                    s.background_alpha,
                    s.include_audio.then_some((
                        s.audio_encoder,
                        s.audio_sample_rate,
                        s.audio_bitrate_kbps,
                    )),
                )
            }
            Request::Audio(s) => {
                options["muxer"] = json!(s.format.muxer());
                (
                    project.fps,
                    255,
                    Some((s.codec, s.sample_rate, s.bitrate_kbps)),
                )
            }
            Request::Subtitles(_) => unreachable!(),
        };
        let clear = Color::from_rgba8(0, 0, 0, alpha);
        options["rate"] = json!([
            project::fraction_numerator(fps),
            project::fraction_denominator(fps)
        ]);
        let mut helpers = ExportHelpers {
            aac: None,
            audio: None,
        };
        let mut tracks = Array::new();
        if let Some((codec, rate, kbps)) = audio {
            let mut mix = AudioMix::new(&project, rate);
            tracks = self.active_editor()?.media.export_audio(&mut mix)?;
            if tracks.length() == 0 {
                if !video {
                    return Err("No enabled audio selected".into());
                }
            } else {
                helpers.audio = Some(mix);
                if codec == audio::Codec::ShrimplyAac {
                    let encoder = Box::new(aac::Encoder::new(rate, kbps * 1000)?);
                    options["aac"] = json!(u16::from_be_bytes(encoder.configuration()));
                    helpers.aac = Some(encoder);
                }
                options["audio"] = json!(codec.ffmpeg_name().unwrap_or("shrimply_aac"));
                options["audio_bitrate_kbps"] = json!(kbps);
                options["audio_sample_rate"] = json!(rate);
            }
        }
        let size = video.then(|| {
            Array::of2(
                &project.canvas_size.width.into(),
                &project.canvas_size.height.into(),
            )
        });
        let video = video.then(|| self.output_surface(&project)).transpose()?;
        // A video-only export can still evaluate vol() on processed audio.
        let model = crate::editor::browser::prepare_model(&project);
        self.file_task(
            async move {
                let handle = output_file(&filename, extension, inputs).await?;
                if let Some(model) = model
                    && let Err(e) = model.await
                {
                    finish_output(&handle, false).await.map_err(error)?;
                    return Err(e);
                }
                let decoded = js_sys::Map::new();
                let job = encode(
                    handle,
                    size,
                    &options.to_string(),
                    subtitles,
                    helpers,
                    tracks,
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
                    output: Output::Media {
                        job,
                        decoded,
                        clear,
                        fps,
                        frame: 0,
                    },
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
        selection: Option<shrimply_timeline::VideoFrameSelection>,
        request: shrimply_preview_render::playback::toolbar::ContextRequest,
    ) -> Result<(), String> {
        use shrimply_preview_render::playback::toolbar::ContextRequest;
        use shrimply_timeline::video_selection::selected_video_project;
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
                playback_state::snapshot(&editor.session.playback_state).position,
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
            playback_state::set_playing(&editor.session.playback_state, false);
            editor.media.pause_audio();
        }
        self.export = Some(export);
        self.ui.dialog = Some(Dialog::export_progress());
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
        self.write_task(
            async move {
                match export.output {
                    Output::Media { job, .. } => finish(job, save).await.map_err(error),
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
                if let Some(dialog) = self.ui.dialog.as_mut().filter(|d| d.is_export_progress()) {
                    let label = match &export.output {
                        Output::Png(_) => return false,
                        Output::Media { .. } if export.video.is_some() => "Video encoding",
                        Output::Media { .. } => "Encoding audio",
                    };
                    dialog.set_export_rows(vec![shrimply_export::media::ProgressRow {
                        label: shrimply_i18n::text(label).into_owned(),
                        fraction: Some(panko_core::time_ratio_f64(export.next, export.duration)),
                        ..Default::default()
                    }]);
                }
            }
            Err(e) => {
                self.cancel_export();
                self.alert("Export failed", e);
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
        let mut state = playback_state::snapshot(&editor.session.playback_state);
        let (decoded, clear) = match &export.output {
            Output::Media {
                job,
                decoded,
                clear,
                ..
            } => {
                if !ready(job).map_err(error)? {
                    return Ok(false);
                }
                (Some(decoded), *clear)
            }
            Output::Png(_) => (None, Color::TRANSPARENT),
        };
        if export.video.is_some()
            && decoded.is_none_or(|map| map.size() == 0)
            && !editor.media.analysis_ready(project, state)?
        {
            return Ok(false);
        }
        state.position = export.next;
        if state.position >= export.duration {
            return Ok(true);
        }
        state.playing = true;
        state.playback_speed = project::default_playback_speed();
        if let Some((element, surface)) = &mut export.video {
            let gpu = self.gpu.as_mut().unwrap();
            let canvas = export
                .render
                .take_canvas([element.width(), element.height()]);
            let bounds = Rect::from_xywh(0., 0., element.width() as f32, element.height() as f32);
            export.render.draw(
                &mut editor.media.sources.borrow_mut(),
                project,
                state,
                &canvas,
                &mut gpu.renderer,
                crate::editor::browser::Pass::Export(decoded),
            )?;
            if export.render.pending() {
                export.render.recycle_canvas(canvas);
                return Ok(false);
            }
            if decoded.is_none()
                && project
                    .caption_tracks
                    .iter()
                    .any(|t| t.enabled && !t.items.is_empty())
            {
                use shrimply_preview_interaction::captions::{self, CaptionAppearance};
                let prefs = app_settings::snapshot(&self.app_settings);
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
                );
            }
            let presented = surface.present_with(&mut gpu.renderer, &canvas, clear, || {})?;
            export.render.recycle_canvas(canvas);
            if !presented {
                return Ok(false);
            }
        }
        let Output::Media {
            job, fps, frame, ..
        } = &mut export.output
        else {
            return Ok(true);
        };
        *frame += 1;
        export.next = if export.video.is_some() {
            panko_core::time_from_frame(*frame, *fps).ok_or("Export timestamp overflow")?
        } else {
            state.position.saturating_add(Time::from_fraction(1, 2))
        }
        .min(export.duration);
        submit(
            job,
            export.video.as_ref().map(|v| &v.0),
            if export.next == export.duration {
                f64::INFINITY
            } else {
                (export.next.as_nanos_i128() / 1000) as f64
            },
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
    let handle = pick_handle(filename, false).await?;
    if !handle
        .name()
        .to_ascii_lowercase()
        .ends_with(&format!(".{extension}"))
    {
        return Err(format!("Choose a .{extension} output file"));
    }
    for key in inputs {
        if let Ok(input) = lookup(&key).await.map_err(error)?.dyn_into::<Handle>()
            && same_entry(&handle, &input).await?
        {
            return Err("Export cannot replace a project source".into());
        }
    }
    Ok(handle)
}
