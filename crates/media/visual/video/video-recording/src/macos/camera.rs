use super::CaptureOutput;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDeviceFormat, AVCaptureDeviceInput,
    AVCaptureDevicePosition, AVCaptureDeviceTypeBuiltInWideAngleCamera,
    AVCaptureDeviceTypeContinuityCamera, AVCaptureDeviceTypeExternal, AVCaptureMovieFileOutput,
    AVCaptureSession, AVCaptureSessionPresetInputPriority, AVCaptureVideoDataOutput,
    AVMediaTypeVideo,
};
use objc2_core_media::CMVideoFormatDescriptionGetDimensions;
use objc2_core_video::kCVPixelFormatType_32BGRA;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use shrimply_math_core::Fraction;
use shrimply_project_types::{LiveDeviceDescriptor, LiveMediaKind, LiveTelemetryMap};
use std::{sync::mpsc, time::Duration};

use crate::{LiveSessionEvent, LiveVideoConfig};

fn camera_inventory() -> Retained<NSArray<AVCaptureDevice>> {
    unsafe {
        let kinds = NSArray::from_slice(&[
            AVCaptureDeviceTypeBuiltInWideAngleCamera,
            AVCaptureDeviceTypeExternal,
            AVCaptureDeviceTypeContinuityCamera,
        ]);
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &kinds,
            AVMediaTypeVideo,
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
    }
}

pub fn devices() -> Vec<(String, String)> {
    camera_inventory()
        .iter()
        .map(|device| unsafe {
            (
                device.uniqueID().to_string(),
                device.localizedName().to_string(),
            )
        })
        .collect()
}

fn dimensions(format: &AVCaptureDeviceFormat) -> (u32, u32) {
    let size = unsafe { CMVideoFormatDescriptionGetDimensions(&format.formatDescription()) };
    (size.width.max(0) as u32, size.height.max(0) as u32)
}

pub(super) fn descriptors() -> Vec<LiveDeviceDescriptor> {
    camera_inventory()
        .iter()
        .map(|device| unsafe {
            let mut sizes: Vec<_> = device
                .formats()
                .iter()
                .map(|format| dimensions(&format))
                .filter(|&(width, height)| width > 0 && height > 0)
                .collect();
            sizes.sort_unstable_by_key(|&(width, height)| {
                (
                    std::cmp::Reverse(u64::from(width) * u64::from(height)),
                    width,
                    height,
                )
            });
            sizes.dedup();
            LiveDeviceDescriptor {
                id: device.uniqueID().to_string(),
                name: device.localizedName().to_string(),
                media: LiveMediaKind::Video,
                device_type: "avfoundation_camera".into(),
                features: vec![crate::devices::resolution_choice_descriptor(&sizes)],
            }
        })
        .collect()
}

enum Command {
    Begin,
    End,
    Close,
    Permission(bool),
}

pub struct LiveCameraSession {
    commands: mpsc::Sender<Command>,
    events: mpsc::Receiver<LiveSessionEvent>,
}

impl LiveCameraSession {
    pub fn start(
        source: &str,
        config: LiveVideoConfig,
        _: LiveTelemetryMap,
    ) -> Result<Self, String> {
        let source = source.to_owned();
        let (output, events) = CaptureOutput::new(config);
        let (commands, incoming) = mpsc::channel();
        let control = commands.clone();
        std::thread::Builder::new()
            .name("live-camera".into())
            .spawn(move || {
                autoreleasepool(|_| {
                    if let Err(error) = run(&source, config, &output, control, incoming) {
                        output.event(LiveSessionEvent::Error(error));
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        Ok(Self { commands, events })
    }

    pub fn begin_recording(&self, _: Fraction) {
        let _ = self.commands.send(Command::Begin);
    }

    pub fn stop_recording(&self) {
        let _ = self.commands.send(Command::End);
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Close);
    }

    pub fn try_event(&self) -> Result<LiveSessionEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
}

impl Drop for LiveCameraSession {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(
    source: &str,
    config: LiveVideoConfig,
    output: &CaptureOutput,
    permission: mpsc::Sender<Command>,
    commands: mpsc::Receiver<Command>,
) -> Result<(), String> {
    let callback = RcBlock::new(move |allowed: Bool| {
        let _ = permission.send(Command::Permission(allowed.as_bool()));
    });
    unsafe {
        let video = AVMediaTypeVideo.ok_or("Camera capture is unavailable")?;
        AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &callback);
    }
    match commands.recv() {
        Ok(Command::Permission(true)) => (),
        Ok(Command::Permission(false)) => {
            output.event(LiveSessionEvent::PermissionDenied(
                "Camera access was denied".into(),
            ));
            return Ok(());
        }
        _ => return Ok(()),
    }
    drop(callback);
    unsafe {
        let device = AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(source))
            .ok_or("The selected camera is unavailable")?;
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device)
            .map_err(|error| error.localizedDescription().to_string())?;
        let session = AVCaptureSession::new();
        let file = AVCaptureMovieFileOutput::new();
        let preview = AVCaptureVideoDataOutput::new();
        if !session.canAddInput(&input) {
            return Err("The selected camera cannot provide capture input".into());
        }
        session.addInput(&input);
        if !session.canAddOutput(&file) || !session.canAddOutput(&preview) {
            return Err("The selected camera cannot record and preview video".into());
        }
        if let Some([width, height]) = config.resolution {
            let format = device
                .formats()
                .iter()
                .find(|format| dimensions(format) == (width, height))
                .ok_or("The selected camera does not support this resolution")?;
            let preset = AVCaptureSessionPresetInputPriority;
            if session.canSetSessionPreset(preset) {
                session.setSessionPreset(preset);
            }
            device
                .lockForConfiguration()
                .map_err(|error| error.localizedDescription().to_string())?;
            device.setActiveFormat(&format);
            device.unlockForConfiguration();
        }
        let format_key = NSString::from_str("PixelFormatType");
        let format_value = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
        let settings = NSDictionary::<NSString, AnyObject>::from_slices(
            &[&*format_key],
            &[format_value.as_ref()],
        );
        preview.setVideoSettings(Some(&settings));
        preview.setAlwaysDiscardsLateVideoFrames(true);
        let queue = DispatchQueue::new("dev.shrimply.camera-preview", None);
        preview.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(output)), Some(&queue));
        session.addOutput(&preview);
        session.addOutput(&file);
        session.startRunning();
        let result = loop {
            if !session.isRunning() || !device.isConnected() {
                break Err("The camera disconnected or stopped capturing".into());
            }
            match commands.recv_timeout(Duration::from_millis(250)) {
                Ok(Command::Begin) => match output.output_url("mov") {
                    Ok(url) => file.startRecordingToOutputFileURL_recordingDelegate(
                        &url,
                        ProtocolObject::from_ref(output),
                    ),
                    Err(error) => output.finished(Err(error)),
                },
                Ok(Command::End) => file.stopRecording(),
                Ok(Command::Close) | Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
                _ => (),
            }
        };
        if file.isRecording() {
            file.stopRecording();
        }
        preview.setSampleBufferDelegate_queue(None, None);
        session.stopRunning();
        result
    }
}
