use crate::gpu::{Buffer, ImportedFrame, Renderer, Submission};
use shrimply_preview_render_core::{DecodedImage, Layer, Raster, Source};
use shrimply_render_core::{
    LayerBlendMode, LayerKind, Nv12LayerParams, Region, RetainedLayers, VideoSampleMethod,
    aligned_rgba_region, math::Mat3, normal_rgba_layer, place_canvas_region,
};
use shrimply_visual_frame::{GpuFrame, VideoFrame};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SampledImage {
    raster: u64,
    inverse: [u32; 9],
    target: [u32; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct OverlayPair {
    rasters: [u64; 2],
    placement: [[u32; 9]; 2],
    opacity: [u32; 2],
    target: [u32; 2],
}

#[derive(Default)]
pub(super) struct Sources {
    images: HashMap<u64, Buffer>,
    sampled_images: RetainedLayers<SampledImage, Buffer>,
    previous_samples: HashSet<SampledImage>,
    frame_samples: HashSet<SampledImage>,
    overlays: RetainedLayers<OverlayPair, Buffer>,
    previous_overlays: HashSet<OverlayPair>,
    frame_overlays: HashSet<OverlayPair>,
    videos: HashMap<usize, Rc<ImportedFrame>>,
    live_rgba: HashMap<u64, Buffer>,
    luts: HashMap<usize, (Weak<shrimply_render_core::CubeLut>, Buffer)>,
    used_images: HashSet<u64>,
    used_videos: HashSet<usize>,
    used_live_rgba: HashSet<u64>,
    used_luts: HashSet<usize>,
}

impl Sources {
    pub(super) fn begin_frame(&mut self) {
        std::mem::swap(&mut self.previous_samples, &mut self.frame_samples);
        self.frame_samples.clear();
        std::mem::swap(&mut self.previous_overlays, &mut self.frame_overlays);
        self.frame_overlays.clear();
        self.used_images.clear();
        self.used_videos.clear();
        self.used_live_rgba.clear();
        self.used_luts.clear();
    }

    pub(super) fn retain_used(&mut self) {
        self.images.retain(|key, _| self.used_images.contains(key));
        self.videos.retain(|key, frame| {
            // Decoding the next frame can outrun conversion of the previous
            // surface. Dropping an in-flight import would wait on the GPU here.
            self.used_videos.contains(key) || !frame.completed().expect("poll imported video frame")
        });
        self.live_rgba
            .retain(|key, _| self.used_live_rgba.contains(key));
        self.luts
            .retain(|key, (lut, _)| self.used_luts.contains(key) && lut.strong_count() > 0);
    }

    pub(super) fn lut(
        &mut self,
        renderer: &Renderer,
        lut: &Arc<shrimply_render_core::CubeLut>,
    ) -> Result<Buffer, String> {
        let key = Arc::as_ptr(lut) as usize;
        self.used_luts.insert(key);
        if let Some((cached, buffer)) = self.luts.get(&key)
            && cached
                .upgrade()
                .is_some_and(|existing| Arc::ptr_eq(&existing, lut))
        {
            return Ok(buffer.clone());
        }
        let buffer = renderer.upload(&lut.pack_rgba32f_bytes())?;
        self.luts.insert(key, (Arc::downgrade(lut), buffer.clone()));
        Ok(buffer)
    }

    pub(super) fn live_rgba(
        &mut self,
        renderer: &Renderer,
        serial: u64,
        rgba: &[u8],
    ) -> Result<Buffer, String> {
        self.used_live_rgba.insert(serial);
        if let Some(buffer) = self.live_rgba.get(&serial) {
            return Ok(buffer.clone());
        }
        let buffer = renderer.upload(rgba)?;
        self.live_rgba.insert(serial, buffer.clone());
        Ok(buffer)
    }

    pub(super) fn image(&mut self, renderer: &Renderer, image: &Raster) -> Result<Buffer, String> {
        let key = image.identity();
        self.used_images.insert(key);
        if let Some(buffer) = self.images.get(&key) {
            return Ok(buffer.clone());
        }
        let buffer = renderer.upload(image.rgba8()?.as_ref())?;
        self.images.insert(key, buffer.clone());
        Ok(buffer)
    }

    /// Rasterize stable stills into their clipped canvas region once per
    /// transform. Only the interactive preview uses the intermediate RGBA8.
    pub(super) fn reuse_still_samples(
        &mut self,
        renderer: &mut Renderer,
        source: &[Layer],
        layers: &mut Vec<(Nv12LayerParams, Buffer)>,
        target: [u32; 2],
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        if source.len() != layers.len()
            || !layers
                .iter()
                .all(|(parameters, _)| normal_rgba_layer(parameters))
        {
            return Ok(());
        }
        let mut retained_bytes = 0usize;
        let mut retained_layers = 0;
        for (layer, (parameters, buffer)) in source.iter().zip(layers.iter_mut()) {
            let Source::Image(image) = &layer.source else {
                continue;
            };
            let source_size = [parameters.source_width, parameters.source_height];
            if layer.has_effects()
                || parameters.opacity <= 0.
                || source_size != image.size()
                || parameters.sample_method != VideoSampleMethod::Bilinear
                || aligned_rgba_region(parameters, target).is_some()
            {
                continue;
            }
            let key = SampledImage {
                raster: image.identity(),
                inverse: parameters.inverse.to_cols_array().map(f32::to_bits),
                target,
            };
            self.frame_samples.insert(key);
            let cached = self.sampled_images.get(Some(&key));
            let region = if let Some((_, region)) = &cached {
                *region
            } else {
                if !self.previous_samples.contains(&key) {
                    continue;
                }
                let Some(region) =
                    Region::from_inverse_affine(parameters.inverse, source_size, target)
                else {
                    continue;
                };
                region
            };
            let [width, height] = region.size;
            let pitch = width as usize * size_of::<u32>();
            let Some(bytes) = pitch.checked_mul(height as usize) else {
                continue;
            };
            // A crowded scene must not evict its own active stills on every tick.
            if !RetainedLayers::<SampledImage, Buffer>::can_retain(
                retained_bytes.saturating_add(bytes),
                retained_layers + 1,
            ) {
                continue;
            }
            retained_bytes += bytes;
            retained_layers += 1;
            let samples = if let Some((samples, _)) = cached {
                samples
            } else {
                let mut input = *parameters;
                input.opacity = 1.;
                input.blend_mode = LayerBlendMode::Normal;
                let (samples, submission) = renderer
                    .composite_region(&[(input, buffer.clone())], region, 0)?
                    .into_parts();
                submissions.push(submission);
                self.sampled_images
                    .insert(Some(key), &(samples.clone(), region), bytes);
                #[cfg(not(target_os = "macos"))]
                shrimply_profiling::increment("Preview / Filtered images cached");
                samples
            };
            parameters.kind = LayerKind::Rgba;
            parameters.inverse = Mat3::IDENTITY;
            place_canvas_region(parameters, region);
            parameters.sample_method = VideoSampleMethod::Nearest;
            parameters.rgba_pitch = pitch;
            *buffer = samples;
        }
        self.reuse_still_overlays(renderer, source, layers, target, submissions)?;
        Ok(())
    }

    fn reuse_still_overlays(
        &mut self,
        renderer: &mut Renderer,
        source: &[Layer],
        layers: &mut Vec<(Nv12LayerParams, Buffer)>,
        target: [u32; 2],
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        let mut unfolded = source.len();
        let mut retained_bytes = 0usize;
        let mut retained_layers = 0;
        for top in (1..source.len()).rev() {
            if top >= unfolded {
                continue;
            }
            let base = top - 1;
            let (Source::Image(first), Source::Image(second)) =
                (&source[base].source, &source[top].source)
            else {
                continue;
            };
            let pair = &layers[base..=top];
            let [first_params, second_params] = [pair[0].0, pair[1].0];
            if source[base].has_effects()
                || source[top].has_effects()
                || first_params.opacity <= 0.
                || second_params.opacity <= 0.
            {
                continue;
            }
            let (Some(first_region), Some(second_region)) = (
                aligned_rgba_region(&first_params, target),
                aligned_rgba_region(&second_params, target),
            ) else {
                continue;
            };
            let key = OverlayPair {
                rasters: [first.identity(), second.identity()],
                placement: [
                    source[base].parameters.inverse,
                    source[top].parameters.inverse,
                ]
                .map(|inverse| inverse.to_cols_array().map(f32::to_bits)),
                opacity: [
                    first_params.opacity.to_bits(),
                    second_params.opacity.to_bits(),
                ],
                target,
            };
            self.frame_overlays.insert(key);
            if !self.previous_overlays.contains(&key) {
                continue;
            }
            let origin =
                std::array::from_fn(|i| first_region.origin[i].min(second_region.origin[i]));
            let size = std::array::from_fn(|i| {
                (first_region.origin[i] + first_region.size[i])
                    .max(second_region.origin[i] + second_region.size[i])
                    - origin[i]
            });
            let region = Region { origin, size };
            let pitch = size[0] as usize * size_of::<u32>();
            let Some(bytes) = pitch.checked_mul(size[1] as usize) else {
                continue;
            };
            if !RetainedLayers::<OverlayPair, Buffer>::can_retain(
                retained_bytes.saturating_add(bytes),
                retained_layers + 1,
            ) {
                continue;
            }
            retained_bytes += bytes;
            retained_layers += 1;
            let samples = if let Some((samples, _)) = self.overlays.get(Some(&key)) {
                samples
            } else {
                let (samples, submission) =
                    renderer.composite_region(pair, region, 0)?.into_parts();
                submissions.push(submission);
                self.overlays
                    .insert(Some(key), &(samples.clone(), region), bytes);
                #[cfg(not(target_os = "macos"))]
                shrimply_profiling::increment("Preview / Static overlays cached");
                samples
            };
            let mut parameters = first_params;
            parameters.kind = LayerKind::Rgba;
            parameters.opacity = 1.;
            parameters.inverse = Mat3::IDENTITY;
            parameters.blend_mode = LayerBlendMode::Normal;
            parameters.sample_method = VideoSampleMethod::Nearest;
            parameters.rgba_pitch = pitch;
            place_canvas_region(&mut parameters, region);
            layers[base] = (parameters, samples);
            layers.remove(top);
            unfolded = base;
        }
        Ok(())
    }

    pub(super) fn video(
        &mut self,
        renderer: &mut Renderer,
        video: &Arc<VideoFrame>,
    ) -> Result<Buffer, String> {
        let key = Arc::as_ptr(video) as usize;
        self.used_videos.insert(key);
        if let Some(imported) = self.videos.get(&key) {
            return Ok(imported.output.clone());
        }
        let imported = ImportedFrame::import(renderer, video.clone())?;
        let buffer = imported.output.clone();
        self.videos.insert(key, Rc::new(imported));
        Ok(buffer)
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn video_import(&self, video: &Arc<VideoFrame>) -> Rc<ImportedFrame> {
        self.videos[&(Arc::as_ptr(video) as usize)].clone()
    }

    pub(super) fn decoded(
        &mut self,
        renderer: &mut Renderer,
        image: &DecodedImage,
    ) -> Result<Buffer, String> {
        match image {
            DecodedImage::Raster(image) => self.image(renderer, image),
            DecodedImage::Video(video) => self.video(renderer, video),
        }
    }
}
