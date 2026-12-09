use crate::gpu::{Buffer, ImportedFrame, Renderer, Submission};
use shrimply_preview_render_core::{DecodedImage, Layer, Raster, Source};
use shrimply_render_core::{
    LayerKind, Nv12LayerParams, Region, RetainedLayers, VideoSampleMethod, aligned_rgba_region,
    math::Mat3, normal_rgba_layer, place_canvas_region,
};
use shrimply_visual_frame::{GpuFrame, VideoFrame};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SampledImage {
    raster: u64,
    inverse: [u32; 9],
    target: [u32; 2],
}

#[derive(Default)]
pub(super) struct Sources {
    images: HashMap<u64, Buffer>,
    sampled_images: RetainedLayers<SampledImage, Buffer>,
    recent_samples: HashSet<SampledImage>,
    videos: HashMap<usize, ImportedFrame>,
    live_rgba: HashMap<u64, Buffer>,
    luts: HashMap<usize, (Weak<shrimply_render_core::CubeLut>, Buffer)>,
    used_images: HashSet<u64>,
    used_videos: HashSet<usize>,
    used_live_rgba: HashSet<u64>,
    used_luts: HashSet<usize>,
}

impl Sources {
    pub(super) fn begin_frame(&mut self) {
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

    /// Keep the filtered samples of unchanged stills at the compositor's
    /// precision. The same layer opacity and blend run against each video frame.
    pub(super) fn resample_images(
        &mut self,
        renderer: &mut Renderer,
        source: &[Layer],
        layers: &mut [(Nv12LayerParams, Buffer)],
        target: [u32; 2],
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        let previous = std::mem::take(&mut self.recent_samples);
        if source.len() != layers.len()
            || !layers
                .iter()
                .all(|(parameters, _)| normal_rgba_layer(parameters))
        {
            return Ok(());
        }
        for (layer, (parameters, buffer)) in source.iter().zip(layers) {
            let Source::Image(image) = &layer.source else {
                continue;
            };
            if layer.has_effects()
                || parameters.sample_method != VideoSampleMethod::Bicubic
                || aligned_rgba_region(parameters, target).is_some()
            {
                continue;
            }
            let key = SampledImage {
                raster: image.identity(),
                inverse: parameters.inverse.to_cols_array().map(f32::to_bits),
                target,
            };
            self.recent_samples.insert(key);
            let pixel_bytes = LayerKind::RgbaSampled.rgba_pixel_bytes();
            let (samples, region) = if let Some(cached) = self.sampled_images.get(Some(&key)) {
                shrimply_profiling::increment("Preview / Filtered images reused");
                cached
            } else {
                // Skip changing transforms. One isolated frame is cheaper to
                // sample in its composite pass than to populate a cache.
                if !previous.contains(&key) {
                    continue;
                }
                let source_size = [parameters.source_width, parameters.source_height];
                let Some(region) =
                    Region::from_inverse_affine(parameters.inverse, source_size, target)
                else {
                    continue;
                };
                let [width, height] = region.size.map(|extent| extent as usize);
                let Some(bytes) = width
                    .checked_mul(height)
                    .and_then(|area| area.checked_mul(pixel_bytes))
                else {
                    continue;
                };
                if !RetainedLayers::<SampledImage, Buffer>::can_retain(bytes) {
                    continue;
                }
                let output = renderer.allocate(bytes)?;
                let mut input = *parameters;
                input.rgba = buffer.address() as usize as *const u32;
                // The reflected parameter structure uses explicit initialized padding.
                let input = unsafe {
                    std::slice::from_raw_parts(
                        std::ptr::from_ref(&input).cast(),
                        size_of::<Nv12LayerParams>(),
                    )
                };
                let input = renderer.upload(input)?;
                let mut arguments = renderer.arguments("resample_rgba")?;
                arguments
                    .set("layer", &input.address().to_ne_bytes())?
                    .set("output", &output.address().to_ne_bytes())?
                    .set("origin_x", &region.origin[0].to_ne_bytes())?
                    .set("origin_y", &region.origin[1].to_ne_bytes())?
                    .set("width", &region.size[0].to_ne_bytes())?
                    .set("height", &region.size[1].to_ne_bytes())?;
                // The source, parameter block, and sampled output are retained by the submission.
                submissions.push(unsafe {
                    renderer.dispatch(
                        arguments,
                        vec![buffer.clone(), input, output.clone()],
                        [width, height, 1],
                    )
                }?);
                let sampled = (output, region);
                self.sampled_images.insert(Some(key), &sampled, bytes);
                shrimply_profiling::increment("Preview / Filtered images cached");
                sampled
            };
            parameters.inverse = Mat3::IDENTITY;
            place_canvas_region(parameters, region);
            parameters.kind = LayerKind::RgbaSampled;
            parameters.sample_method = VideoSampleMethod::Nearest;
            parameters.rgba_pitch = parameters.source_width as usize * pixel_bytes;
            *buffer = samples;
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
        self.videos.insert(key, imported);
        Ok(buffer)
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
