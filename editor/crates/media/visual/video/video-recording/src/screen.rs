use std::{borrow::Cow, sync::mpsc};

use ffmpeg_next::format::Pixel;
use panko_core::Fraction;

use crate::{
    FinishedVideoRecording, LiveSessionEvent, live_preview,
    writer::{CaptureFormat, VideoWriter},
};

struct CachedFrame {
    format: CaptureFormat,
    stride: i32,
    bytes: Vec<u8>,
}

pub(super) struct CaptureRecorder {
    preview: live_preview::ItemCapture,
    last_size: Option<(u32, u32)>,
    latest: Option<CachedFrame>,
    writer: Option<VideoWriter>,
    events: mpsc::Sender<LiveSessionEvent>,
}

impl CaptureRecorder {
    pub fn new(preview: live_preview::ItemCapture, events: mpsc::Sender<LiveSessionEvent>) -> Self {
        Self {
            preview,
            last_size: None,
            latest: None,
            writer: None,
            events,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.writer.is_some()
    }

    pub fn begin(&mut self, fps: Fraction) -> bool {
        if self.writer.is_some() {
            return false;
        }
        let result = self
            .latest
            .as_ref()
            .ok_or_else(|| "No video frame is available".to_owned())
            .and_then(|frame| {
                VideoWriter::start_with_frame(frame.format, fps, &frame.bytes, frame.stride)
            });
        match result {
            Ok(writer) => {
                self.writer = Some(writer);
                let _ = self.events.send(LiveSessionEvent::RecordingStarted);
                true
            }
            Err(error) => {
                let _ = self.events.send(LiveSessionEvent::Recorded(Err(error)));
                false
            }
        }
    }

    pub fn finish_with(&mut self, finalize: impl FnOnce(&mut FinishedVideoRecording)) {
        if let Some(writer) = self.writer.take() {
            let result = writer.finish().map(|mut recording| {
                finalize(&mut recording);
                recording
            });
            let _ = self.events.send(LiveSessionEvent::Recorded(result));
        }
    }

    pub fn finish(&mut self) {
        self.finish_with(|_| {});
    }

    pub fn abort(&mut self) {
        self.writer = None;
    }

    pub fn push_frame(
        &mut self,
        format: CaptureFormat,
        stride: i32,
        bytes: Cow<'_, [u8]>,
        timestamp: Option<i64>,
    ) {
        if format.frame_layout(stride, bytes.len()).is_none() {
            return;
        }
        let (width, height) = (format.width, format.height);
        let size_changed = self.last_size != Some((width, height));
        self.last_size = Some((width, height));
        let preview_format = match (format.pixel, format.alpha == Some(true)) {
            (Pixel::RGBA, true) => live_preview::PixelFormat::Rgba,
            (Pixel::RGBA | Pixel::RGBZ, false) => live_preview::PixelFormat::Rgbx,
            #[cfg(target_os = "windows")]
            (Pixel::BGRA, true) => live_preview::PixelFormat::BgraPremultiplied,
            #[cfg(not(target_os = "windows"))]
            (Pixel::BGRA, true) => live_preview::PixelFormat::Bgra,
            _ => live_preview::PixelFormat::Bgrx,
        };
        self.preview.publish(
            (width, height),
            (width, height),
            stride,
            preview_format,
            &bytes,
        );
        if let Some(writer) = self.writer.as_mut() {
            writer.configure_input(format);
            if let Err(error) = writer.write_frame(&bytes, stride, timestamp) {
                self.writer = None;
                let _ = self.events.send(LiveSessionEvent::Recorded(Err(error)));
            }
        } else {
            // A static screen may not deliver another frame when recording starts.
            let frame = self.latest.get_or_insert_with(|| CachedFrame {
                format,
                stride,
                bytes: Vec::new(),
            });
            frame.format = format;
            frame.stride = stride;
            match bytes {
                Cow::Borrowed(bytes) => {
                    frame.bytes.clear();
                    frame.bytes.extend_from_slice(bytes);
                }
                Cow::Owned(bytes) => frame.bytes = bytes,
            }
        }
        if size_changed {
            let _ = self.events.send(LiveSessionEvent::Ready { width, height });
        }
    }
}
