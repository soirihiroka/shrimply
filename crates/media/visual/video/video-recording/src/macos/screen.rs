use std::{
    cell::{Cell, RefCell},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_core_media::CMTime;
use objc2_core_video::kCVPixelFormatType_32BGRA;
use objc2_foundation::{MainThreadMarker, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCContentSharingPicker, SCContentSharingPickerConfiguration,
    SCContentSharingPickerMode, SCContentSharingPickerObserver, SCRecordingOutput,
    SCRecordingOutputConfiguration, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamOutputType,
};
use panko_core::{Fraction, fraction_denominator, fraction_numerator};

use super::CaptureOutput;
use crate::{LiveSessionEvent, LiveVideoConfig};

static PICKING: AtomicBool = AtomicBool::new(false);

struct Capture {
    stream: Retained<SCStream>,
    recording: Option<Retained<SCRecordingOutput>>,
}

struct PickerState {
    config: LiveVideoConfig,
    capture: RefCell<Option<Capture>>,
    output: Retained<CaptureOutput>,
    picking: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PickerState]
    struct PickerDelegate;

    unsafe impl NSObjectProtocol for PickerDelegate {}

    unsafe impl SCContentSharingPickerObserver for PickerDelegate {
        #[unsafe(method(contentSharingPicker:didCancelForStream:))]
        unsafe fn picker_cancelled(&self, picker: &SCContentSharingPicker, _: Option<&SCStream>) {
            self.detach(picker);
            self.ivars().output.event(LiveSessionEvent::Cancelled);
        }

        #[unsafe(method(contentSharingPicker:didUpdateWithFilter:forStream:))]
        unsafe fn picker_selected(
            &self,
            picker: &SCContentSharingPicker,
            filter: &SCContentFilter,
            _: Option<&SCStream>,
        ) {
            self.detach(picker);
            if let Err(error) = self.capture(filter) {
                self.ivars().output.event(LiveSessionEvent::Error(error));
            }
        }

        #[unsafe(method(contentSharingPickerStartDidFailWithError:))]
        unsafe fn picker_failed(&self, error: &NSError) {
            let picker = unsafe { SCContentSharingPicker::sharedPicker() };
            self.detach(&picker);
            self.ivars().output.event(LiveSessionEvent::Error(
                error.localizedDescription().to_string(),
            ));
        }
    }
);

impl PickerDelegate {
    fn detach(&self, picker: &SCContentSharingPicker) {
        if !self.ivars().picking.replace(false) {
            return;
        }
        unsafe {
            picker.removeObserver(ProtocolObject::from_ref(self));
            picker.setActive(false);
        }
        PICKING.store(false, Ordering::Release);
    }

    fn capture(&self, filter: &SCContentFilter) -> Result<(), String> {
        let info = unsafe { SCShareableContent::infoForFilter(filter) };
        let rect = unsafe { info.contentRect() };
        let scale = f64::from(unsafe { info.pointPixelScale() });
        let dimension = |value: f64| {
            let value = (value * scale).round();
            ((2.0..=f64::from(u32::MAX)).contains(&value))
                .then_some((value as u32 & !1) as usize)
                .ok_or("The selected screen or application has an invalid size")
        };
        let width = dimension(rect.size.width)?;
        let height = dimension(rect.size.height)?;
        let config = self.ivars().config;
        let numerator = i32::try_from(fraction_numerator(config.fps))
            .map_err(|_| "Project frame-rate numerator is too large for ScreenCaptureKit")?;
        let denominator = fraction_denominator(config.fps);
        if numerator <= 0 || denominator <= 0 {
            return Err("Project frame rate must be positive".into());
        }
        let configuration = unsafe { SCStreamConfiguration::new() };
        let output = &*self.ivars().output;
        let stream = unsafe {
            configuration.setWidth(width);
            configuration.setHeight(height);
            configuration.setMinimumFrameInterval(CMTime::new(denominator, numerator));
            configuration.setPixelFormat(kCVPixelFormatType_32BGRA);
            configuration.setShowsCursor(config.show_cursor);
            if config.capture_alpha {
                configuration.setShouldBeOpaque(false);
            }
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                filter,
                &configuration,
                Some(ProtocolObject::from_ref(output)),
            )
        };
        let queue = DispatchQueue::new("dev.shrimply.screen-preview", None);
        unsafe {
            stream.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(output),
                SCStreamOutputType::Screen,
                Some(&queue),
            )
        }
        .map_err(|error| error.localizedDescription().to_string())?;
        self.ivars().capture.replace(Some(Capture {
            stream: stream.clone(),
            recording: None,
        }));
        let output = self.ivars().output.clone();
        let completion = RcBlock::new(move |error: *mut NSError| {
            if let Some(error) = unsafe { error.as_ref() } {
                output.event(LiveSessionEvent::Error(
                    error.localizedDescription().to_string(),
                ));
            }
        });
        unsafe { stream.startCaptureWithCompletionHandler(Some(&completion)) };
        Ok(())
    }
}

