//! Browser media sources for the shared Nori preview.
use super::*;
use ika::{
    gpu::{canvas::Bitmap, scene::GpuRenderer, wgpu},
    video::{self, BrowserSample, BrowserVideo},
};
use panko_core::Time;
use shrimply_media_import::{self as import, FileKind, MediaInfo, VisualMediaKind};
use shrimply_project_document::project::{self, Project};
use std::{collections::HashMap, path::PathBuf};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{File, ImageBitmap};

pub struct Source {
    video: Option<video::Source>,
    image: Option<ImageBitmap>,
    texture: Option<wgpu::TextureView>,
    audio: Option<web_sys::AudioBuffer>,
    stream: Option<String>,
}

fn error(e: JsValue) -> String {
    format!("{e:?}")
}

thread_local! {
    static AUDIO:Result<web_sys::AudioContext,String>=web_sys::AudioContext::new().map_err(error);
}

impl Source {
    pub async fn open(file: File, path: PathBuf, still: Time) -> Result<(Self, MediaInfo), String> {
        let kind = if file.type_().starts_with("audio/") {
            FileKind::Audio
        } else {
            import::file_kind(&path).ok_or_else(|| format!("Unsupported media: {}", file.name()))?
        };
        let mut source = Self {
            video: None,
            image: None,
            texture: None,
            audio: None,
            stream: None,
        };
        let mut duration = still;
        let mut size = None;
        let mut caption_cues = Vec::new();
        let mut asset = project::Asset::browser_file(&path, file.size() as u64);
        let visual_kind = match kind {
            FileKind::Visual(VisualMediaKind::Image | VisualMediaKind::Svg) => {
                let bitmap: ImageBitmap = JsFuture::from(
                    web_sys::window()
                        .unwrap()
                        .create_image_bitmap_with_blob(&file)
                        .map_err(error)?,
                )
                .await
                .map_err(error)?
                .unchecked_into();
                size = Some([bitmap.width(), bitmap.height()]);
                source.image = Some(bitmap);
                Some(VisualMediaKind::Image)
            }
            FileKind::Visual(
                VisualMediaKind::Video | VisualMediaKind::AnimatedImage | VisualMediaKind::Gif,
            )
            | FileKind::RemuxToMp4 => {
                let video = video::Source::probe(file.clone().into()).await?;
                duration = video.metadata().duration;
                size = Some(video.metadata().display_size());
                if video.has_audio() {
                    source.stream =
                        Some(web_sys::Url::create_object_url_with_blob(&file).map_err(error)?);
                }
                source.video = Some(video);
                Some(VisualMediaKind::Video)
            }
            FileKind::Audio => {
                let context = AUDIO.with(Clone::clone)?;
                let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
                asset = project::Asset::from_bytes(&path, js_sys::Uint8Array::new(&data).to_vec());
                let audio: web_sys::AudioBuffer = JsFuture::from(
                    context
                        .decode_audio_data(&data.unchecked_into())
                        .map_err(error)?,
                )
                .await
                .map_err(error)?
                .unchecked_into();
                duration = Time::from_fraction(audio.length().into(), audio.sample_rate() as i64);
                source.audio = Some(audio);
                None
            }
            FileKind::Vtt => {
                let text = JsFuture::from(file.text())
                    .await
                    .map_err(error)?
                    .as_string()
                    .ok_or("Invalid subtitle text")?;
                caption_cues = import::parse_vtt_contents(&text);
                if caption_cues.is_empty() {
                    return Err("No caption cues".into());
                }
                None
            }
            _ => return Err(format!("Unsupported browser source: {}", file.name())),
        };
        let info = MediaInfo {
            snapshot: asset.snapshot()?,
            source: asset,
            project_file: None,
            duration,
            video_streams: usize::from(size.is_some()),
            audio_streams: usize::from(source.audio.is_some() || source.stream.is_some()),
            visual_kind,
            video_sizes: size.into_iter().map(panko::UVec2::from_array).collect(),
            video_fps: None,
            layered_image_layers: Vec::new(),
            caption_cues,
        };
        Ok((source, info))
    }
}

