//! Browser media sources for the shared Nori preview.
use super::*;
use ika::gpu::scene::LayerEffect;
use ika::{
    gpu::{canvas::Bitmap, scene::GpuRenderer, wgpu},
    video::{self, BrowserSample, BrowserVideo},
};
use panko_core::Time;
use shrimply_inspector_core::InspectorTarget;
use shrimply_media_import::{self as import, FileKind, MediaInfo, VisualMediaKind};
use shrimply_project_document::project::{self, Project};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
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

pub(crate) fn error(e: JsValue) -> String {
    js_sys::Reflect::get(&e, &"message".into())
        .ok()
        .and_then(|message| message.as_string())
        .or_else(|| e.as_string())
        .filter(|message| !message.is_empty())
        .unwrap_or_else(|| "Browser operation failed".into())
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
                asset.browser_mime = Some(file.type_().into());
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

fn color_layer(
    effect: &RasterModifierEffect,
    evaluation: &shrimply_project_evaluation::VisualEvaluation,
    expressions: &mut shrimply_project_evaluation::TransformExpressionCache,
) -> Option<LayerEffect> {
    use ika::compositing::PixelEffect;
    use shrimply_visual_core::color_effects as color;
    Some(LayerEffect::Pixel(match effect {
        RasterModifierEffect::ColorCorrection(m) => {
            PixelEffect::ColorCorrection(color::color_correction(m, evaluation, expressions))
        }
        RasterModifierEffect::Invert(m) => PixelEffect::Invert {
            amount: color::invert(m, evaluation, expressions),
        },
        RasterModifierEffect::Posterize(m) => PixelEffect::Posterize {
            levels: color::posterize(m, evaluation, expressions).round() as u32,
        },
        RasterModifierEffect::ChannelMixer(m) => {
            let matrix = color::channel_mixer(m, evaluation, expressions).transpose();
            PixelEffect::ChannelMixer {
                red: matrix.x_axis.to_array(),
                green: matrix.y_axis.to_array(),
                blue: matrix.z_axis.to_array(),
            }
        }
        RasterModifierEffect::ColorizeDuotone(m) => {
            let (shadow, highlight) = color::colorize_duotone(m, evaluation, expressions);
            PixelEffect::Duotone { shadow, highlight }
        }
        RasterModifierEffect::Threshold(m) => {
            let (low, high, amount) = color::threshold(m, evaluation, expressions);
            PixelEffect::Threshold { low, high, amount }
        }
        _ => return None,
    }))
}

struct Layers<'a> {
    canvas: &'a Canvas,
    count: usize,
}
impl Drop for Layers<'_> {
    fn drop(&mut self) {
        for _ in 0..self.count {
            self.canvas.restore();
        }
    }
}

#[derive(Default)]
pub struct Media {
    pub sources: HashMap<PathBuf, Source>,
    pub video: Video,
    playing: HashMap<uuid::Uuid, Voice>,
}

