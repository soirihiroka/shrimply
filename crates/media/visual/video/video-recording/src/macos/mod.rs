mod alpha;
mod camera;
mod screen;

pub use camera::{LiveCameraSession, devices as camera_devices};
pub use screen::LiveScreenSession;

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
};

use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVCaptureConnection, AVCaptureFileOutput, AVCaptureFileOutputRecordingDelegate,
    AVCaptureOutput, AVCaptureVideoDataOutputSampleBufferDelegate,
    AVErrorRecordingSuccessfullyFinishedKey,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::CGRectMakeWithDictionaryRepresentation;
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVImageBufferAlphaChannelMode_StraightAlpha, kCVImageBufferAlphaChannelModeKey,
    kCVPixelFormatType_32BGRA, kCVReturnSuccess,
};
use objc2_foundation::{NSArray, NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_screen_capture_kit::{
    SCFrameStatus, SCRecordingOutput, SCRecordingOutputDelegate, SCStream, SCStreamDelegate,
    SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};
use shrimply_project_types::LiveDeviceDescriptor;

use crate::{
    FinishedVideoRecording, LiveSessionEvent, LiveVideoConfig,
    live_preview::{ItemCapture, PixelFormat},
};

pub fn local_video_devices(_: &[LiveDeviceDescriptor]) -> Vec<LiveDeviceDescriptor> {
    let mut devices = objc2::rc::autoreleasepool(|_| camera::descriptors());
    devices.push(crate::devices::screen_device_descriptor());
    devices
}

struct OutputState {
    preview: ItemCapture,
    alpha: Option<Mutex<alpha::Capture>>,
    events: mpsc::Sender<LiveSessionEvent>,
    size: Mutex<Option<[u32; 2]>>,
    path: Mutex<Option<PathBuf>>,
}

impl Drop for OutputState {
    fn drop(&mut self) {
        self.preview.finish();
        if let Some(path) = self.path.get_mut().expect("capture file").take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = AnyThread]
    #[ivars = OutputState]
    struct CaptureOutput;

    unsafe impl NSObjectProtocol for CaptureOutput {}

    unsafe impl SCStreamOutput for CaptureOutput {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn screen_frame(
            &self,
            _: &SCStream,
            sample: &CMSampleBuffer,
            kind: SCStreamOutputType,
        ) {
            if kind == SCStreamOutputType::Screen {
                let pixel = if self.ivars().alpha.is_some() {
                    PixelFormat::BgraPremultiplied
                } else {
                    PixelFormat::Bgrx
                };
                self.publish(sample, pixel, true);
            }
        }
    }

    unsafe impl SCStreamDelegate for CaptureOutput {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn screen_stopped(&self, _: &SCStream, error: &NSError) {
            self.event(LiveSessionEvent::Error(
                error.localizedDescription().to_string(),
            ));
        }
    }

    unsafe impl SCRecordingOutputDelegate for CaptureOutput {
        #[unsafe(method(recordingOutputDidStartRecording:))]
        unsafe fn screen_record_started(&self, _: &SCRecordingOutput) {
            self.event(LiveSessionEvent::RecordingStarted);
        }

        #[unsafe(method(recordingOutput:didFailWithError:))]
        unsafe fn screen_record_failed(&self, _: &SCRecordingOutput, error: &NSError) {
            self.finished(Err(error.localizedDescription().to_string()));
        }

        #[unsafe(method(recordingOutputDidFinishRecording:))]
        unsafe fn screen_record_finished(&self, _: &SCRecordingOutput) {
            self.finished(Ok(()));
        }
    }

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for CaptureOutput {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        unsafe fn camera_frame(
            &self,
            _: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _: &AVCaptureConnection,
        ) {
            self.publish(sample, PixelFormat::Bgrx, false);
        }
    }

    unsafe impl AVCaptureFileOutputRecordingDelegate for CaptureOutput {
        #[unsafe(method(captureOutput:didStartRecordingToOutputFileAtURL:fromConnections:))]
        unsafe fn camera_record_started(
            &self,
            _: &AVCaptureFileOutput,
            _: &NSURL,
            _: &NSArray<AVCaptureConnection>,
        ) {
            self.event(LiveSessionEvent::RecordingStarted);
        }

        #[unsafe(method(captureOutput:didFinishRecordingToOutputFileAtURL:fromConnections:error:))]
        unsafe fn camera_record_finished(
            &self,
            _: &AVCaptureFileOutput,
            _: &NSURL,
            _: &NSArray<AVCaptureConnection>,
            error: Option<&NSError>,
        ) {
            let error = error.filter(|error| {
                !unsafe { AVErrorRecordingSuccessfullyFinishedKey }
                    .and_then(|key| error.userInfo().objectForKey(key))
                    .and_then(|value| value.downcast::<NSNumber>().ok())
                    .is_some_and(|value| value.boolValue())
            });
            self.finished(error.map_or(Ok(()), |error| {
                Err(error.localizedDescription().to_string())
            }));
        }
    }
);

impl CaptureOutput {
    fn new(config: LiveVideoConfig) -> (Retained<Self>, mpsc::Receiver<LiveSessionEvent>) {
        let (events, receiver) = mpsc::channel();
        let output = Self::alloc().set_ivars(OutputState {
            preview: config.preview(),
            alpha: config
                .capture_alpha
                .then(|| Mutex::new(alpha::Capture::default())),
            events,
            size: Mutex::new(None),
            path: Mutex::new(None),
        });
        (unsafe { msg_send![super(output), init] }, receiver)
    }

    fn event(&self, event: LiveSessionEvent) {
        let _ = self.ivars().events.send(event);
    }

    fn output_url(&self, extension: &str) -> Result<Retained<NSURL>, String> {
        let mut current = self.ivars().path.lock().expect("capture file");
        if current.is_some() {
            return Err("The capture is already recording".into());
        }
        let path = shrimply_path_core::recording_directory()?
            .join(format!("{}.{extension}", uuid::Uuid::new_v4()));
        let url = NSURL::from_file_path(&path).ok_or("Could not open the recording file")?;
        *current = Some(path);
        Ok(url)
    }

    fn finished(&self, result: Result<(), String>) {
        let Some(path) = self.ivars().path.lock().expect("capture file").take() else {
            if let Err(error) = result {
                self.event(LiveSessionEvent::Recorded(Err(error)));
            }
            return;
        };
        let finished = result.and_then(|()| completed(&path));
        if finished.is_err() {
            let _ = std::fs::remove_file(&path);
        }
        self.event(LiveSessionEvent::Recorded(finished));
    }

    fn publish(&self, sample: &CMSampleBuffer, mut pixel: PixelFormat, screen: bool) {
        let Some(buffer) = (unsafe { sample.image_buffer() }) else {
            return;
        };
        if CVPixelBufferGetPixelFormatType(&buffer) != kCVPixelFormatType_32BGRA {
            return;
        }
        if pixel.has_alpha()
            && let Some(alpha) = &self.ivars().alpha
        {
            let association = unsafe {
                buffer.attachment(kCVImageBufferAlphaChannelModeKey, std::ptr::null_mut())
            };
            if association
                .as_deref()
                .and_then(|value| value.downcast_ref::<CFString>())
                == Some(unsafe { kCVImageBufferAlphaChannelMode_StraightAlpha })
            {
                pixel = PixelFormat::Bgra;
            }
            let result = alpha
                .lock()
                .expect("screen alpha capture")
                .push(buffer.clone());
            if let Err(error) = result {
                self.finished(Err(error));
            }
        }
        let width = CVPixelBufferGetWidth(&buffer);
        let height = CVPixelBufferGetHeight(&buffer);
        let stride = CVPixelBufferGetBytesPerRow(&buffer);
        let (Ok(width), Ok(height), Ok(stride_i32), Some(len)) = (
            u32::try_from(width),
            u32::try_from(height),
            i32::try_from(stride),
            stride.checked_mul(height),
        ) else {
            return;
        };
        let full_buffer = ScreenRegion {
            origin: (0, 0),
            size: (width, height),
            display_size: (width, height),
        };
        let region = if screen && let Some(attachments) = screen_attachments(sample) {
            if attachments
                .get(unsafe { SCStreamFrameInfoStatus }.as_ref())
                .and_then(|value| value.downcast_ref::<CFNumber>()?.as_isize())
                .is_some_and(|status| status != SCFrameStatus::Complete.0)
            {
                return;
            }
            screen_region(&attachments, (width, height)).unwrap_or(full_buffer)
        } else {
            full_buffer
        };
        if width == 0
            || height == 0
            || unsafe { CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly) }
                != kCVReturnSuccess
        {
            return;
        }
        let base = CVPixelBufferGetBaseAddress(&buffer);
        if !base.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(base.cast::<u8>(), len) };
            let offset =
                region.origin.1 as usize * stride + region.origin.0 as usize * size_of::<u32>();
            self.ivars().preview.publish(
                region.size,
                region.display_size,
                stride_i32,
                pixel,
                &bytes[offset..],
            );
            let mut size = self.ivars().size.lock().expect("capture size");
            let (width, height) = region.display_size;
            if *size != Some([width, height]) {
                *size = Some([width, height]);
                self.event(LiveSessionEvent::Ready { width, height });
            }
        }
        unsafe {
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly);
        }
    }
}

