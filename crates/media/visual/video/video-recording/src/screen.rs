use std::{borrow::Cow, path::PathBuf, sync::mpsc};

use ffmpeg_next::format::Pixel;
use panko_core::Fraction;

use crate::{
    LiveSessionEvent, live_preview, remove_incomplete_recording,
    writer::{CaptureFormat, VideoWriter},
};

#[derive(Clone, Copy)]
pub(super) struct ScreenFormat {
    pub capture: CaptureFormat,
    pub premultiplied_alpha: bool,
}

struct ScreenFrame {
    format: CaptureFormat,
    stride: i32,
    bytes: Vec<u8>,
}

pub(super) struct ScreenRecorder {
    preview: live_preview::ItemCapture,
    latest: Option<ScreenFrame>,
    writer: Option<(VideoWriter, PathBuf)>,
    events: mpsc::Sender<LiveSessionEvent>,
}

impl ScreenRecorder {
    pub fn new(preview: live_preview::ItemCapture, events: mpsc::Sender<LiveSessionEvent>) -> Self {
        Self {
            preview,
            latest: None,
            writer: None,
            events,
        }
    }

    pub fn begin(&mut self, fps: Fraction) {
        if self.writer.is_some() {
            return;
        }
        let result = self
            .latest
            .as_ref()
            .ok_or_else(|| "No video frame is available from the selected screen".to_owned())
            .and_then(|frame| {
                VideoWriter::start_with_frame(frame.format, fps, &frame.bytes, frame.stride)
            });
        let event = match result {
            Ok(writer) => {
                self.writer = Some(writer);
                LiveSessionEvent::RecordingStarted
            }
            Err(error) => LiveSessionEvent::Recorded(Err(error)),
        };
        let _ = self.events.send(event);
    }

    pub fn finish(&mut self) {
        if let Some((writer, temp)) = self.writer.take() {
            let result = writer.finish();
            if result.is_err() {
                remove_incomplete_recording(&temp);
            }
            let _ = self.events.send(LiveSessionEvent::Recorded(result));
        }
    }

    pub fn push_frame(
        &mut self,
        ScreenFormat {
            capture: format,
            premultiplied_alpha,
        }: ScreenFormat,
        stride: i32,
        bytes: Cow<'_, [u8]>,
        timestamp: Option<i64>,
    ) {
        if format.frame_layout(stride, bytes.len()).is_none() {
            return;
        }
        let (width, height) = (format.width, format.height);
        let size_changed = self
            .latest
            .as_ref()
            .is_none_or(|frame| (frame.format.width, frame.format.height) != (width, height));
        let preview_format = match (format.pixel, format.alpha == Some(true)) {
            (Pixel::RGBA, true) if premultiplied_alpha => {
                live_preview::PixelFormat::RgbaPremultiplied
            }
            (Pixel::RGBA, true) => live_preview::PixelFormat::Rgba,
            (Pixel::RGBA | Pixel::RGBZ, false) => live_preview::PixelFormat::Rgbx,
            (Pixel::BGRA, true) if premultiplied_alpha => {
                live_preview::PixelFormat::BgraPremultiplied
            }
            (Pixel::BGRA, true) => live_preview::PixelFormat::Bgra,
            _ => live_preview::PixelFormat::Bgrx,
        };
        self.preview
            .publish(width, height, stride, preview_format, &bytes);
        if let Some((writer, temp)) = self.writer.as_mut()
            && let Err(error) = writer
                .configure_input(format)
                .and_then(|()| writer.write_frame(&bytes, stride, timestamp))
        {
            let temp = temp.clone();
            self.writer = None;
            remove_incomplete_recording(&temp);
            let _ = self.events.send(LiveSessionEvent::Recorded(Err(error)));
        }
        // A static screen may not deliver another frame when recording starts.
        let frame = self.latest.get_or_insert_with(|| ScreenFrame {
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
        if size_changed {
            let _ = self.events.send(LiveSessionEvent::Ready { width, height });
        }
    }
}