#[derive(Default)]
pub struct Video {
    pub(super) composite: nori_ui::Surface,
    pub toolbar: shrimply_preview_render_core::playback::toolbar::Toolbar,
    presented: Option<player_state::Snapshot>,
    target: Option<InspectorTarget>,
    pub(crate) decoder: Option<video::BrowserDecoder>,
    expressions: shrimply_project_evaluation::TransformExpressionCache,
    bitmaps: HashMap<u32, Bitmap>,
    frames: Vec<Rc<video::BrowserFrame>>,
}
impl Media {
    pub fn validate_video_export(&self, doc: &Project) -> Result<(), String> {
        use project::VideoItemContent as Content;
        for item in doc
            .video_tracks
            .iter()
            .filter(|t| t.enabled)
            .flat_map(|t| &t.items)
        {
            match &item.content {
                Content::Text(_) | Content::Shape(_) => {}
                Content::Background(bg)
                    if matches!(
                        bg.generator,
                        shrimply_background::BackgroundGenerator::SolidColor(_)
                    ) => {}
                Content::Media
                | Content::Image
                | Content::AnimatedImage
                | Content::Svg
                | Content::Gif
                | Content::Live(_)
                    if self.sources.get(item.file.path()).is_some_and(|s| {
                        s.video.is_some() || s.image.is_some() || s.texture.is_some()
                    }) => {}
                _ => {
                    return Err(format!(
                        "Visual source is offline or cannot be exported in this browser: {}",
                        item.file.display()
                    ));
                }
            }
            use project::VisualClipTransitionKind as Clip;
            use project::VisualTransitionKind as Kind;
            if item.transitions.to_next.is_some_and(|t| {
                !matches!(
                    t.kind,
                    Clip::CrossFade
                        | Clip::FadeThroughColor
                        | Clip::Slide
                        | Clip::Push
                        | Clip::Zoom
                )
            }) || [
                item.transitions.intro.as_ref(),
                item.transitions.outro.as_ref(),
            ]
            .into_iter()
            .flatten()
            .any(|effect| {
                matches!(
                    effect.kind,
                    Kind::Wipe
                        | Kind::Iris
                        | Kind::ClockWipe
                        | Kind::Blur
                        | Kind::Pixelate
                        | Kind::Dissolve
                        | Kind::TriangularFold
                        | Kind::StreakWipe
                        | Kind::Circles
                )
            }) {
                return Err("Clip and raster transitions require native rendering".into());
            }
            if item.alpha_mask_video.is_some()
                || item.compositing.alpha_mask.is_some()
                || item.motion_blur.enabled
                || item.stabilization_method() != project::VideoStabilizationMethod::Off
            {
                return Err(
                    "Alpha masks, motion blur and stabilization require native rendering".into(),
                );
            }
            for modifier in item.modifiers.iter().filter(|m| m.enabled) {
                let supported = match &modifier.effect {
                    ModifierEffect::Vector(_) | ModifierEffect::Rasterize(_) => {
                        matches!(item.content, Content::Shape(_) | Content::Text(_))
                    }
                    ModifierEffect::Raster(effect) => color_layer(
                        effect,
                        &shrimply_project_evaluation::VisualEvaluation::for_item(
                            doc, item, item.start,
                        ),
                        &mut Default::default(),
                    )
                    .is_some(),
                    _ => false,
                };
                if modifier.alpha_mask.is_some() || !supported {
                    return Err("This project uses modifiers that require native rendering".into());
                }
            }
        }
        Ok(())
    }
}

impl Video {
    pub fn inspection(target: InspectorTarget) -> Self {
        Self {
            target: Some(target),
            ..Self::default()
        }
    }

    pub fn pending(&self) -> bool {
        self.decoder.as_ref().is_some_and(|d| {
            d.missing_frame() || d.pending() && !self.presented.is_some_and(|s| s.playing)
        })
    }

    pub fn needs_frame(&self, state: player_state::Snapshot) -> bool {
        self.presented != Some(state) || self.pending()
    }

    pub fn preview(
        &mut self,
        sources: &mut HashMap<PathBuf, Source>,
        project: &Project,
        state: player_state::Snapshot,
        renderer: &mut GpuRenderer,
        bounds: Rect,
        scale: f32,
    ) -> Result<&wgpu::TextureView, String> {
        // Use project coordinates, independent of panel size, zoom and pan.
        let canvas = project.canvas_size;
        let size = (bounds.size() * scale)
            .ceil()
            .max(Vec2::ONE)
            .as_uvec2()
            .to_array();
        let size = [size[0].min(canvas.width), size[1].min(canvas.height)];
        if self.needs_frame(state)
            || self
                .composite
                .view()
                .is_none_or(|view| [view.texture().width(), view.texture().height()] != size)
        {
            let started = Instant::now();
            let image = Canvas::new(size);
            self.draw(sources, project, state, &image, renderer, None)?;
            self.composite
                .render(renderer, &image, Color::TRANSPARENT)?;
            let loading = self.decoder.as_ref().is_some_and(|d| d.missing_frame());
            self.toolbar
                .update(Some(loading), (!loading).then(|| started.elapsed()), false);
            self.presented = Some(state);
        }
        Ok(self.composite.view().expect("rendered project texture"))
    }