#[derive(Default)]
pub struct Media {
    pub sources: HashMap<PathBuf, Source>,
    decoder: Option<video::BrowserDecoder>,
    expressions: shrimply_project_evaluation::TransformExpressionCache,
    bitmaps: HashMap<u32, Bitmap>,
    frames: Vec<Rc<video::BrowserFrame>>,
    playing: HashMap<uuid::Uuid, Voice>,
}
impl Media {
    pub fn missing(&self) -> bool {
        self.decoder.as_ref().is_some_and(|d| d.missing_frame())
    }
    pub fn pending(&self) -> bool {
        self.decoder.as_ref().is_some_and(|d| d.pending())
    }
    pub fn draw(
        &mut self,
        project: &Project,
        state: player_state::Snapshot,
        canvas: &Canvas,
        gpu: &GpuRenderer,
        bounds: Rect,
    ) -> Result<(), String> {
        let now = state.position;
        let mode = if state.playing {
            video::Mode::Playback
        } else {
            video::Mode::Scrub
        };
        self.frames.clear();
        let mut used = Vec::new();
        if let Some(decoder) = &mut self.decoder {
            decoder.begin_frame();
        }
        canvas.save();
        let size = project.canvas_size;
        canvas.transform(
            Affine2::from_translation(bounds.min)
                * Affine2::from_scale(bounds.size() / vec2(size.width as f32, size.height as f32)),
        );
        let result = (|| {
            for item in project
                .video_tracks
                .iter()
                .filter(|t| t.enabled)
                .flat_map(|t| &t.items)
            {
                if !(item.start..item.end).contains(&now) {
                    continue;
                }
                let local = now.saturating_sub(item.start);
                if !item.visibility.value_at(local).get() {
                    continue;
                }
                use project::VideoItemContent;
                use shrimply_project_evaluation::{
                    VisualEvaluation, resolve_scalar, resolve_transform,
                };
                use shrimply_visual_core::{generated, transition, vector_modifiers};
                let evaluation = VisualEvaluation::for_item(project, item, now);
                let transform =
                    resolve_transform(&item.transform, &evaluation, &mut self.expressions);
                let mut matrix = transform.matrix();
                let mut opacity = resolve_scalar(
                    &item.compositing.opacity,
                    &evaluation,
                    &mut self.expressions,
                )
                .clamp(0., 1.);
                if let Some((_, effect, visible, _)) =
                    transition::active_visual_transition(item, now)
                {
                    let spatial = transition::spatial(effect, visible, transform.position);
                    matrix = spatial.transform * matrix;
                    opacity *= spatial.opacity;
                }
                let rect = ika_rect(Rect::from_xywh(
                    0.,
                    0.,
                    item.source_width as f32,
                    item.source_height as f32,
                ));
                match &item.content {
                    VideoItemContent::Shape(_) | VideoItemContent::Text(_) => {
                        use ika::gpu::{canvas::Operation, scene::TileSampling};
                        let mut operations = Vec::new();
                        for modifier in item.modifiers.iter().filter(|v| v.enabled) {
                            if let shrimply_visual_modifiers::ModifierEffect::Vector(effect) =
                                &modifier.effect
                            {
                                operations.extend(vector_modifiers::operation(
                                    effect,
                                    &evaluation,
                                    &mut self.expressions,
                                ));
                            }
                        }
                        let masks = shrimply_visual_core::text::take_masks(&mut operations);
                        let prepared = generated::prepare_vector(
                            size,
                            item,
                            evaluation,
                            generated::transition(item, now, false),
                            &mut self.expressions,
                            masks,
                            false,
                        )?;
                        operations.insert(
                            0,
                            Operation::Transform(matrix * prepared.offset.matrix).into(),
                        );
                        let tile = prepared.visual.record(size, size, &operations)?.into_tile();
                        canvas.image_tile(
                            ika_rect(Rect::from_xywh(
                                0.,
                                0.,
                                size.width as f32,
                                size.height as f32,
                            )),
                            &tile,
                            TileSampling::RetainedLinear,
                            opacity,
                        );
                        continue;
                    }
                    VideoItemContent::Background(background) => {
                        let resolved = shrimply_visual_core::background::resolve(
                            background,
                            &evaluation,
                            &mut self.expressions,
                        );
                        if let shrimply_background::BackgroundGenerator::SolidColor(solid) =
                            &resolved.generator
                        {
                            canvas.save();
                            canvas.concat(matrix);
                            canvas.rect(
                                rect,
                                Corners::Round(0.),
                                solid.color.value_at(local).alpha_multiply(opacity).into(),
                            );
                            canvas.restore();
                        }
                        continue;
                    }
                    _ => {}
                }
                let Some(source) = self.sources.get_mut(item.file.path()) else {
                    continue;
                };
                let mut frame = None;
                if let Some(video) = &source.video {
                    let decoder = self.decoder.get_or_insert_with(|| {
                        let mut decoder = video::BrowserDecoder::default();
                        decoder.set_webgpu(gpu.device().clone(), gpu.queue().clone(), true);
                        decoder.begin_frame();
                        decoder
                    });
                    let Some(target) = project::video_source_time_at(item, now) else {
                        continue;
                    };
                    let next = project::video_source_time_at(
                        item,
                        now.saturating_add(project.frame_step()),
                    );
                    frame = decoder.sample(video, &item.id.to_string(), target, next, mode)?;
                } else if let Some(bitmap) = source.image.take() {
                    let texture = ika::gpu::copy_external_rgba(
                        gpu.device(),
                        gpu.queue(),
                        &wgpu::ExternalImageSource::ImageBitmap(bitmap.clone()),
                    )?;
                    source.texture = Some(texture.create_view(&Default::default()));
                    bitmap.close();
                }
                canvas.save();
                canvas.concat(matrix);
                match frame {
                    Some(BrowserSample::Hardware(frame)) => {
                        match frame.data() {
                            BrowserVideo::Texture {
                                view,
                                premultiplied: true,
                            } => canvas.image_view_premultiplied(
                                rect,
                                view,
                                opacity,
                                ImageSampling::Linear,
                            ),
                            BrowserVideo::Texture { view, .. } => {
                                canvas.image_view(rect, view, opacity, ImageSampling::Linear)
                            }
                            BrowserVideo::External(image) => {
                                canvas.web_video(rect, image, frame.id(), opacity)
                            }
                        }
                        self.frames.push(frame);
                    }
                    Some(BrowserSample::Software { id, rgba }) => {
                        used.push(id);
                        let bitmap = self.bitmaps.entry(id).or_insert_with(|| {
                            Bitmap::new(
                                source.video.as_ref().unwrap().metadata().display_size(),
                                rgba,
                            )
                            .expect("decoded RGBA frame")
                        });
                        canvas.image(rect, bitmap, opacity);
                    }
                    None => {
                        if let Some(view) = &source.texture {
                            canvas.image_view(rect, view, opacity, ImageSampling::Linear);
                        }
                    }
                }
                canvas.restore();
            }
            Ok(())
        })();
        canvas.restore();
        self.bitmaps.retain(|id, _| used.contains(id));
        if let Some(decoder) = &mut self.decoder {
            decoder.end_frame();
        }
        result
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some(url) = &self.stream {
            let _ = web_sys::Url::revoke_object_url(url);
        }
    }
}

