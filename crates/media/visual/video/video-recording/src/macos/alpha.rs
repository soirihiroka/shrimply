use std::time::Instant;

use block2::RcBlock;
use objc2::{AnyThread, DefinedClass, rc::Retained, runtime::AnyObject};
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus,
    AVFileTypeQuickTimeMovie, AVMediaTypeVideo, AVVideoCodecKey, AVVideoCodecTypeHEVCWithAlpha,
    AVVideoHeightKey, AVVideoWidthKey,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::CMTime;
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use panko_core::{Fraction, fraction_denominator, fraction_numerator};

use super::CaptureOutput;
use crate::LiveSessionEvent;

const NANOS_PER_SECOND: i32 = 1_000_000_000;

#[derive(Default)]
pub(super) struct Capture {
    latest: Option<CFRetained<CVPixelBuffer>>,
    recording: Option<Recording>,
}

// ScreenCaptureKit owns the buffers, which we retain and only read.
// CaptureOutput serializes all access to the writer and its input with a mutex.
unsafe impl Send for Capture {}

struct Recording {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    started: Instant,
    interval: i64,
    last: Option<i64>,
    finishing: bool,
}

impl Recording {
    fn open(url: &NSURL, first: &CVPixelBuffer, fps: Fraction) -> Result<Self, String> {
        let denominator = fraction_denominator(fps);
        let numerator = fraction_numerator(fps);
        if numerator <= 0 || denominator <= 0 {
            return Err("Screen recording requires a positive frame rate".into());
        }
        let interval = i64::try_from(
            i128::from(NANOS_PER_SECOND) * i128::from(denominator) / i128::from(numerator),
        )
        .map_err(|_| "Screen recording frame interval is too large")?
        .max(1);
        let width = NSNumber::new_usize(CVPixelBufferGetWidth(first) & !1);
        let height = NSNumber::new_usize(CVPixelBufferGetHeight(first) & !1);
        unsafe {
            let codec =
                AVVideoCodecTypeHEVCWithAlpha.ok_or("HEVC alpha encoding is unavailable")?;
            let format = AVFileTypeQuickTimeMovie.ok_or("QuickTime recording is unavailable")?;
            let media = AVMediaTypeVideo.ok_or("Video recording is unavailable")?;
            let settings = NSDictionary::<NSString, AnyObject>::from_slices(
                &[
                    AVVideoCodecKey.ok_or("Video codec setting is unavailable")?,
                    AVVideoWidthKey.ok_or("Video width setting is unavailable")?,
                    AVVideoHeightKey.ok_or("Video height setting is unavailable")?,
                ],
                &[codec.as_ref(), width.as_ref(), height.as_ref()],
            );
            let writer =
                AVAssetWriter::initWithURL_fileType_error(AVAssetWriter::alloc(), url, format)
                    .map_err(|error| error.localizedDescription().to_string())?;
            if !writer.canApplyOutputSettings_forMediaType(Some(&settings), media) {
                return Err("This Mac cannot encode HEVC with alpha at the captured size".into());
            }
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                media,
                Some(&settings),
            );
            if !writer.canAddInput(&input) {
                return Err("Could not add HEVC alpha video to the recording".into());
            }
            input.setExpectsMediaDataInRealTime(true);
            writer.addInput(&input);
            let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(&input, None);
            if !writer.startWriting() {
                return Err(writer_error(&writer));
            }
            writer.startSessionAtSourceTime(CMTime::new(0, 1));
            let mut recording = Self {
                writer,
                input,
                adaptor,
                started: Instant::now(),
                interval,
                last: None,
                finishing: false,
            };
            if let Err(error) = recording.append(first, 0) {
                recording.writer.cancelWriting();
                return Err(error);
            }
            if recording.last.is_none() {
                recording.writer.cancelWriting();
                return Err("The HEVC alpha encoder did not accept the first screen frame".into());
            }
            Ok(recording)
        }
    }

    fn elapsed(&self) -> i64 {
        i64::try_from(self.started.elapsed().as_nanos()).unwrap_or(i64::MAX)
    }

    fn append(&mut self, buffer: &CVPixelBuffer, pts: i64) -> Result<(), String> {
        if self.finishing || self.last.is_some_and(|last| pts <= last) {
            return Ok(());
        }
        unsafe {
            if self.writer.status() != AVAssetWriterStatus::Writing {
                return Err(writer_error(&self.writer));
            }
            if self.input.isReadyForMoreMediaData() {
                if !self.adaptor.appendPixelBuffer_withPresentationTime(
                    buffer,
                    CMTime::new(pts, NANOS_PER_SECOND),
                ) {
                    return Err(writer_error(&self.writer));
                }
                self.last = Some(pts);
            }
        }
        Ok(())
    }
}