    pub fn draw(
        &mut self,
        sources: &mut HashMap<PathBuf, Source>,
        project: &Project,
        state: player_state::Snapshot,
        canvas: &Canvas,
        gpu: &GpuRenderer,
        export: Option<&mut Option<video::BrowserDecoder>>,
    ) -> Result<(), String> {
        let now = state.position;
        let exporting = export.is_some();
        let mode = if exporting {
            video::Mode::Export
        } else if state.playing {
            video::Mode::Playback
        } else {
            video::Mode::Scrub
        };
        let decoder_slot = export.unwrap_or(&mut self.decoder);
        self.frames.clear();
        let mut used = Vec::new();
        if let Some(decoder) = decoder_slot.as_mut() {
            decoder.begin_frame();
        }
        canvas.save();
        let size = project.canvas_size;
        let [width, height] = canvas.size();
        canvas.transform(Affine2::from_scale(vec2(
            width as f32 / size.width as f32,
            height as f32 / size.height as f32,
        )));
        let result = (|| {
            use shrimply_visual_core::{clip_transition, sequence};
            for active in sequence::active_tracks(&project.video_tracks, now, None) {
                match &self.target {
                    Some(InspectorTarget::Item(address)) if address.item_id() != active.item.id => {
                        continue;
                    }
                    Some(InspectorTarget::Track(track)) if track.track_id() != active.track_id => {
                        continue;
                    }
                    _ => {}
                }
                let held =
                    clip_transition::held_item(active.item, now, active.clip_transition.is_some());
                let item = held.as_ref();
                let sample_time = item.playback_sample_time(now);
                let local = sample_time.saturating_sub(item.start);
                if !item.visibility.value_at(local).get() {
                    continue;
                }
                use project::VideoItemContent;
                use shrimply_project_evaluation::{
                    VisualEvaluation, resolve_scalar, resolve_transform,
                };
                use shrimply_visual_core::{generated, transition, vector_modifiers};
                let evaluation = VisualEvaluation::for_item(project, item, sample_time);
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
                if let Some(clip) = active.clip_transition {
                    let spatial = clip_transition::spatial(clip, size);
                    matrix = spatial.transform * matrix;
                    opacity *= spatial.opacity;
                    if let Some((color, alpha)) =
                        clip_transition::color_layer(clip_transition::ActiveClipTransition {
                            role: clip_transition::ClipTransitionRole::Outgoing,
                            ..clip
                        })
                        .filter(|_| clip.role == clip_transition::ClipTransitionRole::Incoming)
                    {
                        canvas.rect(
                            ika_rect(Rect::from_xywh(
                                0.,
                                0.,
                                size.width as f32,
                                size.height as f32,
                            )),
                            Corners::Round(0.),
                            color.alpha_multiply(alpha).into(),
                        );
                    }
                }
                use shrimply_project_types::VideoSampleMethod;
                let sampling = match item.sample_method.value_at(local) {
                    VideoSampleMethod::Nearest => ImageSampling::Nearest,
                    VideoSampleMethod::Bilinear => ImageSampling::Linear,
                    _ if exporting || !state.playing => ImageSampling::Bicubic,
                    _ => ImageSampling::Linear,
                };
                let rect = ika_rect(Rect::from_xywh(
                    0.,
                    0.,
                    item.source_width as f32,
                    item.source_height as f32,
                ));
                // Restore in stack order, including on early return from a missing source.
                let mut layers = Layers { canvas, count: 0 };
                let blend = item.compositing.blend_mode.value_at(local);
                if !matches!(
                    blend,
                    project::LayerBlendMode::Normal | project::LayerBlendMode::PassThrough
                ) {
                    canvas.save_layer_with(opacity, LayerEffect::Blend(blend));
                    opacity = 1.;
                    layers.count += 1;
                }
                for modifier in item
                    .modifiers
                    .iter()
                    .rev()
                    .filter(|m| m.enabled && m.alpha_mask.is_none())
                {
                    if let ModifierEffect::Raster(effect) = &modifier.effect
                        && let Some(layer) = color_layer(effect, &evaluation, &mut self.expressions)
                    {
                        canvas.save_layer_with(1., layer);
                        layers.count += 1;
                    }
                }
                match &item.content {
                    VideoItemContent::Shape(_) | VideoItemContent::Text(_) => {
                        use ika::gpu::canvas::Operation;
                        let mut operations = Vec::new();
                        for modifier in item.modifiers.iter().filter(|v| v.enabled) {
                            if let ModifierEffect::Vector(effect) = &modifier.effect {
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
                        if opacity < 1. {
                            operations.insert(0, Operation::Opacity(opacity).into());
                        }
                        prepared.visual.draw_on(canvas, &operations)?;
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
                let Some(source) = sources.get_mut(item.file.path()) else {
                    continue;
                };
                let mut frame = None;
                if let Some(video) = &source.video {
                    let decoder = decoder_slot.get_or_insert_with(|| {
                        let mut decoder = video::BrowserDecoder::for_preview();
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
                let orientation = if let Some(BrowserSample::Hardware(frame)) = &frame
                    && frame.rotation() != 0
                {
                    let size = vec2(item.source_width as f32, item.source_height as f32);
                    let (rotation, encoded) =
                        ebi_core::math::media::orient_video(frame.rotation(), size)?;
                    Some((Affine2::from_translation(size * 0.5) * rotation, encoded))
                } else {
                    None
                };
                canvas.save();
                canvas.concat(matrix);
                let rect = if let Some((placement, size)) = orientation {
                    canvas.transform(placement);
                    ika_rect(Rect::from_center_size(Vec2::ZERO, size))
                } else {
                    rect
                };
                match frame {
                    Some(BrowserSample::Hardware(frame)) => {
                        match frame.data() {
                            BrowserVideo::Texture {
                                view,
                                premultiplied: true,
                            } => canvas.image_view_premultiplied(rect, view, opacity, sampling),
                            BrowserVideo::Texture { view, .. } => {
                                canvas.image_view(rect, view, opacity, sampling)
                            }
                            BrowserVideo::External(image) => {
                                canvas.web_video(rect, image, frame.id(), opacity, sampling)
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
                        canvas.image_sampled(rect, bitmap, opacity, sampling);
                    }
                    None => {
                        if let Some(view) = &source.texture {
                            canvas.image_view(rect, view, opacity, sampling);
                        }
                    }
                }
                canvas.restore();
            }
            Ok(())
        })();
        canvas.restore();
        self.bitmaps.retain(|id, _| used.contains(id));
        if let Some(decoder) = decoder_slot.as_mut() {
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

type PlaybackError = Rc<std::cell::RefCell<Option<String>>>;

fn watch_playback(promise: js_sys::Promise, failure: &PlaybackError) {
    // pause() cancels a pending play(). Only report failures for a live voice.
    let failure = Rc::downgrade(failure);
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(reason) = JsFuture::from(promise).await
            && let Some(failure) = failure.upgrade()
        {
            *failure.borrow_mut() = Some(error(reason));
        }
    });
}

struct Voice {
    failure: PlaybackError,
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
                let _ = web_sys::AudioScheduledSourceNode::stop(node);
            }
        }
    }
}

impl Media {
    pub fn stop_audio(&mut self) {
        self.playing.clear();
    }

    pub fn export_audio(&self, project: &Project) -> Result<js_sys::Array, String> {
        use js_sys::Array;
        let tracks = Array::new();
        for track in project.audio_tracks.iter().filter(|t| t.enabled) {
            for item in track.items.iter().filter(|item| item.enabled) {
                if item.transitions.to_next.is_some() {
                    return Err("Audio crossfades require native rendering".into());
                }
                if item.track_id != 0 || item.modifiers.iter().any(|m| m.enabled) {
                    return Err(
                        "Alternate audio streams and audio modifiers require native rendering"
                            .into(),
                    );
                }
                if item.repeat_strategy == project::RepeatStrategy::PingPong {
                    return Err("Ping-pong audio requires native rendering".into());
                }
                let data = self
                    .sources
                    .get(item.file.path())
                    .and_then(|source| {
                        source
                            .audio
                            .clone()
                            .map(JsValue::from)
                            .or_else(|| source.stream.as_deref().map(JsValue::from_str))
                    })
                    .ok_or_else(|| {
                        format!(
                            "Audio is offline or requires rendering: {}",
                            item.file.display()
                        )
                    })?;
                let offset = project::audio_source_time_at(item, item.start)
                    .ok_or("Audio has no source time")?;
                let speed = panko_core::fraction_as_f64(item.playback_speed);
                if speed <= 0. {
                    return Err("Reverse audio export is unavailable".into());
                }
                let levels = Array::new();
                let mut time = item.start;
                let mut previous = None;
                while time < item.end {
                    let volume = audio_volume(track, item, time);
                    if previous != Some(volume) {
                        levels.push(&Array::of2(&time.as_secs_f64().into(), &volume.into()));
                        previous = Some(volume);
                    }
                    time = time.saturating_add(project.frame_step());
                }
                let clip = Array::of5(
                    &data,
                    &item.start.as_secs_f64().into(),
                    &item.end.as_secs_f64().into(),
                    &offset.as_secs_f64().into(),
                    &speed.into(),
                );
                clip.push(&levels);
                if item.repeat_strategy == project::RepeatStrategy::Repeat {
                    clip.push(&item.source_duration.as_secs_f64().into());
                }
                tracks.push(&clip);
            }
        }
        Ok(tracks)
    }

    pub fn audio(
        &mut self,
        project: &Project,
        state: player_state::Snapshot,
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
                let volume = audio_volume(track, item, time);
                active.push(item.id);
                if let Some(voice) = self.playing.get_mut(&item.id) {
                    if let Some(failure) = voice.failure.borrow_mut().take() {
                        return Err(failure);
                    }
                    voice.gain.gain().set_value(volume);
                    match &voice.input {
                        Input::Stream(el, _) if source.stream.as_ref() == Some(&el.src()) => {
                            if voice.speed != speed {
                                el.set_playback_rate(speed);
                                voice.speed = speed;
                            }
                            if !el.seeking()
                                && el.ready_state() >= 2
                                && (offset - el.current_time()).abs() >= 0.1
                            {
                                let ended = el.ended();
                                el.set_current_time(offset);
                                if ended {
                                    watch_playback(el.play().map_err(error)?, &voice.failure);
                                }
                            }
                            continue;
                        }
                        Input::Buffer(node)
                            if voice.speed == speed
                                && node.buffer().as_ref() == source.audio.as_ref() =>
                        {
                            let expected = voice.offset + (now - voice.started) * speed;
                            if (offset - expected).abs() < 0.1 {
                                continue;
                            }
                        }
                        _ => {}
                    }
                }
                let failure = PlaybackError::default();
                if context.state() == web_sys::AudioContextState::Suspended {
                    watch_playback(context.resume().map_err(error)?, &failure);
                }
                let gain = context.create_gain().map_err(error)?;
                gain.gain().set_value(volume);
                gain.connect_with_audio_node(&context.destination())
                    .map_err(error)?;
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
                    watch_playback(el.play().map_err(error)?, &failure);
                    Input::Stream(el, node)
                } else {
                    continue;
                };
                self.playing.insert(
                    item.id,
                    Voice {
                        failure,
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

fn audio_volume(track: &project::AudioTrack, item: &project::AudioItem, time: Time) -> f32 {
    panko_media::math::audio::decibels_to_amplitude(
        track.gain_db + item.gain.decibels.value_at(time.saturating_sub(item.start)),
    ) * item.transition_gain(time)
}
