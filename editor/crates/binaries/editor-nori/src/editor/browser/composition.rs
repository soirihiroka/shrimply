//! Shared WebGPU rendering for the project, Inspect and exports.
use super::*;
use ika::compositing::PixelEffect;
use ika::draw::Corners;
use ika::gpu::{
    canvas::{Bitmap, Canvas},
    scene::{GpuRenderer, LayerEffect},
};
use ika::video::{BrowserSample, BrowserVideo};
use nori_ui::canvas::ika_rect;
use panko::Color;
use shrimply_components_nori::{MediaScreen, MediaStatus};
use shrimply_inspector_core::InspectorTarget;
use shrimply_playback_performance::{self as performance, RenderEvent};
use shrimply_visual_core::transition::{PixelEffect as Effect, RasterTransition};
use shrimply_visual_core::{
    ebi,
    sequence::{self, Selection},
};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};

enum Raster {
    Pixel(PixelEffect),
    Transform(panko::Mat3),
    Opacity(f32),
    Sampling(shrimply_project_types::VideoSampleMethod),
    Blur(Vec2),
}

fn raster(
    effect: &RasterModifierEffect,
    evaluation: &shrimply_project_evaluation::VisualEvaluation,
    expressions: &mut shrimply_project_evaluation::TransformExpressionCache,
) -> Option<Raster> {
    use shrimply_visual_core::{modifiers, vector_modifiers};
    match effect {
        RasterModifierEffect::Transform(m) => Some(Raster::Transform(
            vector_modifiers::transform(m, evaluation, expressions).matrix(),
        )),
        RasterModifierEffect::Opacity(m) => Some(Raster::Opacity(vector_modifiers::opacity(
            m,
            evaluation,
            expressions,
        ))),
        RasterModifierEffect::Sampling(m) => Some(Raster::Sampling(
            shrimply_project_evaluation::resolve(&m.method, evaluation, expressions),
        )),
        _ => pixel(modifiers::pixel_effect(effect, evaluation, expressions)?),
    }
}

fn pixel(effect: Effect) -> Option<Raster> {
    Some(Raster::Pixel(match effect {
        Effect::GaussianBlur {
            radius_x,
            radius_y,
            blur_rgb: true,
            blur_alpha: true,
        } => {
            return Some(Raster::Blur(vec2(radius_x as f32, radius_y as f32)));
        }
        Effect::TransitionBlur(radius) => return Some(Raster::Blur(Vec2::splat(radius as f32))),
        Effect::TransitionPixelate(block) => PixelEffect::Mosaic([block; 2]),
        Effect::TransitionMask(mask) => PixelEffect::Transition(mask),
        Effect::PixelateMosaic {
            block_width,
            block_height,
        } => PixelEffect::Mosaic([block_width, block_height]),
        Effect::Mirror {
            horizontal,
            vertical,
        } => PixelEffect::Mirror {
            horizontal: horizontal != 0,
            vertical: vertical != 0,
        },
        Effect::LumaKey {
            threshold,
            softness,
            invert,
        } => PixelEffect::LumaKey {
            threshold,
            softness,
            invert,
        },
        Effect::ChromaKey(key) => PixelEffect::ChromaKey {
            key: key.key,
            similarity: key.similarity,
            softness: key.softness,
            spill: key.spill,
        },
        Effect::Vignette {
            amount,
            midpoint,
            softness,
        } => PixelEffect::Vignette {
            amount,
            midpoint,
            softness,
        },
        Effect::ColorCorrection(params) => PixelEffect::ColorCorrection(params),
        Effect::Invert(amount) => PixelEffect::Invert { amount },
        Effect::Posterize(levels) => PixelEffect::Posterize {
            levels: levels.round() as u32,
        },
        Effect::ChannelMixer(matrix) => {
            let matrix = matrix.transpose();
            PixelEffect::ChannelMixer {
                red: matrix.x_axis.to_array(),
                green: matrix.y_axis.to_array(),
                blue: matrix.z_axis.to_array(),
            }
        }
        Effect::ColorizeDuotone(colors) => PixelEffect::Duotone {
            shadow: colors.shadow,
            highlight: colors.highlight,
        },
        Effect::Threshold(params) => PixelEffect::Threshold {
            low: params.low,
            high: params.high,
            amount: params.threshold,
        },
        _ => return None,
    }))
}

struct Layers<'a> {
    canvas: &'a Canvas,
    count: usize,
}
impl Layers<'_> {
    fn filter(&mut self, effect: Raster, bounds: ika::draw::Rect) {
        match effect {
            Raster::Pixel(mut effect) => {
                // Spatial filters operate across the project, even for a small source.
                use shrimply_visual_core::transition::VisualTransitionMaskKind as Kind;
                let scale = self.canvas.pixel_scale();
                match &mut effect {
                    PixelEffect::Transition(mask) => {
                        if !mask.normalized_center {
                            mask.center *= scale;
                        }
                        if matches!(
                            mask.kind,
                            Kind::Dissolve
                                | Kind::TriangularFold
                                | Kind::StreakWipe
                                | Kind::Circles
                        ) {
                            mask.grain_size = (mask.grain_size as f32 * scale.max_element())
                                .round()
                                .max(1.) as u32;
                        }
                    }
                    PixelEffect::Mosaic(block) => {
                        for (side, scale) in block.iter_mut().zip(scale.to_array()) {
                            *side = (*side as f32 * scale).round().clamp(1., 512.) as u32;
                        }
                    }
                    PixelEffect::Mirror { .. } | PixelEffect::Vignette { .. } => {}
                    _ => return self.push(1., LayerEffect::Pixel(effect)),
                }
                self.canvas
                    .save_layer_in(bounds, LayerEffect::Pixel(effect));
                self.count += 1;
            }
            Raster::Blur(radius) => {
                let sigma = radius * 0.5 * self.canvas.pixel_scale();
                for (sigma, horizontal) in [(sigma.y, false), (sigma.x, true)] {
                    if sigma > 0. {
                        self.push(1., LayerEffect::Blur { sigma, horizontal });
                    }
                }
            }
            Raster::Transform(transform) => {
                self.canvas.save();
                self.count += 1;
                self.canvas.concat(transform);
            }
            Raster::Opacity(_) | Raster::Sampling(_) => unreachable!("resolved before drawing"),
        }
    }

    fn push(&mut self, opacity: f32, effect: LayerEffect) {
        self.canvas.save_layer_with(opacity, effect);
        self.count += 1;
    }
}
impl Drop for Layers<'_> {
    fn drop(&mut self) {
        for _ in 0..self.count {
            self.canvas.restore();
        }
    }
}