struct Voice {
    gain: web_sys::GainNode,
    input: Input,
    speed: f64,
    started: f64,
    offset: f64,
}

enum Input {
    Buffer(web_sys::AudioBufferSourceNode),
    Stream(
        web_sys::HtmlAudioElement,
        web_sys::MediaElementAudioSourceNode,
    ),
}

impl Drop for Voice {
    fn drop(&mut self) {
        let _ = self.gain.disconnect();
        match &self.input {
            Input::Stream(el, node) => {
                let _ = el.pause();
                let _ = node.disconnect();
            }
            Input::Buffer(node) => {
                let _ = node.stop();
            }
        }
    }
}

impl Media {
    pub fn stop_audio(&mut self) {
        self.playing.clear();
    }

    pub fn export_audio(&mut self) -> Result<web_sys::MediaStreamAudioDestinationNode, String> {
        self.stop_audio();
        let audio = AUDIO.with(Clone::clone)?;
        let _ = audio.resume().map_err(error)?;
        audio.create_media_stream_destination().map_err(error)
    }

    pub fn audio(
        &mut self,
        project: &Project,
        state: player_state::Snapshot,
        destination: Option<&web_sys::MediaStreamAudioDestinationNode>,
    ) -> Result<(), String> {
        if !state.playing {
            self.stop_audio();
            return Ok(());
        }
        let time = state.position;
        let mut active = Vec::new();
        for track in project.audio_tracks.iter().filter(|t| t.enabled) {
            for item in track
                .items
                .iter()
                .filter(|a| a.enabled && (a.start..a.end).contains(&time))
            {
                let Some(source) = self.sources.get(item.file.path()) else {
                    continue;
                };
                let Some(offset) = project::audio_source_time_at(item, time) else {
                    continue;
                };
                let offset = offset.as_secs_f64();
                let speed = panko_core::fraction_as_f64(item.playback_speed * state.playback_speed);
                if speed <= 0. {
                    continue;
                }
                let context = AUDIO.with(Clone::clone)?;
                let now = context.current_time();
                let volume = panko_media::math::audio::decibels_to_amplitude(
                    track.gain_db + item.gain.decibels.value_at(time.saturating_sub(item.start)),
                );
                active.push(item.id);
                if let Some(voice) = self.playing.get(&item.id) {
                    voice.gain.gain().set_value(volume);
                    let expected = voice.offset + (now - voice.started) * speed;
                    if voice.speed == speed && (offset - expected).abs() < 0.1 {
                        continue;
                    }
                }
                if context.state() == web_sys::AudioContextState::Suspended {
                    let _ = context.resume().map_err(error)?;
                }
                let gain = context.create_gain().map_err(error)?;
                gain.gain().set_value(volume);
                if let Some(dest) = destination {
                    gain.connect_with_audio_node(dest).map_err(error)?;
                } else {
                    gain.connect_with_audio_node(&context.destination())
                        .map_err(error)?;
                }
                let input = if let Some(buffer) = &source.audio {
                    let node = context.create_buffer_source().map_err(error)?;
                    node.set_buffer(Some(buffer));
                    node.playback_rate().set_value(speed as f32);
                    node.connect_with_audio_node(&gain).map_err(error)?;
                    node.start_with_when_and_grain_offset(0., offset)
                        .map_err(error)?;
                    Input::Buffer(node)
                } else if let Some(url) = &source.stream {
                    let el = web_sys::HtmlAudioElement::new_with_src(url).map_err(error)?;
                    let node = context.create_media_element_source(&el).map_err(error)?;
                    node.connect_with_audio_node(&gain).map_err(error)?;
                    el.set_current_time(offset);
                    el.set_playback_rate(speed);
                    let _ = el.play().map_err(error)?;
                    Input::Stream(el, node)
                } else {
                    continue;
                };
                self.playing.insert(
                    item.id,
                    Voice {
                        gain,
                        input,
                        speed,
                        started: now,
                        offset,
                    },
                );
            }
        }
        self.playing.retain(|id, _| active.contains(id));
        Ok(())
    }
}