impl Capture {
    pub(super) fn push(&mut self, buffer: CFRetained<CVPixelBuffer>) -> Result<(), String> {
        self.latest = Some(buffer);
        if let (Some(recording), Some(buffer)) = (&mut self.recording, &self.latest)
            && let Err(error) = recording.append(buffer, recording.elapsed())
        {
            unsafe { recording.writer.cancelWriting() };
            self.recording = None;
            return Err(error);
        }
        Ok(())
    }
}

impl CaptureOutput {
    pub(super) fn begin_alpha_recording(&self, fps: Fraction) {
        let Some(state) = &self.ivars().alpha else {
            return;
        };
        let mut state = state.lock().expect("screen alpha capture");
        if state.recording.is_some() {
            return;
        }
        let url = match self.output_url("mov") {
            Ok(url) => url,
            Err(error) => {
                self.event(LiveSessionEvent::Recorded(Err(error)));
                return;
            }
        };
        let result = (|| {
            let buffer = state
                .latest
                .as_ref()
                .ok_or("No screen frame is available")?;
            state.recording = Some(Recording::open(&url, buffer, fps)?);
            Ok(())
        })();
        drop(state);
        match result {
            Ok(()) => self.event(LiveSessionEvent::RecordingStarted),
            Err(error) => self.finished(Err(error)),
        }
    }

    pub(super) fn stop_alpha_recording(output: &Retained<Self>) {
        let Some(state) = &output.ivars().alpha else {
            return;
        };
        let prepared = (|| {
            let mut state = state.lock().expect("screen alpha capture");
            let Capture { latest, recording } = &mut *state;
            let Some(active) = recording.as_mut().filter(|active| !active.finishing) else {
                return Ok(None);
            };
            let end = active
                .elapsed()
                .max(active.last.unwrap_or(0).saturating_add(active.interval));
            let result = if let Some(buffer) = latest {
                active.append(buffer, end - active.interval)
            } else {
                Ok(())
            };
            if let Err(error) =
                result.and_then(|()| active.last.ok_or("The recording contains no video".into()))
            {
                unsafe { active.writer.cancelWriting() };
                *recording = None;
                return Err(error);
            }
            active.finishing = true;
            unsafe {
                active
                    .writer
                    .endSessionAtSourceTime(CMTime::new(end, NANOS_PER_SECOND));
                active.input.markAsFinished();
            }
            Ok(Some(active.writer.clone()))
        })();
        let writer = match prepared {
            Ok(Some(writer)) => writer,
            Ok(None) => return,
            Err(error) => {
                output.finished(Err(error));
                return;
            }
        };
        let output = output.clone();
        let completion = RcBlock::new(move || {
            let recording = output
                .ivars()
                .alpha
                .as_ref()
                .expect("screen alpha capture")
                .lock()
                .expect("screen alpha capture")
                .recording
                .take();
            if let Some(recording) = recording {
                let result =
                    if unsafe { recording.writer.status() } == AVAssetWriterStatus::Completed {
                        Ok(())
                    } else {
                        Err(writer_error(&recording.writer))
                    };
                output.finished(result);
            }
        });
        unsafe { writer.finishWritingWithCompletionHandler(&completion) };
    }
}

fn writer_error(writer: &AVAssetWriter) -> String {
    unsafe { writer.error() }.map_or_else(
        || "Could not write the HEVC alpha recording".into(),
        |error| error.localizedDescription().to_string(),
    )
}