pub enum Pass<'a> {
    Preview,
    Inspect(&'a Video),
    Export(Option<&'a js_sys::Map>),
    Scope(&'a project::ItemAddress),
}

#[derive(Default)]
pub struct Video {
    composite: nori_ui::Surface,
    pub toolbar: shrimply_preview_render_core::playback::toolbar::Toolbar,
    rendered: Option<(player_state::Snapshot, [u32; 2])>,
    requested: Option<player_state::Snapshot>,
    render_error: Option<String>,
    status: MediaStatus,
    isolated: nori_ui::Surface,
    plotted: Option<(ika::gpu::waveform::Mode, Option<project::ItemAddress>)>,
    last_preview: Option<(Time, Instant)>,
    scrub_images: Vec<u32>,
    pub(in crate::editor) performance: Option<performance::SharedCollector>,
    request_id: u64,
    target: Option<InspectorTarget>,
    decoder: Option<video::BrowserDecoder>,
    paint: HashMap<uuid::Uuid, shrimply_visual_core::paint::Cache>,
    expressions: shrimply_project_evaluation::TransformExpressionCache,
    samples: Decoded,
    generator: Option<shrimply_visual_core::background::Generator>,
    analysis: Option<shrimply_project_evaluation::FrameAudioAnalysis>,
    used: Vec<u32>,
    ancestors: Vec<uuid::Uuid>,
    path: String,
    key: String,
}

fn target_selection(target: &InspectorTarget, root_only: bool) -> Option<Selection<'_>> {
    match target {
        InspectorTarget::Item(address) if !root_only || address.sequence_path().is_empty() => {
            Some(Selection::Item(address))
        }
        InspectorTarget::Track(track) if !root_only || track.sequence_path().is_empty() => {
            Some(Selection::Track(track))
        }
        _ => None,
    }
}

fn is_canvas_visual(item: &project::VideoItem) -> bool {
    item.is_generated() || matches!(item.content, project::VideoItemContent::Ebi(_))
}
impl Video {
    pub fn inspection(target: InspectorTarget) -> Self {
        Self {
            target: Some(target),
            ..Self::default()
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.rendered = None;
        self.paint.clear();
    }

    pub(crate) fn decoders(&self) -> impl Iterator<Item = &video::BrowserDecoder> {
        self.decoder.iter().chain(
            self.samples
                .ebi_sources
                .values()
                .map(|(source, _)| source.decoder()),
        )
    }

    pub(crate) fn decoders_mut(&mut self) -> impl Iterator<Item = &mut video::BrowserDecoder> {
        self.decoder.iter_mut().chain(
            self.samples
                .ebi_sources
                .values_mut()
                .map(|(source, _)| source.decoder_mut()),
        )
    }

    pub fn release_decoder(&mut self) {
        if self.decoder.take().is_some()
            || self.generator.is_some()
            || !self.samples.ebi_sources.is_empty()
        {
            self.rendered = None;
            self.samples = Decoded::default();
            self.generator = None;
        }
    }

    // The parent draws before Inspect. A matching root selection can reuse
    // its finished texture without a second decoder, external upload or pass.
    pub fn inspection_view(
        &self,
        target: &InspectorTarget,
        project: &Project,
        state: player_state::Snapshot,
    ) -> Option<(&wgpu::TextureView, Option<MediaScreen>)> {
        if self.requested != Some(state) {
            return None;
        }
        let (state, _) = self.rendered?;
        let selection = target_selection(target, true)?;
        let active = sequence::active_tracks(&project.video_tracks, state.position, None);
        if active.iter().all(|item| selection.includes(item, 0)) {
            self.view().map(|view| (view, self.status.screen()))
        } else {
            None
        }
    }

    // An isolated scope replays only the selected layers from this exact
    // frame. It must never seek or advance the playback decoder.
    pub(in crate::editor) fn plot(
        &mut self,
        sources: &mut SourceMap,
        project: &Project,
        selection: &shrimply_timeline_edit::selection_state::SharedSelectionState,
        gpu: &mut GpuRenderer,
        plot: &ika::gpu::waveform::Waveform,
        mode: ika::gpu::waveform::Mode,
    ) -> Result<(), String> {
        let Some((state, _)) = self.rendered else {
            return Ok(());
        };
        let target = shrimply_preview_render_core::scope_clip(project, selection);
        if self
            .plotted
            .as_ref()
            .is_some_and(|(last, clip)| *last == mode && *clip == target)
        {
            return Ok(());
        }
        // With no source-space operations, the scope can analyze the uploaded
        // pixels directly. Rotation and effects still need the isolated pass.
        let direct = target.as_ref().and_then(|address| {
            let item = project.video_item(address)?;
            if !address.sequence_path().is_empty() || item.modifiers.iter().any(|m| m.enabled) {
                return None;
            }
            Some((item.id.to_string(), [item.source_width, item.source_height]))
        });
        let source = direct.as_ref().and_then(|(key, size)| {
            let Ok(BrowserSample::Hardware(frame)) = self.samples.frames.get(key)? else {
                return None;
            };
            if frame.rotation() != 0 {
                return None;
            }
            Some((frame, *size))
        });
        if let Some((frame, size)) = source
            && let BrowserVideo::External(image) = frame.data()
            && size == [image.width(), image.height()]
            && let Some(input) = frame.external_texture()
        {
            plot.update_external(gpu.device(), gpu.queue(), input, mode)?;
            self.plotted = Some((mode, target));
            return Ok(());
        }
        let source = source
            .and_then(|(frame, size)| {
                let (view, premultiplied) = match frame.data() {
                    BrowserVideo::Texture {
                        view,
                        premultiplied,
                    } => (view.clone(), *premultiplied),
                    BrowserVideo::External(_) => (gpu.video_view(frame.id())?, false),
                };
                let texture = view.texture();
                ([texture.width(), texture.height()] == size).then_some((view, premultiplied))
            })
            .or_else(|| {
                let (key, _) = direct?;
                Some((self.samples.backgrounds.get(&key)?.clone(), false))
            });
        let view = if let Some((view, _)) = &source {
            Some(view)
        } else if let Some(address) = &target {
            let item = project.video_item(address).expect("resolved scope clip");
            // Generated visuals bake their transform into a canvas-sized source.
            let size =
                if is_canvas_visual(item) || item.source_width == 0 || item.source_height == 0 {
                    [project.canvas_size.width, project.canvas_size.height]
                } else {
                    [item.source_width, item.source_height]
                };
            let canvas = Canvas::new(size);
            self.draw(sources, project, state, &canvas, gpu, Pass::Scope(address))?;
            // An inactive selection has no signal. Avoid allocating a full
            // source-sized multisample pass just to plot transparent pixels.
            if canvas.content_region()?.is_some() {
                if size[0].max(size[1]) > gpu.device().limits().max_texture_dimension_2d {
                    return Err("Scope source exceeds the GPU texture limit".into());
                }
                self.isolated.render(gpu, &canvas, Color::TRANSPARENT)?;
                self.isolated.view()
            } else {
                None
            }
        } else {
            self.view()
        };
        plot.update(
            gpu.device(),
            gpu.queue(),
            view,
            ika::gpu::waveform::Options {
                mode,
                premultiplied: source
                    .as_ref()
                    .is_none_or(|(_, premultiplied)| *premultiplied),
                ..Default::default()
            },
        )?;
        self.plotted = Some((mode, target));
        Ok(())
    }

    fn view(&self) -> Option<&wgpu::TextureView> {
        if self.render_error.is_some() {
            return None;
        }
        self.composite.view()
    }

    pub(in crate::editor) fn elements(
        &self,
        address: &project::ItemAddress,
    ) -> Option<(
        Arc<ebi::inspection::FrameSource>,
        Arc<[ebi::inspection::RenderedElement]>,
    )> {
        use std::fmt::Write;
        let mut key = String::new();
        for host in address.sequence_path() {
            write!(&mut key, "{host}/").unwrap();
        }
        write!(&mut key, "{}", address.item_id()).unwrap();
        self.samples.ebi_sources.get(&key)?.0.elements()
    }

    pub fn pending(&self) -> bool {
        self.render_error.is_none()
            && (self
                .samples
                .ebi_sources
                .values()
                .any(|(source, _)| source.pending())
                || self.decoder.as_ref().is_some_and(|d| {
                    d.missing_frame()
                        || d.pending() && !self.rendered.is_some_and(|(s, _)| s.playing)
                }))
    }

    pub fn needs_frame(&self, state: player_state::Snapshot) -> bool {
        self.rendered.is_none_or(|(last, _)| last != state) || self.pending()
    }

    pub fn preview(
        &mut self,
        sources: &mut SourceMap,
        project: &Project,
        mut state: player_state::Snapshot,
        renderer: &mut GpuRenderer,
        pixels: Vec2,
        parent: Option<&Video>,
    ) -> Result<(&wgpu::TextureView, Option<MediaScreen>), String> {
        self.requested = Some(state);
        let shared = parent.filter(|video| {
            video.requested == Some(state) && video.rendered.is_some() && video.view().is_some()
        });
        if let Some((presented, _)) = shared.and_then(|video| video.rendered) {
            state = presented;
        } else if state.playing
            && !state.scrubbing
            && let Some((last, _)) = self.rendered
            && last.playing
            && !last.scrubbing
            && last.revision == state.revision
            && last.playback_speed == state.playback_speed
            && state.position >= last.position
        {
            // Finish one coherent picture even if a decoder falls behind the
            // clock. Only skip ahead between pictures, never between layers.
            if self.pending() {
                state.position = last.position;
            } else if state.playback_speed == 1_u64.into() {
                let next = last.position.saturating_add(project.frame_step());
                if state.position.saturating_sub(next) <= Time::from_fraction(1, 20) {
                    state.position = state.position.min(next);
                }
            }
        }
        // Use project coordinates, independent of panel size, zoom and pan.
        let canvas = project.canvas_size;
        let size = pixels.ceil().max(Vec2::ONE).as_uvec2().to_array();
        let size = [size[0].min(canvas.width), size[1].min(canvas.height)];
        if shared.is_some() {
            self.release_decoder();
        }
        // A failed frame also consumes its request. Retrying unchanged input
        // on every event loop tick would leave even a paused editor rendering.
        if self.rendered != Some((state, size)) || self.pending() {
            self.rendered = Some((state, size));
            self.plotted = None;
            let started = Instant::now();
            let image = Canvas::new(size);
            self.render_error = self
                .draw(
                    sources,
                    project,
                    state,
                    &image,
                    renderer,
                    shared.map_or(Pass::Preview, Pass::Inspect),
                )
                .and_then(|()| {
                    if self.status.pending() && self.composite.view().is_some() {
                        return Ok(());
                    }
                    self.composite.render(renderer, &image, Color::TRANSPARENT)
                })
                .err();
            let loading = self.pending();
            // Keep the clock running while a seek waits on the decoder. A
            // pending draw reuses the previous texture and isn't a new frame.
            let moving = state.playing || state.scrubbing;
            if !moving {
                self.last_preview = None;
                self.scrub_images.clear();
            }
            let complete = !self.status.pending() && self.render_error.is_none();
            let new_picture = if state.scrubbing && complete && !self.samples.frames.is_empty() {
                // The worker can keep returning the last decoded picture as
                // the pointer moves. Count new pictures, including cache hits.
                let ids = self.samples.frames.values().filter_map(|sample| {
                    match sample.as_ref().ok()? {
                        BrowserSample::Hardware(frame) => Some(frame.id()),
                        BrowserSample::Software { id, .. } => Some(*id),
                    }
                });
                let changed = ids.clone().ne(self.scrub_images.iter().copied());
                if changed {
                    self.scrub_images.clear();
                    self.scrub_images.extend(ids);
                }
                changed
            } else {
                self.last_preview
                    .is_none_or(|(pos, _)| pos != state.position)
            };
            let elapsed = if moving && complete && new_picture {
                if state.playing
                    && !state.scrubbing
                    && let Some(collector) = &self.performance
                {
                    self.request_id = self.request_id.wrapping_add(1);
                    let request_id = self.request_id;
                    let position = state.position;
                    let project_fps = project.fps;
                    performance::record_render_event(
                        collector,
                        RenderEvent::Requested {
                            request_id,
                            position,
                        },
                    );
                    let collector = collector.clone();
                    renderer.queue().on_submitted_work_done(move || {
                        performance::record_render_event(
                            &collector,
                            RenderEvent::Completed {
                                request_id,
                                position,
                                elapsed: started.elapsed(),
                                project_fps,
                            },
                        );
                    });
                }
                let now = Instant::now();
                self.last_preview
                    .replace((state.position, now))
                    .map(|(_, previous)| now.duration_since(previous))
            } else {
                None
            };
            self.toolbar.update(Some(loading), elapsed, false);
            if shared.is_some_and(Video::pending) {
                // Replay the completed sample when the parent finishes seeking.
                self.rendered = None;
            }
        }
        if let Some(error) = &self.render_error {
            return Err(error.clone());
        }
        self.status.poll();
        Ok((
            self.composite.view().expect("rendered project texture"),
            self.status.screen(),
        ))
    }

    pub fn draw(
        &mut self,
        sources: &mut SourceMap,
        project: &Project,
        state: player_state::Snapshot,
        canvas: &Canvas,
        gpu: &mut GpuRenderer,
        pass: Pass<'_>,
    ) -> Result<(), String> {
        let now = state.position;
        let exporting = matches!(pass, Pass::Export(_));
        let mode = if exporting {
            video::Mode::Export
        } else if state.playing {
            video::Mode::Playback
        } else {
            video::Mode::Scrub
        };
        let decoded_audio = if let Pass::Export(map) = pass {
            map
        } else {
            None
        };
        let audio = match pass {
            Pass::Scope(_) => self.analysis.as_ref(),
            Pass::Inspect(parent) => parent.analysis.as_ref(),
            Pass::Preview | Pass::Export(_) => {
                self.analysis = Some(audio::analysis(project, sources, now, decoded_audio)?);
                self.analysis.as_ref()
            }
        }
        .ok_or("Missing preview frame audio analysis")?;
        self.used.clear();
        self.ancestors.clear();
        self.path.clear();
        self.key.clear();
        let samples = match pass {
            Pass::Scope(_) => Samples::Replay(&self.samples),
            Pass::Inspect(parent) => Samples::Replay(&parent.samples),
            Pass::Preview | Pass::Export(_) => {
                self.samples.frames.clear();
                self.samples.backgrounds.clear();
                for (_, visited) in self.samples.ebi_sources.values_mut() {
                    *visited = false;
                }
                if let Some(decoder) = self.decoder.as_mut() {
                    decoder.begin_frame();
                }
                Samples::Decode {
                    decoder: &mut self.decoder,
                    decoded: &mut self.samples,
                    generator: &mut self.generator,
                    used: &mut self.used,
                }
            }
        };
        canvas.save();
        let scope_depth = if let Pass::Scope(address) = pass {
            Some(address.sequence_path().len())
        } else {
            let size = project.canvas_size;
            let [width, height] = canvas.size();
            canvas.transform(Affine2::from_scale(vec2(
                width as f32 / size.width as f32,
                height as f32 / size.height as f32,
            )));
            None
        };
        let mut frame = Composition {
            screen: None,
            canvas,
            gpu,
            project,
            sources,
            mode,
            target: if let Pass::Scope(address) = pass {
                Some(Selection::Item(address))
            } else {
                self.target
                    .as_ref()
                    .and_then(|t| target_selection(t, false))
            },
            samples,
            scope_depth,
            audio,
            decoded_audio,
            paint: &mut self.paint,
            expressions: &mut self.expressions,
            ancestors: std::mem::take(&mut self.ancestors),
            path: std::mem::take(&mut self.path),
            key: std::mem::take(&mut self.key),
        };
        let result = frame.tracks(&project.video_tracks, now);
        if matches!(pass, Pass::Preview | Pass::Inspect(_)) {
            self.status.update(frame.screen);
        }
        self.ancestors = frame.ancestors;
        self.path = frame.path;
        self.key = frame.key;
        canvas.restore();
        // Warm the nearest cut on the worker after submitting visible frame
        // requests. Seek, Inspect and export must never advance that cursor.
        if result.is_ok() && matches!(pass, Pass::Preview) && self.target.is_none() && state.playing
        {
            let until = now.saturating_add(project::scaled_time_delta(
                Time::from_fraction(1, 4),
                state.playback_speed,
            ));
            let upcoming = project
                .video_tracks
                .iter()
                .filter(|track| track.enabled)
                .filter_map(|track| {
                    let next = track.items.partition_point(|item| item.start <= now);
                    let item = track.items.get(next)?;
                    let start = track.items[..next]
                        .last()
                        .filter(|previous| previous.end == item.start)
                        .and_then(|previous| previous.transitions.to_next.as_ref())
                        .filter(|transition| transition.target_item_id == item.id)
                        .map_or(item.start, |transition| {
                            panko_media::clip_transition_bounds(item.start, transition.duration).0
                        });
                    if start <= now || start > until || !item.visibility.value_at(Time::ZERO).get()
                    {
                        return None;
                    }
                    let video = sources.files.get(item.file.path())?.video.as_ref()?;
                    let held = shrimply_visual_core::clip_transition::held_item(
                        item,
                        start,
                        start < item.start,
                    );
                    let (target, next) = sample_times(&held, start, project.frame_step())?;
                    Some((start, item.id, video, target, next))
                })
                .min_by_key(|(start, ..)| *start);
            if let Some((_, id, video, target, next)) = upcoming {
                let decoder = self.decoder.get_or_insert_with(|| playback_decoder(gpu));
                decoder.preview_scale = None;
                decoder.prewarm(video, &id.to_string(), target, next.unwrap_or(target));
            }
        }
        if matches!(pass, Pass::Preview | Pass::Export(_)) {
            if let Some(generator) = &mut self.generator {
                generator.truncate(self.samples.backgrounds.len());
            }
            self.samples.ebi_sources.retain(|_, (_, visited)| *visited);
            let used = &self.used;
            self.samples.bitmaps.retain(|id, _| used.contains(id));
            if let Some(decoder) = self.decoder.as_mut() {
                decoder.end_frame();
            }
        }
        result
    }
}

fn sample_times(
    item: &project::VideoItem,
    position: Time,
    step: Time,
) -> Option<(Time, Option<Time>)> {
    Some((
        project::video_source_time_at(item, position)?,
        project::video_source_time_at(item, position.saturating_add(step)),
    ))
}

fn playback_decoder(gpu: &GpuRenderer) -> video::BrowserDecoder {
    let mut decoder = video::BrowserDecoder::for_preview();
    decoder.require_current = true;
    decoder.set_webgpu(gpu.device().clone(), gpu.queue().clone(), true);
    decoder
}

#[derive(Default)]
struct Decoded {
    bitmaps: HashMap<u32, Bitmap>,
    frames: HashMap<String, Result<BrowserSample, MediaScreen>>,
    backgrounds: HashMap<String, wgpu::TextureView>,
    ebi_sources: HashMap<String, (ebi::Source, bool)>,
}

enum Samples<'a> {
    Decode {
        decoder: &'a mut Option<video::BrowserDecoder>,
        decoded: &'a mut Decoded,
        generator: &'a mut Option<shrimply_visual_core::background::Generator>,
        used: &'a mut Vec<u32>,
    },
    // Reuse the upload identity as well as the pixels on software decoders.
    Replay(&'a Decoded),
}

impl Samples<'_> {
    // Replays and shutter samples draw the same decoded content.
    fn decoded(&self) -> &Decoded {
        match self {
            Self::Decode { decoded, .. } => decoded,
            Self::Replay(decoded) => decoded,
        }
    }
}

struct Composition<'a> {
    screen: Option<MediaScreen>,
    canvas: &'a Canvas,
    gpu: &'a mut GpuRenderer,
    project: &'a Project,
    audio: &'a shrimply_project_evaluation::FrameAudioAnalysis,
    decoded_audio: Option<&'a js_sys::Map>,
    sources: &'a mut SourceMap,
    mode: video::Mode,
    target: Option<Selection<'a>>,
    samples: Samples<'a>,
    scope_depth: Option<usize>,
    paint: &'a mut HashMap<uuid::Uuid, shrimply_visual_core::paint::Cache>,
    expressions: &'a mut shrimply_project_evaluation::TransformExpressionCache,
    ancestors: Vec<uuid::Uuid>,
    path: String,
    key: String,
}