struct ScreenRegion {
    origin: (u32, u32),
    size: (u32, u32),
    display_size: (u32, u32),
}

fn screen_attachments(
    sample: &CMSampleBuffer,
) -> Option<CFRetained<CFDictionary<CFString, CFType>>> {
    // ScreenCaptureKit puts a dictionary of Core Foundation objects on each sample.
    let attachments = unsafe {
        sample
            .sample_attachments_array(false)?
            .cast_unchecked::<CFType>()
            .get(0)?
    };
    let attachments = attachments.downcast::<CFDictionary>().ok()?;
    Some(unsafe { CFRetained::cast_unchecked(attachments) })
}

fn screen_region(
    attachments: &CFDictionary<CFString, CFType>,
    (width, height): (u32, u32),
) -> Option<ScreenRegion> {
    use objc2_screen_capture_kit::{
        SCStreamFrameInfoContentRect, SCStreamFrameInfoContentScale, SCStreamFrameInfoScaleFactor,
    };

    let number = |key: &NSString| {
        attachments
            .get(key.as_ref())?
            .downcast_ref::<CFNumber>()?
            .as_f64()
    };
    let (scale, content_scale) = unsafe {
        (
            number(SCStreamFrameInfoScaleFactor)?,
            number(SCStreamFrameInfoContentScale)?,
        )
    };
    let rectangle = attachments.get(unsafe { SCStreamFrameInfoContentRect }.as_ref())?;
    let rectangle = rectangle.downcast_ref::<CFDictionary>()?;
    let mut rect = CGRect::ZERO;
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(rectangle), &mut rect) }
        || !scale.is_finite()
        || scale <= 0.0
        || !content_scale.is_finite()
        || content_scale <= 0.0
    {
        return None;
    }

    let axis = |origin: f64, size: f64, limit: u32| {
        let display = (size * scale / content_scale).round();
        if !origin.is_finite() || !(1.0..=f64::from(u32::MAX)).contains(&display) {
            return None;
        }
        let clamp = |value: f64| (value * scale).round().clamp(0.0, f64::from(limit)) as u32;
        let start = clamp(origin);
        let end = clamp(origin + size);
        (end > start).then(|| (start, end - start, display as u32))
    };
    let (x, w, display_width) = axis(rect.origin.x, rect.size.width, width)?;
    let (y, h, display_height) = axis(rect.origin.y, rect.size.height, height)?;
    Some(ScreenRegion {
        origin: (x, y),
        size: (w, h),
        display_size: (display_width, display_height),
    })
}

