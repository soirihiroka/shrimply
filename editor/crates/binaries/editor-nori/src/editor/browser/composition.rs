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
use shrimply_components_nori::{LoadingDelay, MediaScreen, MediaStatus};
use shrimply_inspector_core::InspectorTarget;
use shrimply_playback_performance::{self as performance, RenderEvent};
use shrimply_visual_core::raster_modifiers::{
    self as raster, Operation as Raster, PointOp, SpatialState, filters,
};
use shrimply_visual_core::transition::{PixelEffect as Effect, RasterTransition};
use shrimply_visual_core::{
    ebi,
    sequence::{self, Selection},
};
use shrimply_visual_modifiers::ModifierEffect;

fn pixel(effect: Effect) -> Option<PixelEffect> {
    Some(match effect {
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
    })
}

fn specialized(method: shrimply_project_types::VideoSampleMethod) -> bool {
    use shrimply_project_types::VideoSampleMethod::*;
    !matches!(method, Bicubic | Nearest | Bilinear | Mitchell)
}

struct Layers<'a> {
    canvas: &'a Canvas,
    count: usize,
}
impl Layers<'_> {
    fn filter(&mut self, effect: Effect, bounds: ika::draw::Rect) {
        if effect.is_identity() {
            return;
        }
        let effect = raster::scaled(effect, self.canvas.pixel_scale());
        if let Some(effect) = pixel(effect) {
            // Spatial filters operate across the project, even for a small source.
            if !matches!(
                effect,
                PixelEffect::Transition(_)
                    | PixelEffect::Mosaic(_)
                    | PixelEffect::Mirror { .. }
                    | PixelEffect::Vignette { .. }
            ) {
                return self.push(1., LayerEffect::Pixel(effect));
            }
            self.canvas
                .save_layer_in(bounds, LayerEffect::Pixel(effect));
            self.count += 1;
        } else {
            self.push(
                1.,
                LayerEffect::Compute(filters::pixels(effect, self.canvas.size()).into()),
            );
        }
    }

    fn spatial_filter(
        &self,
        mut state: SpatialState,
        source: bool,
        opacity: f32,
    ) -> Result<ika::compositing::compute::Filter, String> {
        state.parameters.opacity = opacity;
        let mut params = state.sampled();
        let size = self.canvas.size();
        let device = self.canvas.local_to_device();
        let mut input_size = [params.source_width, params.source_height];
        if input_size.contains(&0) || !device.is_finite() || !device.inverse().is_finite() {
            return Err("Invalid raster source dimensions or transform".into());
        }
        // Inner effects already rendered a full preview image. Convert back
        // through project space before applying a later crop or transform.
        params.inverse *= raster::affine_matrix(device.inverse());
        if !source {
            input_size = size;
            params.inverse = raster::affine_matrix(device) * params.inverse;
            let scale = self.canvas.pixel_scale();
            for (i, edge) in params.padding.iter_mut().enumerate() {
                *edge *= scale[1 - i % 2];
            }
        }
        Ok(filters::spatial(size, input_size, params))
    }

    fn spatial(
        &mut self,
        state: SpatialState,
        source: bool,
        method: &mut shrimply_project_types::VideoSampleMethod,
    ) -> Result<(), String> {
        let params = state.sampled();
        if params.padding == [0.; 4] {
            if source && !specialized(params.sample_method) {
                *method = params.sample_method;
                if state.transform != panko::Mat3::IDENTITY || params.crop != [0.; 4] {
                    self.canvas.save();
                    self.count += 1;
                    self.canvas.concat(state.transform);
                    if params.crop != [0.; 4] {
                        let [top, right, bottom, left] = params.crop;
                        let w = params.source_width as f32;
                        let h = params.source_height as f32;
                        self.canvas.clip_rect(
                            ika_rect(Rect::from_xywh(
                                left * w,
                                top * h,
                                (1. - left - right) * w,
                                (1. - top - bottom) * h,
                            )),
                            Corners::Round(0.),
                        );
                    }
                }
                return Ok(());
            }
            if !source && params.crop == [0.; 4] && state.transform == panko::Mat3::IDENTITY {
                return Ok(());
            }
        }
        self.compute(self.spatial_filter(state, source, 1.)?, source, method);
        Ok(())
    }

    fn compute(
        &mut self,
        filter: ika::compositing::compute::Filter,
        source: bool,
        method: &mut shrimply_project_types::VideoSampleMethod,
    ) {
        self.push(1., LayerEffect::Compute(filter.into()));
        if source {
            *method = shrimply_project_types::VideoSampleMethod::Nearest;
            self.canvas
                .transform(self.canvas.local_to_device().inverse());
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

type Morphs = HashMap<
    (uuid::Uuid, uuid::Uuid),
    std::rc::Rc<shrimply_visual_core::vector_morph::PreparedVectorMorph>,
>;

#[derive(Default)]
pub struct Video {
    morphs: Morphs,
    morph_revision: u64,
    composite: nori_ui::Surface,
    pub toolbar: shrimply_preview_render_core::playback::toolbar::Toolbar,
    rendered: Option<(player_state::Snapshot, [u32; 2])>,
    requested: Option<player_state::Snapshot>,
    render_error: Option<String>,
    pub status: MediaStatus<String>,
    screens: std::collections::HashMap<String, MediaScreen>,
    loading_delay: LoadingDelay,
    late: bool,
    isolated: nori_ui::Surface,
    pub(in crate::editor) rgb_scope: bool,
    plotted: Option<(
        ika::gpu::waveform::Mode,
        Option<project::ItemAddress>,
        [u32; 2],
        u32,
    )>,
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

fn collect_vector_operations(
    item: &project::VideoItem,
    evaluation: &shrimply_project_evaluation::VisualEvaluation,
    expressions: &mut shrimply_project_evaluation::TransformExpressionCache,
) -> Vec<shrimply_visual_core::generated::VectorOperation> {
    let mut operations = Vec::new();
    for modifier in item
        .modifiers
        .iter()
        .filter(|v| v.enabled && !v.alpha_mask.as_ref().is_some_and(|mask| mask.enabled))
    {
        if let ModifierEffect::Vector(effect) = &modifier.effect {
            operations.extend(shrimply_visual_core::vector_modifiers::operation(
                effect,
                evaluation,
                expressions,
            ));
        }
    }
    operations
}

fn cached_browser_asciinema(
    asset: &project::Asset,
) -> Option<std::sync::Arc<ika::asciinema::Recording>> {
    let bytes = asset
        .browser_media::<Vec<u8>>()
        .cloned()
        .or_else(|| asset.read().ok())?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&bytes, &mut hasher);
    let key = std::hash::Hasher::finish(&hasher);
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<u64, std::sync::Arc<ika::asciinema::Recording>>> =
            std::cell::RefCell::new(HashMap::new());
    }
    CACHE.with_borrow_mut(|cache| {
        if let Some(hit) = cache.get(&key) {
            return Some(hit.clone());
        }
        if cache.len() >= 32 {
            cache.clear();
        }
        let rec = std::sync::Arc::new(ika::asciinema::Recording::parse(&bytes).ok()?);
        cache.insert(key, rec.clone());
        Some(rec)
    })
}

fn vector_endpoint(item: &project::VideoItem, time: Time) -> bool {
    use shrimply_visual_core::transition;
    use shrimply_visual_modifiers::VectorModifierEffect as Vector;
    if let Some((side, transition, visible, _)) = transition::active_visual_transition(item, time)
        && transition::raster_plan(side, transition, visible, Vec2::ZERO).is_some()
    {
        return false;
    }
    use project::VideoItemContent;
    matches!(
        item.content,
        VideoItemContent::Shape(_) | VideoItemContent::Text(_) | VideoItemContent::Paint(_)
    ) && item.alpha_mask_video.is_none()
        && !item
            .compositing
            .alpha_mask
            .as_ref()
            .is_some_and(|m| m.enabled)
        && !item.motion_blur.enabled
        && item.modifiers.iter().filter(|m| m.enabled).all(|m| {
            matches!(&m.effect, ModifierEffect::Vector(v) if !matches!(**v, Vector::ShakyPath(_) | Vector::TextMask(_)))
                && !m.alpha_mask.as_ref().is_some_and(|m| m.enabled)
        })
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
        self.plotted = None;
        self.paint.clear();
        self.morphs.clear();
        self.late = false;
        self.screens.clear();
        self.status.update(&self.screens);
        self.loading_delay = LoadingDelay::default();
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
            self.invalidate();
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
    ) -> Option<&wgpu::TextureView> {
        if self.requested != Some(state) {
            return None;
        }
        let (state, _) = self.rendered?;
        let selection = target_selection(target, true)?;
        let active = sequence::active_tracks(&project.video_tracks, state.position, None);
        if active.iter().all(|item| selection.includes(item, 0)) {
            self.view()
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
        plot: &mut ika::gpu::waveform::Waveform,
        options: ika::gpu::waveform::Options,
    ) -> Result<(), String> {
        let mode = options.mode;
        let size = options.size;
        let scale_bits = options.scale.max(1.0).to_bits();
        let Some((state, _)) = self.rendered else {
            if self.plotted != Some((mode, None, size, scale_bits)) {
                plot.update(gpu.device(), gpu.queue(), None, options)?;
                self.plotted = Some((mode, None, size, scale_bits));
            }
            return Ok(());
        };
        let target = shrimply_preview_render_core::scope_clip(project, selection);
        if self.plotted.as_ref().is_some_and(|(last, clip, s, dpi)| {
            *last == mode && *clip == target && *s == size && *dpi == scale_bits
        }) {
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
        if let Some((frame, source_size)) = source
            && let BrowserVideo::External(image) = frame.data()
            && source_size == [image.width(), image.height()]
            && let Some(input) = frame.external_texture()
        {
            plot.update_external(gpu.device(), gpu.queue(), input, options)?;
            self.plotted = Some((mode, target, size, scale_bits));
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
                premultiplied: source
                    .as_ref()
                    .is_none_or(|(_, premultiplied)| *premultiplied),
                ..options
            },
        )?;
        self.plotted = Some((mode, target, size, scale_bits));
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
        ebi::inspection::ElementTree,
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

    pub fn uses_external_textures(&self) -> bool {
        !self.samples.frames.is_empty() && self.samples.frames.values().all(|sample| {
            matches!(sample, Ok(BrowserSample::Hardware(frame)) if frame.external_texture().is_some())
        })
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
        parent: Option<&Video>,
    ) -> Result<&wgpu::TextureView, String> {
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
            && if project::playback_speed_is_negative(state.playback_speed) {
                state.position <= last.position
            } else {
                state.position >= last.position
            }
        {
            // Finish one coherent picture even if a decoder falls behind the
            // clock. Only skip ahead between pictures, never between layers.
            if self.late {
                state.position = last.position;
            } else if state.playback_speed == 1_u64.into() {
                let next = last.position.saturating_add(project.frame_step());
                if state.position.saturating_sub(next) <= Time::from_fraction(1, 20) {
                    state.position = state.position.min(next);
                }
            } else if state.playback_speed == panko_core::fraction_new(-1, 1) {
                let next = last.position.saturating_sub(project.frame_step());
                if next.saturating_sub(state.position) <= Time::from_fraction(1, 20) {
                    state.position = state.position.max(next);
                }
            }
        }
        // Use project coordinates, independent of panel size, zoom and pan.
        let canvas = project.canvas_size;
        let size = [canvas.width, canvas.height];
        if size[0].max(size[1]) > renderer.device().limits().max_texture_dimension_2d {
            return Err("Project canvas exceeds the GPU texture size limit".into());
        }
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
                    let loading = MediaScreen::loading(&self.screens);
                    if (self.loading_delay.hold(loading) || self.late)
                        && self.composite.view().is_some()
                    {
                        return Ok(());
                    }
                    self.composite
                        .render(renderer, &image, Color::TRANSPARENT)?;
                    self.status.update(&self.screens);
                    Ok(())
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
            let complete = !self.late && self.screens.is_empty() && self.render_error.is_none();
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
        Ok(self.composite.view().expect("rendered project texture"))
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
        if self.morph_revision != state.revision {
            self.morph_revision = state.revision;
            self.morphs.clear();
        }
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
            None
        };
        let mut frame = Composition {
            screens: Default::default(),
            late: false,
            canvas,
            gpu,
            project,
            sources,
            mode,
            reverse_playback: state.playing
                && project::playback_speed_is_negative(state.playback_speed),
            target: if let Pass::Scope(address) = pass {
                Some(Selection::Item(address))
            } else {
                self.target
                    .as_ref()
                    .and_then(|t| target_selection(t, false))
            },
            samples,
            scope_depth,
            content_accurate: self.rgb_scope
                || scope_depth.is_some()
                || mode != video::Mode::Playback,
            audio,
            decoded_audio,
            morphs: &mut self.morphs,
            paint: &mut self.paint,
            expressions: &mut self.expressions,
            input_stack: Vec::new(),
            input_count: 0,
            sequence_path: Vec::new(),
            positions: vec![now],
            scope_origin: now,
            ancestors: std::mem::take(&mut self.ancestors),
            path: std::mem::take(&mut self.path),
            key: std::mem::take(&mut self.key),
        };
        let result = frame.tracks(&project.video_tracks, now);
        if matches!(pass, Pass::Preview | Pass::Inspect(_)) {
            self.screens = frame.screens;
            self.late = frame.late;
        }
        self.ancestors = frame.ancestors;
        self.path = frame.path;
        self.key = frame.key;
        canvas.restore();
        // Warm the nearest cut on the worker after submitting visible frame
        // requests. Seek, Inspect and export must never advance that cursor.
        if result.is_ok()
            && matches!(pass, Pass::Preview)
            && self.target.is_none()
            && state.playing
            && !project::playback_speed_is_negative(state.playback_speed)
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
                    let (target, next) = sample_times(&held, start, project.frame_step(), false)?;
                    Some((start, item.id, video, target, next))
                })
                .min_by_key(|(start, ..)| *start);
            if let Some((_, id, video, target, next)) = upcoming {
                let decoder = self.decoder.get_or_insert_with(|| playback_decoder(gpu));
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
    reverse: bool,
) -> Option<(Time, Option<Time>)> {
    let next_position = if reverse {
        position.saturating_sub(step)
    } else {
        position.saturating_add(step)
    };
    Some((
        project::video_source_time_at(item, position)?,
        (next_position != position)
            .then(|| project::video_source_time_at(item, next_position))
            .flatten(),
    ))
}

fn playback_decoder(gpu: &GpuRenderer) -> video::BrowserDecoder {
    let mut decoder = video::BrowserDecoder::for_preview();
    decoder.require_current = true;
    decoder.set_webgpu(gpu.device().clone(), gpu.queue().clone(), true);
    decoder
}

#[derive(Clone, Copy)]
enum MissingSample {
    Late,
    Screen(MediaScreen),
}

#[derive(Default)]
struct Decoded {
    bitmaps: HashMap<u32, Bitmap>,
    frames: HashMap<String, Result<BrowserSample, MissingSample>>,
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
    screens: std::collections::HashMap<String, MediaScreen>,
    late: bool,
    canvas: &'a Canvas,
    gpu: &'a mut GpuRenderer,
    project: &'a Project,
    audio: &'a shrimply_project_evaluation::FrameAudioAnalysis,
    decoded_audio: Option<&'a js_sys::Map>,
    sources: &'a mut SourceMap,
    mode: video::Mode,
    reverse_playback: bool,
    target: Option<Selection<'a>>,
    samples: Samples<'a>,
    scope_depth: Option<usize>,
    content_accurate: bool,
    morphs: &'a mut Morphs,
    paint: &'a mut HashMap<uuid::Uuid, shrimply_visual_core::paint::Cache>,
    expressions: &'a mut shrimply_project_evaluation::TransformExpressionCache,
    input_stack: Vec<raster::ExternalDependency>,
    input_count: usize,
    sequence_path: Vec<uuid::Uuid>,
    positions: Vec<Time>,
    scope_origin: Time,
    ancestors: Vec<uuid::Uuid>,
    path: String,
    key: String,
}

// Distinct offsets get stable decode cursors across playback and scope replay.
// Nested effects requesting the same earlier frame share one decoded sample.
fn append_item_key(key: &mut String, id: uuid::Uuid, offset: Time) {
    use std::fmt::Write;
    write!(key, "{id}").unwrap();
    if offset != Time::ZERO {
        write!(key, "@{}", offset.as_nanos_i128()).unwrap();
    }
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
        let offset = self
            .scope_origin
            .signed_sub(self.positions[self.ancestors.len()]);
        append_item_key(&mut self.path, item.id, offset);
        self.path.push('/');
        let origin = std::mem::replace(&mut self.scope_origin, time);
        self.ancestors.push(reference.sequence_id);
        self.sequence_path.push(item.id);
        self.positions.push(time);
        let result = self.tracks(&sequence.video_tracks, time);
        self.scope_origin = origin;
        self.positions.pop();
        self.sequence_path.pop();
        self.ancestors.pop();
        self.path.truncate(prefix);
        result
    }

    fn draw_input(
        &mut self,
        tracks: &[project::VisualTrack],
        source: raster::ExternalDependency,
    ) -> Result<(), String> {
        if self
            .input_stack
            .iter()
            .any(|v| v.address == source.address && v.before == source.before)
        {
            return Err("Cyclic modifier source".into());
        }
        self.input_count += 1;
        raster::check_input_budget(self.canvas.size(), self.input_count)?;
        let position = source.position();
        let depth = self.ancestors.len();
        let previous = std::mem::replace(&mut self.positions[depth], position);
        self.input_stack.push(source);
        let result = self.tracks(tracks, position);
        self.input_stack.pop();
        self.positions[depth] = previous;
        result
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
        let input = self
            .input_stack
            .last()
            .filter(|source| source.address.sequence_path() == self.sequence_path)
            .map(|source| (source.address.item_id(), source.before));
        let before = input.and_then(|(_, before)| before);
        let items = sequence::active_tracks(
            tracks,
            now,
            input.as_ref().map(|(id, _)| std::slice::from_ref(id)),
        );
        let mut outgoing = None;
        for (index, active) in items.iter().enumerate() {
            if self.input_stack.is_empty()
                && self
                    .target
                    .is_some_and(|target| !target.includes(active, self.ancestors.len()))
            {
                continue;
            }
            let morph = sequence::morph_endpoint(&items, index).filter(|endpoint| {
                self.target.is_none()
                    && input.is_none()
                    && vector_endpoint(active.item, endpoint.sample_time)
                    && sequence::morph_endpoint(&items, endpoint.peer_index).is_some_and(|peer| {
                        vector_endpoint(items[endpoint.peer_index].item, peer.sample_time)
                    })
            });
            let now = morph.map_or(now, |endpoint| endpoint.sample_time);
            let held = clip_transition::held_item(
                active.item,
                now,
                morph.is_none() && active.clip_transition.is_some(),
            );
            let held = match input {
                Some((_, Some(before))) => raster::capture_before(held, before)?,
                Some((_, None)) => raster::capture_item(held, raster::CaptureBranch::Item),
                None => held,
            };
            let item = held.as_ref();
            let sample_time = item.playback_sample_time(now);
            let endpoint_audio = (morph.is_some() || before.is_some())
                .then(|| audio::analysis(project, self.sources, sample_time, self.decoded_audio))
                .transpose()?;
            let evaluation = VisualEvaluation::for_item_with_audio(
                project,
                item,
                sample_time,
                endpoint_audio.as_ref().unwrap_or(self.audio),
            );
            if input.is_none()
                && !shrimply_project_evaluation::resolve_bool(
                    &item.visibility,
                    &evaluation,
                    self.expressions,
                )
            {
                continue;
            }
            use project::VideoItemContent;
            use shrimply_project_evaluation::{VisualEvaluation, resolve, resolve_transform};
            use shrimply_visual_core::{generated, transition};
            // Native scopes sample the selected layer before placement. A
            // folded host only supplies the nested time and instance path.
            let depth = self.ancestors.len();
            if self.scope_depth.is_some_and(|target| depth < target) {
                if let VideoItemContent::FoldedSequence(reference) = &item.content {
                    self.folded(item, *reference, sample_time)?;
                }
                continue;
            }
            let isolated = self.input_stack.is_empty() && self.scope_depth == Some(depth);
            let exporting = self.mode == video::Mode::Export;
            if exporting {
                if item.alpha_mask_video.is_some()
                    || item.stabilization_method() != project::VideoStabilizationMethod::Off
                {
                    return Err("Alpha masks and stabilization require native rendering".into());
                }
            }
            let transform = resolve_transform(&item.transform, &evaluation, self.expressions);
            let mut matrix = if isolated
                && (!is_canvas_visual(item)
                    || matches!(item.content, VideoItemContent::Background(_)))
            {
                panko::Mat3::IDENTITY
            } else {
                transform.matrix()
            };
            let mut opacity = if isolated {
                1.
            } else {
                resolve(&item.compositing.opacity, &evaluation, self.expressions).clamp(0., 1.)
            };
            let clip = active
                .clip_transition
                .filter(|_| !isolated && input.is_none());
            let visual = if isolated {
                None
            } else {
                transition::active_visual_transition(item, now)
            };
            let transitions =
                transition::raster_stages(visual, clip, transform.position, size, &mut opacity);
            if let Some(clip) = clip {
                if exporting
                    && morph.is_none()
                    && clip.definition.kind == project::VisualClipTransitionKind::Morph
                {
                    return Err("Raster clip morph requires native rendering".into());
                }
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
            use shrimply_project_types::VideoSampleMethod;
            let mut method = raster::source_sampling(item, &evaluation, self.expressions);
            let rect = ika_rect(Rect::from_xywh(
                0.,
                0.,
                item.source_width as f32,
                item.source_height as f32,
            ));
            // Restore in stack order, including on early return from a missing source.
            let mut layers = Layers { canvas, count: 0 };
            let mut temporal = false;
            let blend = resolve(&item.compositing.blend_mode, &evaluation, self.expressions);
            let blend_layer = |blend| match blend {
                project::LayerBlendMode::Normal | project::LayerBlendMode::PassThrough => {
                    LayerEffect::Normal
                }
                _ => LayerEffect::Blend(blend),
            };
            if !isolated && morph.is_none() && matches!(blend_layer(blend), LayerEffect::Blend(_)) {
                layers.push(opacity, blend_layer(blend));
                opacity = 1.;
            }
            let shape = item.compositing.alpha_mask.as_ref().filter(|m| m.enabled);
            let has_modifiers = shape.is_some() || item.modifiers.iter().any(|m| m.enabled);
            let vector = matches!(
                item.content,
                VideoItemContent::Shape(_)
                    | VideoItemContent::Text(_)
                    | VideoItemContent::Paint(_)
                    | VideoItemContent::Asciinema(_)
            );
            let mut transitions = transitions.rev().peekable();
            let mut outer = panko::Mat3::IDENTITY;
            while let Some(stage) = transitions.next() {
                if let Some(effect) = stage.effect {
                    match effect {
                        RasterTransition::Pixel(effect) => layers.filter(effect, canvas_bounds),
                        RasterTransition::Origami(effect) => {
                            let size = canvas.size();
                            let filter = filters::origami(
                                size,
                                effect.grid,
                                effect.visibility,
                                &effect.vertices(size),
                            );
                            layers.push(1., LayerEffect::Compute(filter.into()));
                        }
                    }
                }
                outer *= stage.transform;
                if !vector
                    && outer != panko::Mat3::IDENTITY
                    && (has_modifiers || transitions.peek().is_some_and(|s| s.effect.is_some()))
                {
                    let params = raster::rgba_params(
                        size.width,
                        size.height,
                        size.width,
                        panko::Mat3::IDENTITY,
                        1.,
                        blend,
                        method,
                    );
                    layers.spatial(SpatialState::new(params, outer), false, &mut method)?;
                    outer = panko::Mat3::IDENTITY;
                }
            }
            matrix = outer * matrix;
            if morph.is_none() && (has_modifiers || specialized(method)) {
                let address = project::ItemAddress::Video {
                    sequence_path: self.sequence_path.clone(),
                    track_id: active.track_id,
                    item_id: item.id,
                };
                let modifiers = raster::after_source(
                    raster::ChainRequest {
                        project,
                        address: &address,
                        item,
                        position: sample_time,
                        scope_positions: &self.positions,
                        require_complete_assets: exporting,
                    },
                    &evaluation,
                    self.expressions,
                    self.content_accurate,
                )?;
                let [w, h] = if is_canvas_visual(item) {
                    [size.width, size.height]
                } else {
                    [item.source_width, item.source_height]
                };
                let params = raster::rgba_params(
                    w,
                    h,
                    size.width,
                    panko::Mat3::IDENTITY,
                    opacity,
                    blend,
                    method,
                );
                let mut state = SpatialState::new(params, matrix);
                enum BrowserStage {
                    Modifier(
                        SpatialState,
                        shrimply_visual_core::raster_modifiers::Modifier,
                        Option<SpatialState>,
                    ),
                    PointChain(SpatialState, Vec<PointOp>),
                }
                let mut stages: Vec<BrowserStage> = Vec::new();
                for modifier in modifiers {
                    if !exporting
                        && match &modifier.operation {
                            Raster::Sam2Mask(m) => m.mask.is_none(),
                            Raster::TransparentFillMask(m) => m.mask.is_none(),
                            _ => false,
                        }
                    {
                        continue;
                    }
                    if modifier.alpha_mask.is_none()
                        && let Some(op) = modifier.operation.point_op(Some(canvas.pixel_scale()))
                    {
                        if op.is_identity() {
                            continue;
                        }
                        if let Some(BrowserStage::PointChain(_, chain)) = stages.last_mut() {
                            chain.push(op);
                        } else {
                            let before = state;
                            stages.push(BrowserStage::PointChain(before, vec![op]));
                            state = before.materialization((size.width, size.height)).1;
                        }
                        continue;
                    }
                    let before = state;
                    let spatial = modifier.operation.apply_spatial(&mut state);
                    if !spatial || modifier.alpha_mask.is_some() {
                        stages.push(BrowserStage::Modifier(
                            before,
                            modifier,
                            spatial.then_some(state),
                        ));
                        state = before.materialization((size.width, size.height)).1;
                    }
                }
                opacity = state.parameters.opacity;
                // Enter outer layers first. Restore applies the filter chain in project order.
                if (!stages.is_empty() || shape.is_some()) && opacity < 1. {
                    layers.push(opacity, LayerEffect::Normal);
                    opacity = 1.;
                }
                if let Some(shape) = shape {
                    let mask = shrimply_visual_core::alpha_mask::resolve(
                        shape,
                        &evaluation,
                        self.expressions,
                    );
                    layers.push(
                        1.,
                        LayerEffect::Compute(
                            mask.filter(canvas.size(), state, canvas.local_to_device(), false)?
                                .into(),
                        ),
                    );
                }
                layers.spatial(state, stages.is_empty(), &mut method)?;
                matrix = panko::Mat3::IDENTITY;
                for (index, stage) in stages.into_iter().enumerate().rev() {
                    let source = index == 0;
                    let (before, modifier, affected) = match stage {
                        BrowserStage::PointChain(before, ops) => {
                            if let Some(filter) = filters::point_pipeline(canvas.size(), &ops) {
                                layers.push(1., LayerEffect::Compute(filter.into()));
                            }
                            layers.spatial(before, source, &mut method)?;
                            continue;
                        }
                        BrowserStage::Modifier(before, modifier, affected) => {
                            (before, modifier, affected)
                        }
                    };
                    let mask = modifier
                        .alpha_mask
                        .map(|mut mask| {
                            let blend = match &modifier.operation {
                                Raster::Mask(external) => {
                                    mask.invert ^= !external.invert;
                                    false
                                }
                                _ => true,
                            };
                            mask.filter(canvas.size(), before, canvas.local_to_device(), blend)
                        })
                        .transpose()?;
                    if let Some(after) = affected {
                        let branch = shrimply_visual_core::alpha_mask::branch(
                            before.transform,
                            before.parameters.opacity,
                            after.parameters.opacity,
                        )?;
                        let base = layers.spatial_filter(before, source, 1.)?;
                        let filtered =
                            layers.spatial_filter(after, source, branch.affected_opacity)?;
                        layers.compute(
                            filters::masked(filtered, Some(base), mask.unwrap()),
                            source,
                            &mut method,
                        );
                        continue;
                    }
                    let mut references = None;
                    let filter = match modifier.operation {
                        Raster::Pixel(effect) if mask.is_none() => {
                            layers.filter(effect, canvas_bounds);
                            layers.spatial(before, source, &mut method)?;
                            continue;
                        }
                        Raster::Pixel(effect) => filters::pixels(
                            raster::scaled(effect, canvas.pixel_scale()),
                            canvas.size(),
                        ),
                        Raster::Dithering(d) => filters::dithering(
                            canvas.size(),
                            d.pattern,
                            d.color_mode,
                            d.levels,
                            d.amount,
                            &d.palette,
                        ),
                        op @ (Raster::ColorSpaceTransform(_)
                        | Raster::ColorCurves(_)
                        | Raster::ColorGrading(_)
                        | Raster::Lut(_)) => {
                            let point_op = op.point_op(None).expect("color point op");
                            let Some(filter) = filters::point_pipeline(canvas.size(), &[point_op])
                            else {
                                layers.spatial(before, source, &mut method)?;
                                continue;
                            };
                            filter
                        }
                        Raster::Sam2Mask(mask) => {
                            use shrimply_visual_core::masks::{
                                MASK_LOGIT_QUANTIZATION_SCALE, MASK_SIZE,
                            };
                            let data = mask.mask.ok_or("Import sam2-masks.sqlite for this clip")?;
                            let [w, h] = canvas.size();
                            let params = [
                                w,
                                h,
                                MASK_SIZE,
                                mask.threshold.to_bits(),
                                mask.softness.to_bits(),
                                MASK_LOGIT_QUANTIZATION_SCALE.to_bits(),
                                u32::from(mask.invert),
                            ];
                            filters::matte(
                                "sam2_apply_mask",
                                canvas.size(),
                                &params,
                                data.iter().map(|&b| b as u8).collect(),
                            )
                        }
                        Raster::TransparentFillMask(mask) => {
                            let data = mask
                                .mask
                                .ok_or("Import transparent-fill-masks.sqlite for this clip")?;
                            let [w, h] = canvas.size();
                            let params = [w, h, size.width.div_ceil(8), size.width, size.height];
                            filters::matte(
                                "transparent_fill_scaled",
                                canvas.size(),
                                &params,
                                data.to_vec(),
                            )
                        }
                        Raster::Sampled(samples) => {
                            temporal |= samples.iter().any(|s| s.source.is_some());
                            let filter = filters::sampled(
                                canvas.size(),
                                samples.iter().map(|sample| {
                                    let mut params = sample.pass.params();
                                    if sample.pass.needs_flow() {
                                        // Use local motion search when no native flow pyramid is available.
                                        params[3] = 1.;
                                    }
                                    (sample.pass.kernel(), params, sample.source.is_some())
                                }),
                            );
                            references = Some(samples);
                            filter
                        }
                        Raster::Mask(external) => {
                            layers.count += 1;
                            canvas.save_masked_layer(
                                external.luminance,
                                external.invert,
                                || -> Result<(), String> {
                                    let mut shape =
                                        mask.map(|filter| LayerEffect::Compute(filter.into()));
                                    let clip = external.invert && shape.is_some();
                                    if clip {
                                        canvas.save_layer_with(1., shape.take().unwrap());
                                    }
                                    let mut result = Ok(());
                                    if let Some(source) = external.source {
                                        result = self.draw_input(tracks, source);
                                    }
                                    if clip {
                                        canvas.restore();
                                    } else if let Some(shape) = shape {
                                        canvas.save_layer_with(1., shape);
                                        canvas.rect(
                                            canvas_bounds,
                                            Corners::Round(0.),
                                            Color::<f32>::WHITE.into(),
                                        );
                                        canvas.restore();
                                    }
                                    result
                                },
                            )?;
                            layers.spatial(before, source, &mut method)?;
                            continue;
                        }
                        _ => unreachable!("spatial operation already applied"),
                    };
                    let filter = if let Some(mask) = mask {
                        filters::masked(filter, None, mask)
                    } else {
                        filter
                    };
                    if let Some(samples) = references {
                        let inputs = samples.into_vec().into_iter().filter_map(|s| s.source);
                        layers.count += 1;
                        canvas.save_sampled_layer(filter, inputs, |input| {
                            self.draw_input(tracks, input)
                        })?;
                    } else {
                        layers.push(1., LayerEffect::Compute(filter.into()));
                    }
                    layers.spatial(before, source, &mut method)?;
                }
            }
            let sampling = match method {
                VideoSampleMethod::Nearest => ImageSampling::Nearest,
                VideoSampleMethod::Bilinear => ImageSampling::Linear,
                VideoSampleMethod::Mitchell => ImageSampling::Bicubic,
                // A specialized sampler already received source pixels one-to-one.
                _ if self.content_accurate => ImageSampling::Bicubic,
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
                        content_accurate: self.content_accurate,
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
                self.key.clear();
                self.key.push_str(&self.path);
                let offset = self.scope_origin.signed_sub(self.positions[depth]);
                append_item_key(&mut self.key, item.id, offset);
                let mut feedback = |screen: MediaScreen| {
                    self.screens.insert(self.key.clone(), screen);
                    if !self.input_stack.is_empty() {
                        self.late |= matches!(screen, MediaScreen::Loading);
                        return;
                    }
                    canvas.save_layer(opacity);
                    canvas.concat(matrix);
                    screen.paint(canvas, shrimply_preview_render_core::item_source_size(item, size));
                    canvas.restore();
                };
                match &item.content {
                    VideoItemContent::Shape(_) | VideoItemContent::Text(_) | VideoItemContent::Paint(_) => {
                        use ika::gpu::canvas::Operation;
                        let mut operations = collect_vector_operations(item, &evaluation, self.expressions);
                        let masks = shrimply_visual_core::text::take_masks(&mut operations);
                        let prepared = generated::prepare_vector(
                            size,
                            item,
                            evaluation.clone(),
                            generated::transition(item, now, false),
                            self.expressions,
                            generated::VectorOptions {
                                masks, morph_endpoint: morph.is_some(),
                                paint_cache: || self.paint.entry(item.id).or_default().clone(),
                            },
                        )?;
                        operations.insert(
                            0,
                            Operation::Transform(matrix * prepared.offset.matrix).into(),
                        );
                        if let Some(endpoint) = morph {
                            use generated::VectorDrawing;
                            use shrimply_visual_core::vector_morph::{
                                PreparedVectorMorph, apply_vector_operations,
                            };
                            let scene = prepared.morph_scene
                                .and_then(|scene| apply_vector_operations(scene, &operations))
                                .ok_or("This clip pair needs a raster morph")?;
                            if endpoint.peer_index > index {
                                outgoing = Some((item.id, scene, opacity, blend));
                                return Ok(());
                            }
                            let Some((_, source, source_opacity, source_blend)) = outgoing
                                .take()
                                .filter(|(id, ..)| *id == endpoint.peer_id)
                            else {
                                // Like desktop, omit the pair when an endpoint is hidden.
                                return Ok(());
                            };
                            let progress = active.clip_transition.unwrap().progress;
                            let pair = self.morphs.entry((endpoint.peer_id, item.id))
                                .or_insert_with(|| std::rc::Rc::new(PreparedVectorMorph::new(source, scene)));
                            let view = pair.presentation(progress, source_opacity, opacity);
                            let blend = if view.target_side { blend } else { source_blend };
                            layers.push(view.opacity, blend_layer(blend));
                            return pair.frame(progress).draw_on(canvas, &[]);
                        }
                        if opacity < 1. {
                            operations.insert(0, Operation::Opacity(opacity).into());
                        }
                        prepared.visual.draw_on(canvas, &operations)?;
                        return Ok(());
                    }
                    VideoItemContent::Asciinema(_) => {
                        let Some(source_time) = project::video_source_time_at(item, sample_time) else {
                            return Ok(());
                        };
                        let recording = self
                            .sources
                            .files
                            .get(item.file.path())
                            .and_then(|s| s.asciinema.as_ref())
                            .cloned()
                            .or_else(|| cached_browser_asciinema(&item.file));
                        let Some(recording) = recording else {
                            if exporting {
                                return Err(format!(
                                    "Offline or unsupported asciinema source: {}",
                                    item.file.display()
                                ));
                            }
                            feedback(MediaScreen::Offline);
                            return Ok(());
                        };
                        use ika::gpu::canvas::Operation;
                        let mut operations =
                            collect_vector_operations(item, &evaluation, self.expressions);
                        if !shrimply_visual_core::text::take_masks(&mut operations).is_empty() {
                            return Err("TextMask requires a text source".into());
                        }
                        let prepared = shrimply_visual_core::asciinema::PreparedAsciinema::prepare(
                            recording,
                            item,
                            source_time,
                            &evaluation,
                            self.expressions,
                        )?;
                        operations.insert(0, Operation::Transform(matrix).into());
                        if opacity < 1. {
                            operations.insert(0, Operation::Opacity(opacity).into());
                        }
                        prepared.draw_on(canvas, &operations)?;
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
                    VideoItemContent::Ebi(settings) => {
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
                                    *visited = true;
                                    source.placement = raster::affine_matrix(canvas.local_to_device()) * matrix;
                                    let result = self.expressions.scene_sample(&evaluation, sample_time, &settings.connections)
                                        .and_then(|sample| source.render(self.gpu, project, item, sample, self.mode));
                                    if let Err(error) = result {
                                        if exporting {
                                            return Err(error);
                                        }
                                        tracing::warn!(%error, "Ebi source unavailable");
                                        feedback(MediaScreen::Offline);
                                        return Ok(());
                                    }
                                }
                                Some(&*source)
                            }
                        };
                        if !exporting && let Some(source) = source.filter(|source| source.pending()) {
                            if source.view().is_none() {
                                feedback(MediaScreen::Loading);
                            } else {
                                self.late = true;
                            }
                            return Ok(());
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
                    feedback(MediaScreen::Offline);
                    return Ok(());
                };
                let mut frame = None;
                if let Some(video) = &source.video {
                    let sample = if let Some(frame) = self.samples.decoded().frames.get(self.key.as_str()) {
                        frame.clone()
                    } else if let Samples::Decode { decoder: slot, decoded, .. } = &mut self.samples {
                        let decoder = slot.get_or_insert_with(|| playback_decoder(self.gpu));
                        let Some((target, next)) = sample_times(item, now, project.frame_step(), self.reverse_playback)
                        else {
                            return Ok(());
                        };
                        let sample = match decoder.sample(video, &self.key, target, next, self.mode)
                        {
                            Ok(Some(sample)) => Ok(sample),
                            Ok(None) if exporting || decoder.has_sample(&self.key) => Err(MissingSample::Late),
                            Ok(None) => Err(MissingSample::Screen(MediaScreen::Loading)),
                            Err(error) if !exporting && self.input_stack.is_empty() && !temporal => {
                                tracing::warn!(%error, source = %item.file.display(), "Video source unavailable");
                                Err(MissingSample::Screen(MediaScreen::Offline))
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
                        Err(reason) => {
                            match reason {
                                MissingSample::Late => self.late = true,
                                MissingSample::Screen(screen) => feedback(screen),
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
                canvas.save();
                layers.count += 1;
                canvas.concat(matrix);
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