fn format_key(key: &mut String, path: &str, id: uuid::Uuid) {
    use std::fmt::Write;
    key.clear();
    write!(key, "{path}{id}").unwrap();
}

impl Composition<'_> {
    fn folded(
        &mut self,
        item: &project::VideoItem,
        reference: project::SequenceReference,
        sample_time: Time,
    ) -> Result<(), String> {
        let Some((sequence, time)) =
            sequence::resolve(self.project, item, reference, sample_time, &self.ancestors)?
        else {
            return Ok(());
        };
        // Two instances can be at different source times in the same frame.
        let prefix = self.path.len();
        use std::fmt::Write;
        write!(&mut self.path, "{}/", item.id).unwrap();
        self.ancestors.push(reference.sequence_id);
        self.tracks(&sequence.video_tracks, time)?;
        self.ancestors.pop();
        self.path.truncate(prefix);
        Ok(())
    }

    fn tracks(&mut self, tracks: &[project::VisualTrack], now: Time) -> Result<(), String> {
        use shrimply_visual_core::clip_transition;
        let canvas = self.canvas;
        let project = self.project;
        let size = project.canvas_size;
        let canvas_bounds = ika_rect(Rect::from_xywh(
            0.,
            0.,
            size.width as f32,
            size.height as f32,
        ));
        for active in sequence::active_tracks(tracks, now, None) {
            if self
                .target
                .is_some_and(|target| !target.includes(&active, self.ancestors.len()))
            {
                continue;
            }
            let held =
                clip_transition::held_item(active.item, now, active.clip_transition.is_some());
            let item = held.as_ref();
            let sample_time = item.playback_sample_time(now);
            let local = sample_time.saturating_sub(item.start);
            let evaluation =
                VisualEvaluation::for_item_with_audio(project, item, sample_time, self.audio);
            if !shrimply_project_evaluation::resolve_bool(
                &item.visibility,
                &evaluation,
                self.expressions,
            ) {
                continue;
            }
            use project::VideoItemContent;
            use shrimply_project_evaluation::{
                VisualEvaluation, resolve_scalar, resolve_transform,
            };
            use shrimply_visual_core::{generated, transition, vector_modifiers};
            // Native scopes sample the selected layer before placement. A
            // folded host only supplies the nested time and instance path.
            let depth = self.ancestors.len();
            if self.scope_depth.is_some_and(|target| depth < target) {
                if let VideoItemContent::FoldedSequence(reference) = &item.content {
                    self.folded(item, *reference, sample_time)?;
                }
                continue;
            }
            let isolated = self.scope_depth == Some(depth);
            let exporting = self.mode == video::Mode::Export;
            if exporting {
                if item.alpha_mask_video.is_some()
                    || item.compositing.alpha_mask.is_some()
                    || item.stabilization_method() != project::VideoStabilizationMethod::Off
                {
                    return Err("Alpha masks and stabilization require native rendering".into());
                }
            }
            let transform = resolve_transform(&item.transform, &evaluation, self.expressions);
            let mut transitions = [None, None];
            let (matrix, mut opacity) = if isolated {
                let matrix = if is_canvas_visual(item)
                    && !matches!(item.content, VideoItemContent::Background(_))
                {
                    transform.matrix()
                } else {
                    panko::Mat3::IDENTITY
                };
                (matrix, 1.)
            } else {
                let mut matrix = transform.matrix();
                let mut opacity =
                    resolve_scalar(&item.compositing.opacity, &evaluation, self.expressions)
                        .clamp(0., 1.);
                if let Some((side, effect, visible, _)) =
                    transition::active_visual_transition(item, now)
                {
                    match transition::raster_plan(side, effect, visible, transform.position) {
                        Some(RasterTransition::Pixel(effect)) => transitions[0] = Some(effect),
                        Some(RasterTransition::Origami(_)) if exporting => {
                            return Err("Origami requires native rendering".into());
                        }
                        _ => {}
                    }
                    let spatial = transition::spatial(effect, visible, transform.position);
                    matrix = spatial.transform * matrix;
                    opacity *= spatial.opacity;
                }
                if let Some(clip) = active.clip_transition {
                    if exporting && clip.definition.kind == project::VisualClipTransitionKind::Morph
                    {
                        return Err("Clip morph requires native rendering".into());
                    }
                    if clip.role == clip_transition::ClipTransitionRole::Incoming {
                        transitions[1] = transition::clip_mask(&clip.definition, clip.progress);
                    }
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
                            canvas_bounds,
                            Corners::Round(0.),
                            color.alpha_multiply(alpha).into(),
                        );
                    }
                }
                (matrix, opacity)
            };
            use shrimply_project_types::VideoSampleMethod;
            let mut method = item.sample_method.value_at(local);
            let rect = ika_rect(Rect::from_xywh(
                0.,
                0.,
                item.source_width as f32,
                item.source_height as f32,
            ));
            // Restore in stack order, including on early return from a missing source.
            let mut layers = Layers { canvas, count: 0 };
            let blend = item.compositing.blend_mode.value_at(local);
            if !isolated
                && !matches!(
                    blend,
                    project::LayerBlendMode::Normal | project::LayerBlendMode::PassThrough
                )
            {
                layers.push(opacity, LayerEffect::Blend(blend));
                opacity = 1.;
            }
            for effect in transitions.into_iter().rev().flatten() {
                layers.filter(
                    pixel(effect).ok_or("Unsupported transition filter")?,
                    canvas_bounds,
                );
            }
            for modifier in item.modifiers.iter().rev().filter(|m| m.enabled) {
                if modifier.alpha_mask.is_some() {
                    if exporting {
                        return Err("Modifier alpha masks are unavailable".into());
                    }
                    continue;
                }
                let ModifierEffect::Raster(effect) = &modifier.effect else {
                    if exporting
                        && !(matches!(modifier.effect, ModifierEffect::Vector(_))
                            && matches!(
                                item.content,
                                VideoItemContent::Text(_)
                                    | VideoItemContent::Shape(_)
                                    | VideoItemContent::Paint(_)
                            ))
                    {
                        return Err("Unsupported visual modifier".into());
                    }
                    continue;
                };
                match raster(effect, &evaluation, self.expressions) {
                    Some(Raster::Opacity(alpha)) => opacity *= alpha,
                    Some(Raster::Sampling(sampling)) => method = sampling,
                    Some(filter) => layers.filter(filter, canvas_bounds),
                    None if exporting => return Err("Unsupported raster modifier".into()),
                    None => {}
                }
            }
            let sampling = match method {
                VideoSampleMethod::Nearest => ImageSampling::Nearest,
                VideoSampleMethod::Bilinear => ImageSampling::Linear,
                VideoSampleMethod::Mitchell => ImageSampling::Bicubic,
                _ if exporting && method != VideoSampleMethod::Bicubic => {
                    return Err(format!("{method:?} sampling is unavailable for export"));
                }
                _ if self.mode != video::Mode::Playback => ImageSampling::Bicubic,
                _ => ImageSampling::Linear,
            };
            use shrimply_visual_core::motion_blur;
            let blur = if !isolated && item.motion_blur.enabled {
                motion_blur::relative_transforms(
                    motion_blur::Request {
                        project,
                        item,
                        position: sample_time,
                        current: transform.composed(),
                        content_accurate: self.mode != video::Mode::Playback,
                    },
                    self.expressions,
                    |position| {
                        audio::analysis(project, self.sources, position, self.decoded_audio)
                            .expect("validated audio timeline")
                    },
                )
                .map(|transforms| {
                    ika::gpu::canvas::Operation::MotionBlur(
                        transforms.into_iter().map(|sample| sample.matrix).collect(),
                    )
                })
            } else {
                None
            };
            if blur.is_some() {
                // Add shutter samples to a transparent layer, then blend the result once.
                layers.push(1., LayerEffect::Normal);
            }
            canvas.draw_operations(blur.as_slice(), || {
                let mut layers = Layers { canvas, count: 0 };
                match &item.content {
                    VideoItemContent::Shape(_) | VideoItemContent::Text(_) | VideoItemContent::Paint(_) => {
                        use ika::gpu::canvas::Operation;
                        let mut operations = Vec::new();
                        for modifier in item
                            .modifiers
                            .iter()
                            .filter(|v| v.enabled && v.alpha_mask.is_none())
                        {
                            if let ModifierEffect::Vector(effect) = &modifier.effect {
                                operations.extend(vector_modifiers::operation(
                                    effect,
                                    &evaluation,
                                    self.expressions,
                                ));
                            }
                        }
                        let masks = shrimply_visual_core::text::take_masks(&mut operations);
                        let prepared = generated::prepare_vector(
                            size,
                            item,
                            evaluation.clone(),
                            generated::transition(item, now, false),
                            self.expressions,
                            generated::VectorOptions {
                                masks, morph_endpoint:false,
                                paint_cache: || self.paint.entry(item.id).or_default().clone(),
                            },
                        )?;
                        operations.insert(
                            0,
                            Operation::Transform(matrix * prepared.offset.matrix).into(),
                        );
                        if opacity < 1. {
                            operations.insert(0, Operation::Opacity(opacity).into());
                        }
                        prepared.visual.draw_on(canvas, &operations)?;
                        return Ok(());
                    }
                    VideoItemContent::FoldedSequence(reference) => {
                        if blend == project::LayerBlendMode::PassThrough && opacity == 1. {
                            canvas.save();
                        } else {
                            canvas.save_layer(opacity);
                        }
                        layers.count += 1;
                        canvas.concat(matrix);
                        canvas.clip_rect(rect, Corners::Round(0.));
                        self.folded(item, *reference, sample_time)?;
                        return Ok(());
                    }
                    VideoItemContent::Ebi(_) => {
                        format_key(&mut self.key, &self.path, item.id);
                        let source = match &mut self.samples {
                            Samples::Replay(decoded) => decoded
                                .ebi_sources
                                .get(self.key.as_str())
                                .map(|(source, _)| source),
                            Samples::Decode { decoded, .. } => {
                                if !decoded.ebi_sources.contains_key(self.key.as_str()) {
                                    decoded
                                        .ebi_sources
                                        .insert(self.key.clone(), Default::default());
                                }
                                let (source, visited) =
                                    decoded.ebi_sources.get_mut(self.key.as_str()).unwrap();
                                if !*visited {
                                    source.render(self.gpu, project, item, sample_time, self.mode)?;
                                    *visited = true;
                                }
                                Some(&*source)
                            }
                        };
                        if source.is_some_and(|source| source.pending()) {
                            self.screen.get_or_insert(MediaScreen::Loading);
                        }
                        if let Some(view) = source.and_then(|source| source.view()) {
                            layers.count += 1;
                            canvas.save();
                            canvas.concat(matrix);
                            canvas.image_view_premultiplied(canvas_bounds, view, opacity, sampling);
                        }
                        return Ok(());
                    }
                    VideoItemContent::Background(background) => {
                        use shrimply_visual_core::background;
                        let Some(time) = project::generated_item_time(item, sample_time) else {
                            return Ok(());
                        };
                        layers.count += 1;
                        canvas.save();
                        canvas.concat(matrix);
                        format_key(&mut self.key, &self.path, item.id);
                        if let Some(view) = self.samples.decoded().backgrounds.get(self.key.as_str())
                        {
                            canvas.image_view(canvas_bounds, view, opacity, sampling);
                            return Ok(());
                        }
                        let resolved = background::resolve(background, &evaluation, self.expressions);
                        if let shrimply_background::BackgroundGenerator::SolidColor(solid) =
                            &resolved.generator
                        {
                            canvas.rect(
                                canvas_bounds,
                                Corners::Round(0.),
                                solid.color.value_at(time).alpha_multiply(opacity).into(),
                            );
                        } else {
                            let Samples::Decode {
                                decoded, generator, ..
                            } = &mut self.samples
                            else {
                                return Err("Missing background sample".into());
                            };
                            let params = background::uniforms(size.width, size.height, time, &resolved);
                            let device = self.gpu.device();
                            let output = generator
                                .get_or_insert_with(|| background::Generator::new(device))
                                .render(device, self.gpu.queue(), decoded.backgrounds.len(), params)?;
                            canvas.image_view(canvas_bounds, output, opacity, sampling);
                            decoded.backgrounds.insert(self.key.clone(), output.clone());
                        }
                        return Ok(());
                    }
                    _ => {}
                }
                let source = self
                    .sources.files
                    .get_mut(item.file.path())
                    .filter(|source| source.video.is_some() || source.image.is_some());
                let Some(source) = source else {
                    if exporting {
                        return Err(format!(
                            "Offline or unsupported visual source: {}",
                            item.file.display()
                        ));
                    }
                    self.screen = Some(MediaScreen::Offline);
                    return Ok(());
                };
                canvas.save();
                layers.count += 1;
                canvas.concat(matrix);
                let mut frame = None;
                if let Some(video) = &source.video {
                    format_key(&mut self.key, &self.path, item.id);
                    let sample = if let Some(frame) = self.samples.decoded().frames.get(self.key.as_str()) {
                        frame.clone()
                    } else if let Samples::Decode { decoder: slot, decoded, .. } = &mut self.samples {
                        let decoder = slot.get_or_insert_with(|| playback_decoder(self.gpu));
                        let Some((target, next)) = sample_times(item, now, project.frame_step())
                        else {
                            return Ok(());
                        };
                        decoder.preview_scale = Some(canvas.pixel_scale().max_element());
                        let sample = match decoder.sample(video, &self.key, target, next, self.mode)
                        {
                            Ok(sample) => sample.ok_or(MediaScreen::Loading),
                            Err(error) if !exporting => {
                                tracing::warn!(%error, source = %item.file.display(), "Video source unavailable");
                                Err(MediaScreen::Offline)
                            }
                            Err(error) => return Err(error),
                        };
                        decoded.frames.insert(self.key.clone(), sample.clone());
                        sample
                    } else {
                        return Ok(());
                    };
                    match sample {
                        Ok(sample) => frame = Some(sample),
                        Err(screen) => {
                            if self.screen != Some(MediaScreen::Offline) {
                                self.screen = Some(screen);
                            }
                            return Ok(());
                        }
                    }
                } else if let Some(Still::Browser(bitmap)) = &source.image {
                    let texture = ika::gpu::copy_external_rgba(
                        self.gpu.device(),
                        self.gpu.queue(),
                        &wgpu::ExternalImageSource::ImageBitmap(bitmap.clone()),
                    )?;
                    bitmap.close();
                    source.image = Some(Still::Texture(texture.create_view(&Default::default())));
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
                let rect = if let Some((placement, size)) = orientation {
                    canvas.transform(placement);
                    ika_rect(Rect::from_center_size(Vec2::ZERO, size))
                } else {
                    rect
                };
                match frame {
                    Some(BrowserSample::Hardware(frame)) => match frame.data() {
                        BrowserVideo::Texture {
                            view,
                            premultiplied: true,
                        } => canvas.image_view_premultiplied(rect, view, opacity, sampling),
                        BrowserVideo::Texture { view, .. } => {
                            canvas.image_view(rect, view, opacity, sampling)
                        }
                        BrowserVideo::External(image) => {
                            if let Some(input) = frame.external_texture() {
                                canvas.external_video(rect, input, opacity, sampling);
                            } else {
                                canvas.web_video(rect, image, frame.id(), opacity, sampling);
                            }
                        }
                    },
                    Some(BrowserSample::Software { id, rgba }) => {
                        let bitmap = match &mut self.samples {
                            Samples::Replay(decoded) => &decoded.bitmaps[&id],
                            Samples::Decode { decoded, used, .. } => {
                                used.push(id);
                                decoded.bitmaps.entry(id).or_insert_with(|| {
                                    Bitmap::new(
                                        source.video.as_ref().unwrap().metadata().display_size(),
                                        rgba,
                                    )
                                    .expect("decoded RGBA frame")
                                })
                            }
                        };
                        canvas.image_sampled(rect, bitmap, opacity, sampling);
                    }
                    None => match source.image.as_ref().expect("still image") {
                        Still::Texture(view) => canvas.image_view(rect, view, opacity, sampling),
                        Still::Raster(bitmap) => canvas.image_sampled(rect, bitmap, opacity, sampling),
                        Still::Svg(svg) => svg.draw(canvas, rect, opacity)?,
                        Still::Browser(_) => unreachable!("uploaded before drawing"),
                    },
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}