pub struct LiveScreenSession {
    picker: Retained<SCContentSharingPicker>,
    delegate: Retained<PickerDelegate>,
    events: mpsc::Receiver<LiveSessionEvent>,
}

impl LiveScreenSession {
    pub fn start(config: LiveVideoConfig) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or("Screen capture requires the macOS main thread")?;
        if PICKING.swap(true, Ordering::AcqRel) {
            return Err("A screen source is already being selected".into());
        }
        let (output, events) = CaptureOutput::new(config);
        let delegate = PickerDelegate::alloc(mtm).set_ivars(PickerState {
            config,
            capture: RefCell::new(None),
            output,
            picking: Cell::new(true),
        });
        let delegate: Retained<PickerDelegate> = unsafe { msg_send![super(delegate), init] };
        let picker = unsafe { SCContentSharingPicker::sharedPicker() };
        let configuration = unsafe { SCContentSharingPickerConfiguration::new() };
        unsafe {
            configuration.setAllowedPickerModes(
                SCContentSharingPickerMode::SingleWindow
                    | SCContentSharingPickerMode::SingleApplication
                    | SCContentSharingPickerMode::SingleDisplay,
            );
            configuration.setAllowsChangingSelectedContent(false);
            picker.setDefaultConfiguration(&configuration);
            picker.addObserver(ProtocolObject::from_ref(&*delegate));
            picker.setActive(true);
            picker.present();
        }
        Ok(Self {
            picker,
            delegate,
            events,
        })
    }

    pub fn begin_recording(&self, fps: Fraction) {
        let state = self.delegate.ivars();
        let mut capture = state.capture.borrow_mut();
        let Some(capture) = capture.as_mut() else {
            return;
        };
        if state.config.capture_alpha {
            state.output.begin_alpha_recording(fps);
            return;
        }
        let started = (|| {
            let url = state.output.output_url("mp4")?;
            let configuration = unsafe { SCRecordingOutputConfiguration::new() };
            let recording = unsafe {
                configuration.setOutputURL(&url);
                SCRecordingOutput::initWithConfiguration_delegate(
                    SCRecordingOutput::alloc(),
                    &configuration,
                    ProtocolObject::from_ref(&*state.output),
                )
            };
            unsafe { capture.stream.addRecordingOutput_error(&recording) }
                .map_err(|error| error.localizedDescription().to_string())?;
            capture.recording = Some(recording);
            Ok(())
        })();
        if let Err(error) = started {
            state.output.finished(Err(error));
        }
    }

    pub fn stop_recording(&self) {
        let state = self.delegate.ivars();
        if state.config.capture_alpha {
            CaptureOutput::stop_alpha_recording(&state.output);
            return;
        }
        let mut capture = state.capture.borrow_mut();
        if let Some(capture) = capture.as_mut()
            && let Some(recording) = capture.recording.take()
            && let Err(error) = unsafe { capture.stream.removeRecordingOutput_error(&recording) }
        {
            state
                .output
                .finished(Err(error.localizedDescription().to_string()));
        }
    }

    pub fn stop(&self) {
        if let Some(capture) = self.delegate.ivars().capture.borrow_mut().take() {
            let output = self.delegate.ivars().output.clone();
            CaptureOutput::stop_alpha_recording(&output);
            let completion = RcBlock::new(move |_: *mut NSError| {
                let _ = &output;
            });
            unsafe {
                capture
                    .stream
                    .stopCaptureWithCompletionHandler(Some(&completion))
            };
        } else {
            self.delegate.detach(&self.picker);
        }
    }

    pub fn try_event(&self) -> Result<LiveSessionEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
}

impl Drop for LiveScreenSession {
    fn drop(&mut self) {
        self.stop();
    }
}