fn completed(path: &Path) -> Result<FinishedVideoRecording, String> {
    let file = shrimply_media_info::inspect(&shrimply_asset::Asset::new(path))?;
    let (stream, video) = file
        .streams
        .iter()
        .find_map(|stream| Some((stream, stream.video.as_ref()?)))
        .ok_or("The recording contains no video")?;
    let duration = stream
        .duration
        .as_ref()
        .or_else(|| file.container.as_ref()?.duration.as_ref())
        .filter(|duration| {
            duration.value > 0
                && duration.time_base.numerator > 0
                && duration.time_base.denominator > 0
        })
        .ok_or("The recording has no duration")?;
    Ok(FinishedVideoRecording::new(
        path.to_owned(),
        panko_core::Time::from_fraction(
            duration.value.saturating_mul(duration.time_base.numerator),
            duration.time_base.denominator,
        ),
        video.width,
        video.height,
        None,
    ))
}

#[cfg(test)]
#[test]
fn screen_capturekit_crop_and_display_geometry() {
    use objc2_core_foundation::{CGPoint, CGSize};
    use objc2_core_graphics::CGRectCreateDictionaryRepresentation;
    use objc2_screen_capture_kit::{
        SCStreamFrameInfoContentRect, SCStreamFrameInfoContentScale, SCStreamFrameInfoScaleFactor,
    };

    let geometry = |rect, content_scale| {
        let contents = CGRectCreateDictionaryRepresentation(rect);
        let content_scale = CFNumber::new_f64(content_scale);
        let pixel_scale = CFNumber::new_f64(2.0);
        let keys = unsafe {
            [
                SCStreamFrameInfoContentRect.as_ref(),
                SCStreamFrameInfoContentScale.as_ref(),
                SCStreamFrameInfoScaleFactor.as_ref(),
            ]
        };
        let metadata = CFDictionary::<CFString, CFType>::from_slices(
            &keys,
            &[
                contents.as_ref(),
                content_scale.as_ref(),
                pixel_scale.as_ref(),
            ],
        );
        screen_region(&metadata, (1920, 1080)).unwrap()
    };
    let first = geometry(
        CGRect::new(CGPoint::new(10.0, 20.0), CGSize::new(600.0, 360.0)),
        0.75,
    );
    assert_eq!(first.origin, (20, 40));
    assert_eq!(first.size, (1200, 720));
    assert_eq!(first.display_size, (1600, 960));

    let resized = geometry(CGRect::new(CGPoint::ZERO, CGSize::new(320.0, 180.0)), 1.0);
    assert_eq!(resized.origin, (0, 0));
    assert_eq!(resized.size, (640, 360));
    assert_eq!(resized.display_size, (640, 360));
}
