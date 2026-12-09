use crate::gpu::{Buffer, ImportedFrame, Renderer};
use shrimply_preview_render_core::{DecodedImage, Raster};
use shrimply_visual_frame::{GpuFrame, VideoFrame};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Weak};

#[derive(Default)]
pub(super) struct Sources {
    images: HashMap<u64, Buffer>,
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
